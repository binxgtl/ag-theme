use crate::paths::read_port_info;
use crate::ws::{WsClient, WsEvent};
use crate::Result;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const MAX_HTTP_BODY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct CdpTarget {
    pub id: String,
    #[serde(rename = "type", default)]
    pub target_type: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(rename = "webSocketDebuggerUrl", default)]
    pub web_socket_debugger_url: String,
}

#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    pub port: u16,
    pub results: Vec<Value>,
    pub themed_count: usize,
    pub total_count: usize,
    pub has_live_blur: bool,
    pub has_has_selector: bool,
    pub main_world_bridge_leaked: bool,
}

pub const INSPECT_EXPR: &str = r#"(() => {
    const styleEl = document.getElementById('ag-theme-active');
    const metricsEl = document.getElementById('ag-theme-metrics');
    const shellEl = document.querySelector('.agy-shell');
    const projPill = document.querySelector('[data-testid="project-selector-trigger"]');
    const envPill = document.querySelector('[aria-label="Select Environment"]');
    const scrollers = Array.from(document.querySelectorAll('.overflow-y-auto, [data-main-content-body], [data-side-panel-body]'));
    const liveBlurScrollers = scrollers.filter((el) => /blur\(/i.test(getComputedStyle(el).backdropFilter || ''));
    const shellBackdrop = shellEl ? (getComputedStyle(shellEl).backdropFilter || 'none') : 'none';
    const hasLiveBlurRule = /blur\(/i.test(shellBackdrop) || liveBlurScrollers.length > 0;
    const styleText = styleEl ? styleEl.textContent : '';
    const metricsText = metricsEl ? metricsEl.textContent : '';
    const styleBytes = styleText.length;
    const metricsBytes = metricsText.length;
    const hasSelectorCount = (styleText.match(/:has\(/g) || []).length;
    const styleHasLiveBlur = /backdrop-filter\s*:\s*(?!none\b)[^;]*blur\(/i.test(styleText);
    const modalEl = document.getElementById('ag-theme-modal-backdrop');
    const modalHasLiveBlur = modalEl ? /blur\(/i.test(getComputedStyle(modalEl).backdropFilter || '') : false;
    const mainWorldBridgeLeaked = typeof window.agThemeAction !== 'undefined' || typeof window.agThemeSaveConfig !== 'undefined';
    const turboRewrittenRules = parseInt(document.documentElement?.dataset?.agTurboRewritten || '0', 10) || 0;
    const turboOffscreenPaused = document.querySelectorAll('[data-ag-offscreen="1"]').length;
    return {
        url: location.href,
        viewport: { width: window.innerWidth, height: window.innerHeight },
        themeActive: Boolean(styleEl),
        activeTheme: localStorage.getItem('ag_theme_name_v1') || null,
        shellFound: Boolean(shellEl),
        shellBgImagePresent: shellEl ? getComputedStyle(shellEl).backgroundImage !== 'none' : false,
        prebakedGlassPresent: metricsText.includes('background-image:url('),
        hasBrowserHole: document.body.dataset.hasBrowserHole || null,
        shellHoleActive: shellEl ? shellEl.getAttribute('data-ag-hole-active') : null,
        projectPillBg: projPill ? getComputedStyle(projPill).backgroundColor : null,
        envPillBg: envPill ? getComputedStyle(envPill).backgroundColor : null,
        scrollerCount: scrollers.length,
        liveBlurScrollerCount: liveBlurScrollers.length,
        hasLiveBlurRule,
        styleBytes,
        metricsBytes,
        hasSelectorCount,
        styleHasLiveBlur,
        modalHasLiveBlur,
        mainWorldBridgeLeaked,
        turboRewrittenRules,
        turboOffscreenPaused,
        settingsTriggerPresent: Boolean(document.getElementById('ag-theme-sidebar-btn')),
        composerPresent: Boolean(document.querySelector('.surface-composer')),
    };
})()"#;

/// Safe Main-World cleanup expression: signals isolated world teardown + removes injected DOM/style nodes.
pub const REMOVE_THEME_EXPR: &str = r#"(() => {
    try { window.dispatchEvent(new CustomEvent('ag-theme-cleanup')); } catch (e) {}
    if (window.__AG_THEME_REMOVE__) { try { window.__AG_THEME_REMOVE__(); } catch (e) {} }
    for (const id of ['ag-theme-active','ag-theme-metrics','ag-theme-sidebar-btn','ag-theme-settings-btn','ag-theme-modal-backdrop','ag-theme-media-layer','ag-theme-fx-canvas']) {
        const n = document.getElementById(id);
        if (n) n.remove();
    }
    if (window.electronNative && typeof window.electronNative.setTitleBarOverlay === 'function') {
        try { window.electronNative.setTitleBarOverlay({ color: '#111114', symbolColor: '#f8fafc' }); } catch (e) {}
    }
})()"#;

/// Extracts exact `scheme://authority` origin from an URL for strict origin pinning.
pub fn origin_of_url(url: &str) -> Option<String> {
    let scheme_end = url.find("://")?;
    let scheme = &url[..scheme_end];
    if scheme.is_empty() {
        return None;
    }
    let rest = &url[scheme_end + 3..];
    let auth_end = rest.find(&['/', '?', '#'][..]).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() {
        return None;
    }
    Some(format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase()
    ))
}

fn has_valid_loopback_port(rest: &str) -> bool {
    let port_str = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    !port_str.is_empty()
        && port_str.bytes().all(|b| b.is_ascii_digit())
        && port_str.parse::<u16>().map(|p| p > 0).unwrap_or(false)
}

/// Checks whether a CDP target title belongs to the Antigravity UI shell
/// (e.g. `"Antigravity"` on boot/home, or `"<Conversation> - <Project> - Antigravity"`).
pub fn is_antigravity_title(title: &str) -> bool {
    let t = title.trim();
    t.eq_ignore_ascii_case("antigravity")
        || t.ends_with(" - Antigravity")
        || t.ends_with(" \u{2014} Antigravity")
        || t.ends_with(" | Antigravity")
        || t.starts_with("Antigravity - ")
        || t.starts_with("Antigravity \u{2014} ")
}

/// Checks whether a loopback URL carries Antigravity's bootstrap hash token (`/#t=<hex>`).
fn has_antigravity_bootstrap_token(url: &str) -> bool {
    let Some(pos) = url.find("/#t=") else {
        return false;
    };
    let token = &url[pos + 4..];
    token.len() >= 16
        && token.len() <= 128
        && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Strictly allows ONLY verified Antigravity UI origins:
/// - `https://127.0.0.1:<numeric_port>/...` (Antigravity <= 2.39)
/// - `http://127.0.0.1:<numeric_port>/...` (Antigravity >= 2.40; additionally gated by
///   `is_allowed_antigravity_target` title/token filtering and daemon pre-injection runtime attestation)
/// - `vscode-file://vscode-app/...`
/// Rejects arbitrary external domains (even if their path contains `workbench` or `launchpad`),
/// non-numeric/zero ports, userinfo spoofs, `devtools://`, `chrome-extension://`, `data:`, and `about:`.
pub fn is_allowed_antigravity_url(url: &str) -> bool {
    if let Some(rest) = url.strip_prefix("https://127.0.0.1:") {
        return has_valid_loopback_port(rest);
    }
    if let Some(rest) = url.strip_prefix("http://127.0.0.1:") {
        return has_valid_loopback_port(rest);
    }
    if let Some(rest) = url.strip_prefix("vscode-file://vscode-app/") {
        return !rest.is_empty();
    }
    false
}

/// Target-level filter combining URL origin validation with Antigravity identity checks
/// for plain `http://127.0.0.1:<port>` targets so arbitrary local dev servers (e.g., Vite/Next.js)
/// are never mistaken for the Antigravity UI shell.
pub fn is_allowed_antigravity_target(target: &CdpTarget) -> bool {
    if !is_allowed_antigravity_url(&target.url) {
        return false;
    }
    if target.url.starts_with("http://127.0.0.1:") {
        return is_antigravity_title(&target.title) || has_antigravity_bootstrap_token(&target.url);
    }
    true
}

/// Zero-dependency HTTP/1.1 GET for loopback CDP endpoints (`http://127.0.0.1:<port>/json`).
pub fn fetch_targets(port: u16, timeout: Duration) -> Result<Vec<CdpTarget>> {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let _ = stream.set_nodelay(true);

    let req = format!(
        "GET /json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;

    let mut raw = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Err("CDP /json closed before HTTP headers completed".into());
        }
        raw.extend_from_slice(&tmp[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if raw.len() > 64 * 1024 {
            return Err("CDP /json HTTP response headers too large".into());
        }
    };

    let headers = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let status_line = headers.lines().next().unwrap_or("");
    if !status_line.contains(" 200") {
        return Err(format!("CDP /json returned non-200 status: {status_line}").into());
    }

    let content_length: Option<usize> = headers.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("content-length") {
            v.trim().parse::<usize>().ok()
        } else {
            None
        }
    });

    let is_chunked = headers.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });

    let body_start = header_end + 4;
    let body_bytes = if let Some(expected_len) = content_length {
        if expected_len > MAX_HTTP_BODY_BYTES {
            return Err("CDP /json response exceeds 4 MiB limit".into());
        }
        let mut body = Vec::with_capacity(expected_len);
        let already = &raw[body_start..];
        let take = already.len().min(expected_len);
        body.extend_from_slice(&already[..take]);
        if body.len() < expected_len {
            let cur = body.len();
            body.resize(expected_len, 0);
            stream.read_exact(&mut body[cur..])?;
        }
        body
    } else if is_chunked {
        let mut chunk_buf = raw[body_start..].to_vec();
        while !chunk_buf.windows(5).any(|w| w == b"0\r\n\r\n") {
            let n = stream.read(&mut tmp)?;
            if n == 0 {
                break;
            }
            if chunk_buf.len().saturating_add(n) > MAX_HTTP_BODY_BYTES {
                return Err("CDP /json chunked body exceeds 4 MiB limit".into());
            }
            chunk_buf.extend_from_slice(&tmp[..n]);
        }
        decode_chunked(&chunk_buf)?
    } else {
        let mut body = raw[body_start..].to_vec();
        loop {
            let n = stream.read(&mut tmp)?;
            if n == 0 {
                break;
            }
            if body.len().saturating_add(n) > MAX_HTTP_BODY_BYTES {
                return Err("CDP /json body exceeds 4 MiB limit".into());
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body
    };

    let targets: Vec<CdpTarget> = serde_json::from_slice(&body_bytes)?;
    Ok(targets)
}

pub fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    loop {
        let crlf = data
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or("Invalid chunked encoding: missing chunk size CRLF")?;
        let size_str = std::str::from_utf8(&data[..crlf])?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let chunk_len = usize::from_str_radix(size_str, 16)?;
        data = &data[crlf + 2..];
        if chunk_len == 0 {
            break;
        }
        if data.len() < chunk_len + 2 {
            return Err("Invalid chunked encoding: truncated chunk".into());
        }
        out.extend_from_slice(&data[..chunk_len]);
        data = &data[chunk_len + 2..];
    }
    Ok(out)
}

pub fn filter_antigravity_pages(targets: Vec<CdpTarget>) -> Vec<CdpTarget> {
    targets
        .into_iter()
        .filter(|t| {
            if t.target_type != "page" || t.web_socket_debugger_url.is_empty() {
                return false;
            }
            if !t.web_socket_debugger_url.starts_with("ws://127.0.0.1:")
                && !t.web_socket_debugger_url.starts_with("ws://localhost:")
            {
                return false;
            }
            is_allowed_antigravity_target(t)
        })
        .collect()
}

pub fn connect_ws(ws_url: &str, read_timeout: Duration) -> Result<WsClient> {
    WsClient::connect(ws_url, read_timeout)
}

pub fn evaluate_once(
    ws_url: &str,
    expression: &str,
    return_by_value: bool,
    await_promise: bool,
    timeout: Duration,
) -> Result<Value> {
    let mut ws = connect_ws(ws_url, Duration::from_millis(250))?;
    let payload = json!({
        "id": 1,
        "method": "Runtime.evaluate",
        "params": {
            "expression": expression,
            "returnByValue": return_by_value,
            "awaitPromise": await_promise,
        }
    });
    ws.send_text(&payload.to_string())?;

    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match ws.read_event()? {
            WsEvent::Text(txt) => {
                if let Ok(msg) = serde_json::from_str::<Value>(&txt) {
                    if msg.get("id").and_then(Value::as_u64) == Some(1) {
                        ws.close();
                        if let Some(err) = msg.get("error") {
                            let err_msg = err
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("CDP error");
                            return Err(err_msg.into());
                        }
                        if let Some(ex) = msg.pointer("/result/exceptionDetails") {
                            let text = ex
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or("Runtime exception");
                            return Err(text.into());
                        }
                        return Ok(msg
                            .pointer("/result/result/value")
                            .cloned()
                            .unwrap_or(Value::Null));
                    }
                }
            }
            WsEvent::Ping(data) => {
                let _ = ws.send_pong(&data);
            }
            WsEvent::Close => break,
            WsEvent::Timeout | WsEvent::Binary(_) | WsEvent::Pong(_) => continue,
        }
    }

    ws.close();
    Err("CDP evaluation timeout".into())
}

pub fn verify_live() -> Result<VerifyOutcome> {
    let info = read_port_info().ok_or_else(|| {
        format!(
            "DevToolsActivePort not found at: {}. Launch Antigravity via your dedicated Liquid Glass shortcut first.",
            crate::paths::resolve_port_file().display()
        )
    })?;

    let targets = fetch_targets(info.port, Duration::from_millis(2500))?;
    let pages = filter_antigravity_pages(targets);
    if pages.is_empty() {
        return Err(format!(
            "No Antigravity CDP page targets found on port {}.",
            info.port
        )
        .into());
    }

    let mut results = Vec::with_capacity(pages.len());
    let mut themed_count = 0usize;
    let mut has_live_blur = false;
    let mut has_has_selector = false;
    let mut main_world_bridge_leaked = false;

    for page in &pages {
        let mut report = evaluate_once(
            &page.web_socket_debugger_url,
            INSPECT_EXPR,
            true,
            true,
            Duration::from_secs(4),
        )?;
        let active = report
            .get("themeActive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let live_blur = report
            .get("hasLiveBlurRule")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || report
                .get("styleHasLiveBlur")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            || report
                .get("modalHasLiveBlur")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let has_count = report
            .get("hasSelectorCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let bridge_leaked = report
            .get("mainWorldBridgeLeaked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if active {
            themed_count += 1;
            if live_blur {
                has_live_blur = true;
            }
            if has_count > 0 {
                has_has_selector = true;
            }
            if bridge_leaked {
                main_world_bridge_leaked = true;
            }
        }
        if let Some(obj) = report.as_object_mut() {
            obj.insert("id".into(), Value::String(page.id.clone()));
            obj.insert("title".into(), Value::String(page.title.clone()));
        }
        results.push(report);
    }

    Ok(VerifyOutcome {
        port: info.port,
        results,
        themed_count,
        total_count: pages.len(),
        has_live_blur,
        has_has_selector,
        main_world_bridge_leaked,
    })
}

pub fn cleanup_open_pages() -> Result<usize> {
    let Some(info) = read_port_info() else {
        return Ok(0);
    };
    let targets = fetch_targets(info.port, Duration::from_millis(2000))?;
    let pages = filter_antigravity_pages(targets);
    let mut cleared = 0usize;
    for page in pages {
        if evaluate_once(
            &page.web_socket_debugger_url,
            REMOVE_THEME_EXPR,
            false,
            false,
            Duration::from_millis(2500),
        )
        .is_ok()
        {
            cleared += 1;
        }
    }
    Ok(cleared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_strictly_verified_antigravity_origins() {
        let targets = vec![
            CdpTarget {
                id: "1".into(),
                target_type: "page".into(),
                title: "UI".into(),
                url: "https://127.0.0.1:53265/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/1".into(),
            },
            CdpTarget {
                id: "2".into(),
                target_type: "page".into(),
                title: "LocalDev".into(),
                url: "http://127.0.0.1:5173/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/2".into(),
            },
            CdpTarget {
                id: "3".into(),
                target_type: "page".into(),
                title: "ExternalWorkbenchSpoof".into(),
                url: "https://evil.example/workbench".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/3".into(),
            },
            CdpTarget {
                id: "4".into(),
                target_type: "page".into(),
                title: "VscodeWorkbench".into(),
                url: "vscode-file://vscode-app/workbench.html".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/4".into(),
            },
            CdpTarget {
                id: "5".into(),
                target_type: "page".into(),
                title: "RemoteWs".into(),
                url: "https://127.0.0.1:53265/".into(),
                web_socket_debugger_url: "ws://192.168.1.9:9000/devtools/page/5".into(),
            },
            CdpTarget {
                id: "6".into(),
                target_type: "page".into(),
                title: "Check MSBuild In PATH - silicategooon - Antigravity".into(),
                url: "http://127.0.0.1:52303/c/d78e77d9-c0dd-4a63-8372-6aea3a002275".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/6".into(),
            },
            CdpTarget {
                id: "7".into(),
                target_type: "page".into(),
                title: "Antigravity".into(),
                url: "http://127.0.0.1:52303/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/7".into(),
            },
            CdpTarget {
                id: "8".into(),
                target_type: "page".into(),
                title: "127.0.0.1:52303/#t=0123456789abcdef0123456789abcdef".into(),
                url: "http://127.0.0.1:52303/#t=0123456789abcdef0123456789abcdef".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/8".into(),
            },
            CdpTarget {
                id: "9".into(),
                target_type: "page".into(),
                title: "Antigravity".into(),
                url: "http://127.0.0.1:52303@evil.example/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/9".into(),
            },
            CdpTarget {
                id: "10".into(),
                target_type: "page".into(),
                title: "Antigravity".into(),
                url: "http://127.0.0.1:0/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/10".into(),
            },
            CdpTarget {
                id: "11".into(),
                target_type: "page".into(),
                title: "Antigravity".into(),
                url: "http://evil.example/c/abc".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/11".into(),
            },
            CdpTarget {
                id: "12".into(),
                target_type: "page".into(),
                title: "My Antigravity Docs".into(),
                url: "http://127.0.0.1:3000/".into(),
                web_socket_debugger_url: "ws://127.0.0.1:9000/devtools/page/12".into(),
            },
        ];

        let filtered = filter_antigravity_pages(targets);
        let ids: Vec<&str> = filtered.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "4", "6", "7", "8"]);
        assert_eq!(
            origin_of_url("https://127.0.0.1:53265/c/abc").as_deref(),
            Some("https://127.0.0.1:53265")
        );
        assert_eq!(
            origin_of_url("http://127.0.0.1:52303/c/abc").as_deref(),
            Some("http://127.0.0.1:52303")
        );
    }
}
