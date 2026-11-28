//! OS-level primitives: CSPRNG, atomic file replacement, verified process identity,
//! atomic single-instance daemon mutex, memory stats, and detached process spawning.

use crate::Result;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub struct MemoryStats {
    pub working_set_kb: u64,
    pub private_kb: Option<u64>,
}

static SHUTDOWN_FLAG: OnceLock<&'static AtomicBool> = OnceLock::new();

pub fn register_shutdown_flag(flag: &'static AtomicBool) {
    let _ = SHUTDOWN_FLAG.set(flag);

    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        extern "system" fn handler(_ctrl_type: u32) -> i32 {
            if let Some(f) = SHUTDOWN_FLAG.get() {
                f.store(true, Ordering::SeqCst);
            }
            1
        }
        SetConsoleCtrlHandler(Some(handler), 1);
    }

    #[cfg(unix)]
    unsafe {
        extern "C" {
            fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        }
        extern "C" fn handler(_sig: i32) {
            if let Some(f) = SHUTDOWN_FLAG.get() {
                f.store(true, Ordering::SeqCst);
            }
        }
        signal(2, handler);
        signal(15, handler);
    }
}

/// Fills `buf` with cryptographically secure random bytes from the OS CSPRNG.
#[cfg(windows)]
pub fn fill_random_bytes(buf: &mut [u8]) -> Result<()> {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    if buf.is_empty() {
        return Ok(());
    }
    let len = u32::try_from(buf.len()).map_err(|_| "Random buffer exceeds u32 length")?;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            len,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(format!("BCryptGenRandom failed with NTSTATUS 0x{:08x}", status as u32).into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn fill_random_bytes(buf: &mut [u8]) -> Result<()> {
    use std::io::Read;
    if buf.is_empty() {
        return Ok(());
    }
    let mut f = fs::File::open("/dev/urandom")?;
    f.read_exact(buf)?;
    Ok(())
}

/// Atomically replaces `dst` with `tmp` without ever deleting `dst` prior to replacement.
#[cfg(windows)]
pub fn replace_file_atomic(tmp: &Path, dst: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let tmp_w: Vec<u16> = tmp
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let ok = unsafe {
        MoveFileExW(
            tmp_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn replace_file_atomic(tmp: &Path, dst: &Path) -> Result<()> {
    fs::rename(tmp, dst)?;
    Ok(())
}

/// Exclusive OS-level interprocess file lock (`LockFileEx` on Windows / `flock` on Unix).
/// Releases the lock deterministically when dropped.
pub struct FileLockGuard {
    file: fs::File,
}

impl Drop for FileLockGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Foundation::HANDLE;
            use windows_sys::Win32::Storage::FileSystem::UnlockFileEx;
            use windows_sys::Win32::System::IO::OVERLAPPED;

            let handle = self.file.as_raw_handle() as HANDLE;
            let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
            unsafe {
                let _ = UnlockFileEx(handle, 0, u32::MAX, u32::MAX, &mut overlapped);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            extern "C" {
                fn flock(fd: i32, operation: i32) -> i32;
            }
            const LOCK_UN: i32 = 8;
            unsafe {
                let _ = flock(self.file.as_raw_fd(), LOCK_UN);
            }
        }
    }
}

/// Acquires an exclusive OS-level lock on `lock_path`, blocking until available across processes.
pub fn acquire_file_lock(lock_path: &Path) -> Result<FileLockGuard> {
    if let Some(parent) = lock_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;

    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::{LockFileEx, LOCKFILE_EXCLUSIVE_LOCK};
        use windows_sys::Win32::System::IO::OVERLAPPED;

        let handle = file.as_raw_handle() as HANDLE;
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            LockFileEx(
                handle,
                LOCKFILE_EXCLUSIVE_LOCK,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        extern "C" {
            fn flock(fd: i32, operation: i32) -> i32;
        }
        const LOCK_EX: i32 = 2;
        loop {
            let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX) };
            if rc == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() != std::io::ErrorKind::Interrupted {
                return Err(err.into());
            }
        }
    }

    Ok(FileLockGuard { file })
}

#[cfg(windows)]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut exit_code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        ok != 0 && exit_code == STILL_ACTIVE
    }
}

#[cfg(unix)]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid as i32, 0) == 0 }
}

/// Returns the executable file name (lowercase) for `pid` to prevent PID-reuse mistakes.
#[cfg(windows)]
pub fn process_exe_basename(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

#[cfg(target_os = "linux")]
pub fn process_exe_basename(pid: u32) -> Option<String> {
    let target = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    target
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
}

#[cfg(target_os = "macos")]
pub fn process_exe_basename(pid: u32) -> Option<String> {
    let out = Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Path::new(&raw)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
}

/// Verifies `pid` is both alive AND belongs to `ag-theme` / `ag-theme-daemon` (prevents PID reuse kills).
pub fn is_ag_theme_process(pid: u32) -> bool {
    if !is_pid_alive(pid) {
        return false;
    }
    let Some(base) = process_exe_basename(pid) else {
        return false;
    };
    matches!(
        base.as_str(),
        "ag-theme-daemon.exe" | "ag-theme.exe" | "ag-theme-daemon" | "ag-theme"
    )
}

/// Safely terminates `pid` ONLY after verifying the process identity matches `ag-theme` / `ag-theme-daemon`.
pub fn terminate_daemon_pid(pid: u32) -> bool {
    if !is_ag_theme_process(pid) {
        return false;
    }
    terminate_pid_raw(pid)
}

#[cfg(windows)]
fn terminate_pid_raw(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let ok = TerminateProcess(handle, 0);
        CloseHandle(handle);
        ok != 0
    }
}

#[cfg(unix)]
fn terminate_pid_raw(pid: u32) -> bool {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid as i32, 15) == 0 }
}

/// Atomic single-instance lock scoped to a workspace root (Windows Named Mutex / Unix exclusive lock).
pub struct SingleInstanceGuard {
    pid_file: PathBuf,
    pid: u32,
    #[cfg(windows)]
    mutex_handle: *mut core::ffi::c_void,
    #[cfg(not(windows))]
    lock_file: PathBuf,
}

#[cfg(windows)]
unsafe impl Send for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.pid_file) {
            if raw.trim().parse::<u32>().ok() == Some(self.pid) {
                let _ = fs::remove_file(&self.pid_file);
            }
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            if !self.mutex_handle.is_null() {
                unsafe {
                    CloseHandle(self.mutex_handle);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = fs::remove_file(&self.lock_file);
        }
    }
}

fn fnv1a_path_tag(path: &Path) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in path.to_string_lossy().to_ascii_lowercase().as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Acquires an atomic single-instance daemon lock and writes `pid_file`.
/// Returns `Ok(None)` if another verified daemon instance already holds the lock.
#[cfg(windows)]
pub fn acquire_single_instance(root: &Path, pid_file: &Path) -> Result<Option<SingleInstanceGuard>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = format!("Local\\ag_theme_daemon_{:016x}", fnv1a_path_tag(root));
    let name_w: Vec<u16> = std::ffi::OsStr::new(&name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name_w.as_ptr()) };
    if handle.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    let last_err = unsafe { GetLastError() };
    if last_err == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return Ok(None);
    }

    let my_pid = std::process::id();
    if let Err(e) = fs::write(pid_file, my_pid.to_string()) {
        unsafe {
            CloseHandle(handle);
        }
        return Err(e.into());
    }
    Ok(Some(SingleInstanceGuard {
        pid_file: pid_file.to_path_buf(),
        pid: my_pid,
        mutex_handle: handle,
    }))
}

#[cfg(not(windows))]
pub fn acquire_single_instance(root: &Path, pid_file: &Path) -> Result<Option<SingleInstanceGuard>> {
    use std::fs::OpenOptions;
    use std::io::Write;

    let lock_file = root.join(".daemon.lock");
    let my_pid = std::process::id();

    for attempt in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(&lock_file) {
            Ok(mut f) => {
                let _ = f.write_all(my_pid.to_string().as_bytes());
                fs::write(pid_file, my_pid.to_string())?;
                return Ok(Some(SingleInstanceGuard {
                    pid_file: pid_file.to_path_buf(),
                    pid: my_pid,
                    lock_file,
                }));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = fs::read_to_string(&lock_file)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                if existing != 0 && existing != my_pid && is_ag_theme_process(existing) {
                    return Ok(None);
                }
                if attempt == 0 {
                    let _ = fs::remove_file(&lock_file);
                } else {
                    return Ok(None);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(None)
}

#[cfg(windows)]
pub fn process_memory_stats(pid: u32) -> Option<MemoryStats> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    unsafe {
        let mut handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
        if handle.is_null() {
            handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        }
        if handle.is_null() {
            return None;
        }
        let mut pmc: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            handle,
            (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            pmc.cb,
        );
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(MemoryStats {
            working_set_kb: (pmc.WorkingSetSize as u64) / 1024,
            private_kb: Some((pmc.PrivateUsage as u64) / 1024),
        })
    }
}

#[cfg(target_os = "linux")]
pub fn process_memory_stats(pid: u32) -> Option<MemoryStats> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(MemoryStats {
                working_set_kb: kb,
                private_kb: None,
            });
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn process_memory_stats(pid: u32) -> Option<MemoryStats> {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(MemoryStats {
        working_set_kb: kb,
        private_kb: None,
    })
}

/// Asks Windows to reclaim idle working-set pages (throttled to avoid page faults during streaming).
#[cfg(windows)]
pub fn trim_working_set() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
pub fn trim_working_set() {}

pub fn spawn_detached(exe: &Path, args: &[&str], workdir: &Path) -> Result<u32> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

        let make_cmd = |flags: u32| {
            let mut cmd = Command::new(exe);
            cmd.args(args)
                .current_dir(workdir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(flags);
            cmd
        };

        let base_flags = CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        let child = match make_cmd(base_flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
            Ok(c) => c,
            Err(_) => make_cmd(base_flags).spawn()?,
        };
        Ok(child.id())
    }

    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .current_dir(workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = cmd.spawn()?;
        Ok(child.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_pid_memory_stats_and_csprng() {
        let pid = std::process::id();
        assert!(is_pid_alive(pid));
        assert!(!is_pid_alive(0));
        assert!(process_exe_basename(pid).is_some());
        let mem = process_memory_stats(pid).expect("memory stats for current process");
        assert!(mem.working_set_kb > 0);

        let mut r1 = [0u8; 16];
        let mut r2 = [0u8; 16];
        fill_random_bytes(&mut r1).expect("csprng 1");
        fill_random_bytes(&mut r2).expect("csprng 2");
        assert_ne!(r1, r2);
    }

    #[test]
    fn refuse_to_terminate_non_ag_theme_process() {
        // Test binary executable name is `ag_theme-...` (cargo test harness), NOT `ag-theme-daemon.exe`
        assert!(!terminate_daemon_pid(0));
    }

    #[test]
    fn interprocess_file_lock_serializes_access_and_releases_on_drop() {
        use std::sync::{Arc, Mutex};
        use std::thread;

        let lock_path = std::env::temp_dir().join(format!(
            "ag_fl_test_{}_{}.lock",
            std::process::id(),
            crate::config::next_temp_seq()
        ));
        let counter = Arc::new(Mutex::new(0u32));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let lp = lock_path.clone();
            let c = Arc::clone(&counter);
            handles.push(thread::spawn(move || {
                let _guard = acquire_file_lock(&lp).expect("acquire OS file lock");
                let mut v = c.lock().unwrap();
                *v += 1;
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(*counter.lock().unwrap(), 4);
        let _ = fs::remove_file(&lock_path);
    }
}
