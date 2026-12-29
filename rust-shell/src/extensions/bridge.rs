use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_SSE_CLIENTS: usize = 128;
const SSE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
const RPC_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Deserialize)]
pub struct ExtensionRpcRequest {
    pub ext_key: String,
    #[serde(default)]
    pub wv2_id: Option<String>,
    pub method: String,
    #[serde(default)]
    pub args: Vec<Value>,
}

#[derive(Debug, Serialize)]
pub struct ExtensionRpcResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ExtensionRpcResponse {
    pub fn ok(result: Value) -> Self {
        Self {
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            result: None,
            error: Some(msg.into()),
        }
    }
}

enum SseCommand {
    AddClient {
        ext_key: Option<String>,
        stream: TcpStream,
    },
    Broadcast {
        frame: Vec<u8>,
        target_ext: Option<String>,
    },
}

pub struct ExtensionBridge {
    pub port: u16,
    pub token: String,
    sse_tx: mpsc::Sender<SseCommand>,
}

impl ExtensionBridge {
    pub fn start<F>(dispatch_rpc: F) -> std::io::Result<Self>
    where
        F: Fn(ExtensionRpcRequest, mpsc::Sender<ExtensionRpcResponse>) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let token = generate_session_token();
        let (sse_tx, sse_rx) = mpsc::channel::<SseCommand>();

        // Dedicated non-blocking SSE dispatcher thread so broadcast_event() never blocks the UI thread
        // and dead/suspended Service Worker sockets are pruned periodically via heartbeats.
        thread::Builder::new()
            .name("chromanion-ext-sse".into())
            .spawn(move || run_sse_dispatcher(sse_rx))?;

        let sse_tx_accept = sse_tx.clone();
        let token_clone = token.clone();
        let dispatcher = Arc::new(dispatch_rpc);

        thread::Builder::new()
            .name("chromanion-ext-bridge".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let sse_sender = sse_tx_accept.clone();
                    let expected_token = token_clone.clone();
                    let dispatch = Arc::clone(&dispatcher);
                    thread::spawn(move || {
                        handle_connection(stream, &expected_token, sse_sender, dispatch);
                    });
                }
            })?;

        Ok(Self {
            port,
            token,
            sse_tx,
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn broadcast_event(&self, event_name: &str, payload: Value, target_ext: Option<&str>) {
        let msg = serde_json::json!({
            "event": event_name,
            "payload": payload,
            "target_ext": target_ext,
        });
        let frame = format!("data: {msg}\n\n").into_bytes();
        let _ = self.sse_tx.send(SseCommand::Broadcast {
            frame,
            target_ext: target_ext.map(|s| s.to_string()),
        });
    }
}

fn run_sse_dispatcher(rx: mpsc::Receiver<SseCommand>) {
    let mut clients: Vec<(Option<String>, TcpStream)> = Vec::new();
    let ping = b": ping\n\n";

    loop {
        match rx.recv_timeout(SSE_HEARTBEAT_INTERVAL) {
            Ok(SseCommand::AddClient { ext_key, mut stream }) => {
                if stream.write_all(b": connected\n\n").is_ok() && stream.flush().is_ok() {
                    if clients.len() >= MAX_SSE_CLIENTS {
                        clients.remove(0);
                    }
                    clients.push((ext_key, stream));
                }
            }
            Ok(SseCommand::Broadcast { frame, target_ext }) => {
                clients.retain_mut(|(client_ext, stream)| {
                    if let Some(ref target) = target_ext {
                        if let Some(cext) = client_ext.as_ref() {
                            if cext != target {
                                return true;
                            }
                        }
                    }
                    stream.write_all(&frame).is_ok() && stream.flush().is_ok()
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                clients.retain_mut(|(_, stream)| {
                    stream.write_all(ping).is_ok() && stream.flush().is_ok()
                });
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn generate_session_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut hex = String::with_capacity(48);
    for i in 0..3u64 {
        let rs = RandomState::new();
        let mut hasher = rs.build_hasher();
        hasher.write_u128(nanos);
        hasher.write_u64(pid);
        hasher.write_u64(i);
        let part = hasher.finish();
        hex.push_str(&format!("{part:016x}"));
    }
    hex
}

fn handle_connection<F>(
    mut stream: TcpStream,
    expected_token: &str,
    sse_tx: mpsc::Sender<SseCommand>,
    dispatch: Arc<F>,
) where
    F: Fn(ExtensionRpcRequest, mpsc::Sender<ExtensionRpcResponse>) + Send + Sync + 'static,
{
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path_and_query = parts[1];
    let path = path_and_query
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(path_and_query);

    let mut content_length: usize = 0;
    let mut header_token = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            } else if key == "x-chromanion-token" {
                header_token = val.to_string();
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\n\
            Access-Control-Allow-Origin: *\r\n\
            Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
            Access-Control-Allow-Headers: Content-Type, X-Chromanion-Token\r\n\
            Access-Control-Allow-Private-Network: true\r\n\
            Access-Control-Max-Age: 86400\r\n\
            Content-Length: 0\r\n\
            Connection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    if method == "GET" && path == "/health" {
        let query_token = extract_query_param(path_and_query, "token").unwrap_or_default();
        if header_token != expected_token && query_token != expected_token {
            write_json_response(&mut stream, 403, r#"{"ok":false,"error":"invalid token"}"#);
            return;
        }
        write_json_response(&mut stream, 200, r#"{"ok":true}"#);
        return;
    }

    if method == "GET" && path == "/events" {
        let query_token = extract_query_param(path_and_query, "token").unwrap_or_default();
        if query_token != expected_token {
            write_json_response(&mut stream, 403, r#"{"ok":false,"error":"invalid token"}"#);
            return;
        }
        let ext_key = extract_query_param(path_and_query, "ext").filter(|s| !s.is_empty());
        let _ = stream.set_read_timeout(None);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let headers = "HTTP/1.1 200 OK\r\n\
            Content-Type: text/event-stream; charset=utf-8\r\n\
            Cache-Control: no-cache, no-transform\r\n\
            Connection: keep-alive\r\n\
            X-Content-Type-Options: nosniff\r\n\
            Access-Control-Allow-Origin: *\r\n\
            Access-Control-Allow-Private-Network: true\r\n\r\n";
        if stream.write_all(headers.as_bytes()).is_ok() && stream.flush().is_ok() {
            let _ = sse_tx.send(SseCommand::AddClient { ext_key, stream });
        }
        return;
    }

    if method == "POST" && path == "/rpc" {
        if header_token != expected_token {
            write_json_response(&mut stream, 403, r#"{"ok":false,"error":"invalid token"}"#);
            return;
        }
        if content_length > 2 * 1024 * 1024 {
            write_json_response(&mut stream, 413, r#"{"ok":false,"error":"payload too large"}"#);
            return;
        }
        let mut body = vec![0u8; content_length];
        if reader.read_exact(&mut body).is_err() {
            write_json_response(&mut stream, 400, r#"{"ok":false,"error":"failed to read body"}"#);
            return;
        }
        let req: ExtensionRpcRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                let err_json = serde_json::to_string(&ExtensionRpcResponse::err(format!("invalid json: {e}")))
                    .unwrap_or_else(|_| r#"{"ok":false}"#.to_string());
                write_json_response(&mut stream, 400, &err_json);
                return;
            }
        };

        let (tx, rx) = mpsc::channel();
        dispatch(req, tx);

        let reply = rx
            .recv_timeout(RPC_TIMEOUT)
            .unwrap_or_else(|_| ExtensionRpcResponse::err("timeout waiting for browser runtime"));
        let json = serde_json::to_string(&reply).unwrap_or_else(|_| r#"{"ok":false}"#.to_string());
        write_json_response(&mut stream, 200, &json);
        return;
    }

    write_json_response(&mut stream, 404, r#"{"ok":false,"error":"not found"}"#);
}

fn write_json_response(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\n\
        Content-Type: application/json; charset=utf-8\r\n\
        X-Content-Type-Options: nosniff\r\n\
        Access-Control-Allow-Origin: *\r\n\
        Access-Control-Allow-Private-Network: true\r\n\
        Content-Length: {}\r\n\
        Connection: close\r\n\r\n\
        {body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn extract_query_param(path_and_query: &str, key: &str) -> Option<String> {
    let (_, query) = path_and_query.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn send_raw_http(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn rpc_auth_and_roundtrip_work() {
        let bridge = ExtensionBridge::start(|req, tx| {
            let _ = tx.send(ExtensionRpcResponse::ok(json!({
                "echo": req.method,
                "ext": req.ext_key,
            })));
        })
        .unwrap();

        // Missing/wrong token is rejected
        let body = r#"{"ext_key":"demo","method":"tabs.query","args":[]}"#;
        let bad = send_raw_http(
            bridge.port,
            &format!(
                "POST /rpc HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Chromanion-Token: wrong\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            ),
        );
        assert!(bad.starts_with("HTTP/1.1 403"));

        // Valid token succeeds
        let ok = send_raw_http(
            bridge.port,
            &format!(
                "POST /rpc HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Chromanion-Token: {}\r\nContent-Length: {}\r\n\r\n{}",
                bridge.token,
                body.len(),
                body
            ),
        );
        assert!(ok.starts_with("HTTP/1.1 200"));
        assert!(ok.contains(r#""echo":"tabs.query""#));

        // OPTIONS preflight includes Private Network Access header
        let opts = send_raw_http(
            bridge.port,
            "OPTIONS /rpc HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(opts.starts_with("HTTP/1.1 204"));
        assert!(opts.contains("Access-Control-Allow-Private-Network: true"));
    }

    #[test]
    fn sse_targets_specific_extension() {
        let bridge = ExtensionBridge::start(|_, tx| {
            let _ = tx.send(ExtensionRpcResponse::ok(Value::Null));
        })
        .unwrap();

        let mut s_a = TcpStream::connect(("127.0.0.1", bridge.port)).unwrap();
        s_a.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        write!(
            s_a,
            "GET /events?token={}&ext=ext_a HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            bridge.token
        )
        .unwrap();

        let mut reader_a = BufReader::new(s_a);
        // Drain headers + ": connected"
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader_a.read_line(&mut line).unwrap();
            if n == 0 || line == ": connected\n" {
                break;
            }
        }
        line.clear();
        let _ = reader_a.read_line(&mut line); // trailing empty line

        // Targeted event for ext_b should NOT reach ext_a, followed by targeted event for ext_a
        bridge.broadcast_event("action.onClicked", json!({"n": 1}), Some("ext_b"));
        bridge.broadcast_event("action.onClicked", json!({"n": 2}), Some("ext_a"));

        line.clear();
        reader_a.read_line(&mut line).unwrap();
        assert!(line.contains(r#""n":2"#), "expected ext_a event, got: {line}");
    }
}
