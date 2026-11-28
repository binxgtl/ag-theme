use ag_theme::builder::{build_payload, list_themes, BuildOptions};
use ag_theme::cdp::verify_live;
use ag_theme::daemon::{run as run_daemon, DaemonOptions};
use ag_theme::installer::{
    create_custom_shortcut, delete_custom_shortcut, install, list_custom_shortcuts, print_status,
    start_daemon, stop_daemon, uninstall, InstallOptions, ShortcutSpec,
};
use ag_theme::media_store::{delete_media, import_media_file, list_media};
use ag_theme::paths::AppPaths;
use ag_theme::sys::process_memory_stats;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_help() {
    println!(
        r#"ag-theme v{} — Clean, Security-Hardened Rust Liquid Glass Theme Engine for Antigravity

USAGE:
  ag-theme <COMMAND> [OPTIONS]

COMMANDS:
  build       Compile themes/themes.json + engine/core.js + engine/studio.js -> dist/theme_payload.js
                [--themes <path>] [--core <path>] [--studio <path>] [--out <path>]
  daemon      Run CDP theme daemon in foreground (Ctrl+C to stop)
                [--watch-themes]
  start       Launch silent background Rust daemon (zero console window)
                [--watch-themes]
  stop        Stop running background daemon
  status      Show daemon PID, RAM usage, custom shortcuts, security posture, and CDP port
  shortcut    Create or list/delete dedicated custom shortcut(s) with your own name & image icon
                [--name "<label>"] [--icon "<path to .ico/.png/.jpg>"] [--antigravity-exe <path>] [--start-menu]
                [list] | [remove "<shortcut path>"]
  media       Manage local validated wallpaper images, animated GIF/WebP & MP4/WebM videos
                add <path> | list | remove <fileName>
  install     Build payload, create dedicated shortcut, register daemon auto-start, and start daemon
                [--name "<label>"] [--icon "<path>"] [--no-startup] [--watch-themes] [--antigravity-exe <path>] [--start-menu]
  uninstall   Remove all created custom shortcuts & auto-start, stop daemon, and restore Antigravity UI
  verify      Live CDP inspection (themeActive, zero live blur, zero :has(), sidebar trigger)
  themes      List all configured Liquid Glass presets in themes/themes.json

GLOBAL OPTIONS:
  --root <dir>    Override repository root directory (default: auto-detected)
  -h, --help      Show this help message
  -V, --version   Show version"#,
        env!("CARGO_PKG_VERSION")
    );
}

fn take_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| format!("Missing value for {flag}"))
}

fn run_cli() -> Result<ExitCode, String> {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.is_empty() {
        print_help();
        return Ok(ExitCode::SUCCESS);
    }

    let mut explicit_root: Option<PathBuf> = None;
    let mut filtered: Vec<String> = Vec::with_capacity(raw_args.len());
    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "--root" => {
                let val = take_value(&raw_args, &mut i, "--root")?;
                explicit_root = Some(PathBuf::from(val));
            }
            "-h" | "--help" => {
                print_help();
                return Ok(ExitCode::SUCCESS);
            }
            "-V" | "--version" => {
                println!("ag-theme {}", env!("CARGO_PKG_VERSION"));
                return Ok(ExitCode::SUCCESS);
            }
            other => filtered.push(other.to_string()),
        }
        i += 1;
    }

    let Some(cmd) = filtered.first().map(String::as_str) else {
        print_help();
        return Ok(ExitCode::SUCCESS);
    };
    let rest = &filtered[1..];
    let paths = AppPaths::discover(explicit_root.as_deref());

    match cmd {
        "build" => {
            let mut opts = BuildOptions {
                themes_path: paths.themes_json.clone(),
                core_js_path: paths.core_js.clone(),
                studio_js_path: paths.studio_js.clone(),
                out_path: paths.payload_js.clone(),
            };
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "--themes" => {
                        opts.themes_path = PathBuf::from(take_value(rest, &mut idx, "--themes")?)
                    }
                    "--core" => {
                        opts.core_js_path = PathBuf::from(take_value(rest, &mut idx, "--core")?)
                    }
                    "--studio" => {
                        opts.studio_js_path = PathBuf::from(take_value(rest, &mut idx, "--studio")?)
                    }
                    "--out" => opts.out_path = PathBuf::from(take_value(rest, &mut idx, "--out")?),
                    other => return Err(format!("Unknown build option: {other}")),
                }
                idx += 1;
            }
            let rep = build_payload(&opts).map_err(|e| e.to_string())?;
            println!(
                "[build] Built {} ({:.1} KB in {} ms) with {} preset(s): {}",
                rep.out_path.display(),
                rep.size_bytes as f64 / 1024.0,
                rep.elapsed_ms,
                rep.theme_names.len(),
                rep.theme_names.join(", ")
            );
            Ok(ExitCode::SUCCESS)
        }
        "daemon" => {
            let watch_themes = rest.iter().any(|a| a == "--watch-themes");
            run_daemon(DaemonOptions {
                paths,
                echo_stdout: true,
                watch_themes,
            })
            .map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        "start" => {
            let watch_themes = rest.iter().any(|a| a == "--watch-themes");
            let pid = start_daemon(&paths, watch_themes).map_err(|e| e.to_string())?;
            let ram = process_memory_stats(pid)
                .map(|m| format!(" ({:.2} MB WS)", m.working_set_kb as f64 / 1024.0))
                .unwrap_or_default();
            println!("[start] Rust daemon running silently (PID {pid}){ram}.");
            Ok(ExitCode::SUCCESS)
        }
        "stop" => {
            match stop_daemon(&paths).map_err(|e| e.to_string())? {
                Some(pid) => println!("[stop] Stopped daemon (PID {pid})."),
                None => println!("[stop] Daemon is not running."),
            }
            Ok(ExitCode::SUCCESS)
        }
        "status" => {
            print_status(&paths);
            Ok(ExitCode::SUCCESS)
        }
        "shortcut" => {
            if rest.first().map(String::as_str) == Some("list") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&list_custom_shortcuts(&paths)).unwrap_or_default()
                );
                return Ok(ExitCode::SUCCESS);
            }
            if rest.first().map(String::as_str) == Some("remove") {
                let target = rest
                    .get(1)
                    .ok_or("Usage: ag-theme shortcut remove \"<shortcut path>\"")?;
                let removed = delete_custom_shortcut(&paths, target).map_err(|e| e.to_string())?;
                if removed {
                    println!("[shortcut] Removed custom shortcut: {target}");
                } else {
                    println!("[shortcut] Shortcut not found in install_manifest.json: {target}");
                }
                return Ok(ExitCode::SUCCESS);
            }

            let mut spec = ShortcutSpec::default();
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "--name" => spec.name = Some(take_value(rest, &mut idx, "--name")?),
                    "--icon" => {
                        spec.icon_file = Some(PathBuf::from(take_value(rest, &mut idx, "--icon")?))
                    }
                    "--antigravity-exe" => {
                        spec.antigravity_exe =
                            Some(PathBuf::from(take_value(rest, &mut idx, "--antigravity-exe")?))
                    }
                    "--start-menu" => spec.also_start_menu = true,
                    other => return Err(format!("Unknown shortcut option: {other}")),
                }
                idx += 1;
            }
            create_custom_shortcut(&paths, &spec).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        "media" => {
            let sub = rest.first().map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&list_media(&paths)).unwrap_or_default()
                    );
                    Ok(ExitCode::SUCCESS)
                }
                "add" => {
                    let src = rest.get(1).ok_or("Usage: ag-theme media add <path>")?;
                    let res = import_media_file(&paths, &PathBuf::from(src), None)
                        .map_err(|e| e.to_string())?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&res).unwrap_or_default()
                    );
                    Ok(ExitCode::SUCCESS)
                }
                "remove" => {
                    let fname = rest.get(1).ok_or("Usage: ag-theme media remove <fileName>")?;
                    let ok = delete_media(&paths, fname).map_err(|e| e.to_string())?;
                    if ok {
                        println!("[media] Removed {fname}.");
                    } else {
                        println!("[media] Not found: {fname}.");
                    }
                    Ok(ExitCode::SUCCESS)
                }
                other => Err(format!("Unknown media subcommand '{other}'. Use add | list | remove.")),
            }
        }
        "install" => {
            let mut opts = InstallOptions::default();
            let mut idx = 0;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "--no-startup" => opts.no_startup = true,
                    "--watch-themes" => opts.watch_themes = true,
                    "--start-menu" => opts.shortcut.also_start_menu = true,
                    "--name" => opts.shortcut.name = Some(take_value(rest, &mut idx, "--name")?),
                    "--icon" => {
                        opts.shortcut.icon_file =
                            Some(PathBuf::from(take_value(rest, &mut idx, "--icon")?))
                    }
                    "--antigravity-exe" => {
                        opts.shortcut.antigravity_exe =
                            Some(PathBuf::from(take_value(rest, &mut idx, "--antigravity-exe")?))
                    }
                    other => return Err(format!("Unknown install option: {other}")),
                }
                idx += 1;
            }
            install(&paths, &opts).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        "uninstall" => {
            uninstall(&paths).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        "verify" => {
            let outcome = verify_live().map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&outcome.results).unwrap_or_default()
            );
            if outcome.themed_count == 0 {
                eprintln!("[verify] FAIL: #ag-theme-active not active on any page.");
                return Ok(ExitCode::from(1));
            }
            if outcome.has_live_blur {
                eprintln!(
                    "[verify] FAIL: Detected live backdrop-filter blur rule in injected style or modal."
                );
                return Ok(ExitCode::from(1));
            }
            if outcome.has_has_selector {
                eprintln!("[verify] FAIL: Detected :has() selector in injected style.");
                return Ok(ExitCode::from(1));
            }
            if outcome.main_world_bridge_leaked {
                eprintln!(
                    "[verify] FAIL: Privileged CDP bindings leaked into Main World (expected isolated world)."
                );
                return Ok(ExitCode::from(1));
            }
            println!(
                "[verify] PASS: {}/{} page(s) themed on CDP port {} (isolated bridge verified, zero live blur, zero :has(), CSP intact).",
                outcome.themed_count, outcome.total_count, outcome.port
            );
            Ok(ExitCode::SUCCESS)
        }
        "themes" => {
            let list = list_themes(&paths.themes_json).map_err(|e| e.to_string())?;
            println!("Configured Liquid Glass presets ({}):", list.len());
            for item in list {
                let mut tags = Vec::new();
                tags.push(if item.is_light { "light" } else { "dark" });
                tags.push(if item.has_wallpaper {
                    "wallpaper"
                } else if item.has_mesh {
                    "procedural-mesh"
                } else {
                    "pure-css"
                });
                println!("  - {} [{}] — {}", item.name, tags.join(", "), item.concept);
            }
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!(
            "Unknown command '{other}'. Run 'ag-theme --help' for usage."
        )),
    }
}

fn main() -> ExitCode {
    match run_cli() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("[ag-theme] Error: {err}");
            ExitCode::from(1)
        }
    }
}
