use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;

use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::{info, warn};

use crate::manager::{DownloadManager, NewDownloadRequest};

pub const BRIDGE_ADDR: &str = "127.0.0.1:41920";

#[derive(Debug, Deserialize)]
struct ApiAddRequest {
    url: String,
    filename: Option<String>,
    referrer: Option<String>,
    cookies: Option<String>,
    /// "GET" (default) or "POST" when the extension captured a browser form submission.
    method: Option<String>,
    body: Option<String>,
    content_type: Option<String>,
    strict: Option<bool>,
    connections: Option<usize>,
    auto_extract: Option<bool>,
}

/// Starts the localhost HTTP/JSON bridge used by the Manifest V3 browser extension.
pub fn spawn_bridge(
    manager: DownloadManager,
    rt: &tokio::runtime::Handle,
    online: Arc<AtomicBool>,
    extension_seen: Arc<AtomicBool>,
    show_requested: Arc<AtomicBool>,
    native_hwnd: Arc<AtomicIsize>,
    wake_ctx: eframe::egui::Context,
) {
    rt.spawn(async move {
        let listener = match TcpListener::bind(BRIDGE_ADDR).await {
            Ok(l) => {
                online.store(true, Ordering::Relaxed);
                info!("Browser extension bridge listening on http://{BRIDGE_ADDR}");
                l
            }
            Err(err) => {
                online.store(false, Ordering::Relaxed);
                warn!("Failed to bind browser bridge on {BRIDGE_ADDR}: {err}");
                return;
            }
        };

        loop {
            match listener.accept().await {
                Ok((stream, _addr)) => {
                    let mgr = manager.clone();
                    let ext_flag = extension_seen.clone();
                    let show_flag = show_requested.clone();
                    let hwnd = native_hwnd.clone();
                    let ctx = wake_ctx.clone();
                    tokio::spawn(async move {
                        let _ = handle_connection(stream, mgr, ext_flag, show_flag, hwnd, ctx).await;
                    });
                }
                Err(err) => {
                    warn!("Bridge accept error: {err}");
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
async fn handle_connection(
    mut stream: TcpStream,
    manager: DownloadManager,
    extension_seen: Arc<AtomicBool>,
    show_requested: Arc<AtomicBool>,
    native_hwnd: Arc<AtomicIsize>,
    wake_ctx: eframe::egui::Context,
) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let mut temp = [0u8; 2048];
    let header_end;

    loop {
        let n = stream.read(&mut temp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&temp[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > 64 * 1024 {
            send_json(
                &mut stream,
                431,
                "Request Header Fields Too Large",
                r#"{"error":"headers too large"}"#,
            )
            .await?;
            return Ok(());
        }
    }

    let (method, full_path, content_length, is_ext_header) = {
        let header_str = String::from_utf8_lossy(&buf[..header_end]);
        let mut lines = header_str.lines();
        let request_line = lines.next().unwrap_or("");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let full_path = parts.next().unwrap_or("").to_string();

        let mut content_length = 0usize;
        let mut is_ext_header = false;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("content-length") {
                    content_length = val.parse::<usize>().ok().unwrap_or(0);
                } else if key.eq_ignore_ascii_case("x-prism-extension") && val == "1" {
                    is_ext_header = true;
                }
            }
        }

        (method, full_path, content_length, is_ext_header)
    };

    let (route, query) = match full_path.split_once('?') {
        Some((r, q)) => (r, q),
        None => (full_path.as_str(), ""),
    };

    // Detect the browser extension connecting via explicit header, `?ext=1`, or real download handoff.
    if is_ext_header || query.contains("ext=1") {
        let was_seen = extension_seen.swap(true, Ordering::Relaxed);
        if !was_seen {
            wake_ctx.request_repaint();
        }
    }

    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = stream.read(&mut temp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&temp[..n]);
    }
    let body = &buf[body_start..buf.len().min(body_start + content_length)];

    match (method.as_str(), route) {
        ("OPTIONS", _) => {
            let resp = "HTTP/1.1 204 No Content\r\n\
                        Access-Control-Allow-Origin: *\r\n\
                        Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
                        Access-Control-Allow-Headers: Content-Type, X-Prism-Extension\r\n\
                        Content-Length: 0\r\n\
                        Connection: close\r\n\r\n";
            stream.write_all(resp.as_bytes()).await?;
        }
        ("GET", "/api/health") => {
            let cfg = manager.config();
            let json = serde_json::json!({
                "ok": true,
                "app": "prism-downloader",
                "version": env!("CARGO_PKG_VERSION"),
                "autopilot_enabled": cfg.autopilot_enabled,
                "connections": cfg.connections,
                "auto_extract_zip": cfg.auto_extract_zip,
            })
            .to_string();
            send_json(&mut stream, 200, "OK", &json).await?;
        }
        ("GET", "/api/config") => {
            let cfg = manager.config();
            let json = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
            send_json(&mut stream, 200, "OK", &json).await?;
        }
        ("GET", "/api/downloads") => {
            let items = manager.snapshot();
            let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
            send_json(&mut stream, 200, "OK", &json).await?;
        }
        ("POST", "/api/downloads") => match serde_json::from_slice::<ApiAddRequest>(body) {
            Ok(req)
                if req.url.starts_with("http://")
                    || req.url.starts_with("https://")
                    || req.url.to_ascii_lowercase().starts_with("magnet:?") =>
            {
                let method = req
                    .method
                    .as_deref()
                    .unwrap_or("GET")
                    .trim()
                    .to_ascii_uppercase();
                if method != "GET" && method != "POST" {
                    send_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        r#"{"error":"unsupported HTTP method"}"#,
                    )
                    .await?;
                    return Ok(());
                }
                if method == "POST" && req.body.as_deref().map(str::len).unwrap_or(0) > 2 * 1024 * 1024
                {
                    send_json(
                        &mut stream,
                        413,
                        "Payload Too Large",
                        r#"{"error":"form body too large to replay"}"#,
                    )
                    .await?;
                    return Ok(());
                }
                let post_body = if method == "POST" {
                    Some(req.body.clone().unwrap_or_default())
                } else {
                    None
                };
                let content_type = req.content_type.clone();

                // Probe before taking over the browser download. If the link only resolves to an
                // HTML challenge/login page, decline it so the extension resumes Chrome instead of
                // Prism saving a tiny HTML file. POST handoffs replay the captured form body.
                let probe = tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    prism_core::inspect_download_with_request(
                        &req.url,
                        req.referrer.as_deref(),
                        req.cookies.as_deref(),
                        req.filename.as_deref(),
                        req.strict.unwrap_or(false),
                        &method,
                        post_body.as_deref(),
                        content_type.as_deref(),
                    ),
                )
                .await;

                let info = match probe {
                    Ok(Ok(info)) => info,
                    Ok(Err(err)) => {
                        let msg = serde_json::json!({ "error": err.to_string() }).to_string();
                        send_json(&mut stream, 422, "Unprocessable Entity", &msg).await?;
                        return Ok(());
                    }
                    Err(_) => {
                        let msg = serde_json::json!({
                            "error": "Timed out checking this link — continuing in the browser."
                        })
                        .to_string();
                        send_json(&mut stream, 504, "Gateway Timeout", &msg).await?;
                        return Ok(());
                    }
                };

                if !info.downloadable {
                    let msg = serde_json::json!({
                        "error": info.reason.unwrap_or_else(|| {
                            "This link cannot be downloaded directly by Prism — continuing in the browser.".to_string()
                        })
                    })
                    .to_string();
                    send_json(&mut stream, 422, "Unprocessable Entity", &msg).await?;
                    return Ok(());
                }

                let filename = choose_filename(req.filename, info.suggested_filename);
                extension_seen.store(true, Ordering::Relaxed);
                let entry = manager.enqueue(NewDownloadRequest {
                    url: req.url,
                    filename,
                    referrer: req.referrer,
                    cookies: req.cookies,
                    http_method: Some(method),
                    body: post_body,
                    content_type,
                    connections: req.connections,
                    auto_extract: req.auto_extract,
                });
                // Pop Prism to the foreground immediately (even when hidden in tray!).
                show_requested.store(true, Ordering::Relaxed);
                crate::restore_native_window(&native_hwnd, &wake_ctx);

                let json = serde_json::to_string(&entry).unwrap_or_else(|_| "{}".into());
                send_json(&mut stream, 201, "Created", &json).await?;
            }
            Ok(_) => {
                send_json(&mut stream, 400, "Bad Request", r#"{"error":"invalid URL scheme"}"#)
                    .await?;
            }
            Err(err) => {
                let msg = serde_json::json!({ "error": err.to_string() }).to_string();
                send_json(&mut stream, 400, "Bad Request", &msg).await?;
            }
        },
        _ => {
            send_json(&mut stream, 404, "Not Found", r#"{"error":"not found"}"#).await?;
        }
    }

    Ok(())
}

fn choose_filename(requested: Option<String>, suggested: Option<String>) -> Option<String> {
    let requested = requested
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    match (requested, suggested) {
        (Some(req), Some(sug))
            if Path::new(&req).extension().is_none()
                && Path::new(&sug).extension().is_some() =>
        {
            Some(sug)
        }
        (Some(req), _) => Some(req),
        (None, sug) => sug,
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn send_json(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    body: &str,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\n\
         Content-Type: application/json\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::choose_filename;

    #[test]
    fn prefers_probe_filename_when_browser_name_has_no_extension() {
        assert_eq!(
            choose_filename(Some("file".into()), Some("report.pdf".into())),
            Some("report.pdf".into())
        );
        assert_eq!(
            choose_filename(Some("report.zip".into()), Some("other.pdf".into())),
            Some("report.zip".into())
        );
        assert_eq!(
            choose_filename(None, Some("page.html".into())),
            Some("page.html".into())
        );
        assert_eq!(choose_filename(Some("file".into()), None), Some("file".into()));
        assert_eq!(choose_filename(Some("  ".into()), None), None);
    }
}
