//! Minimal HTTP/1.1 client for the paired PC on the local network. The server is expected to
//! answer with `Content-Length` or close the connection; no TLS is involved.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde_json::Value;

const MAX_RESPONSE: usize = 8 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const IO_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseUrl {
    /// Normalised URL without a trailing slash, for display and comparisons.
    pub text: String,
    pub host: String,
    pub port: u16,
    pub prefix: String,
}

/// Accepts `http://host:port`, `host:port`, and an optional path prefix. Adds `http://` when
/// the scheme is omitted.
pub fn parse_base_url(input: &str) -> Result<BaseUrl, String> {
    let raw = input.trim().trim_end_matches('/');
    if raw.is_empty() {
        return Err("Adresse du PC manquante".into());
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Err("HTTPS n’est pas pris en charge : utilisez http://".into());
    }
    let rest = if let Some(r) = raw.strip_prefix("http://") {
        r
    } else if lower.starts_with("http://") {
        &raw[7..]
    } else {
        raw
    };
    if rest.is_empty() {
        return Err("Adresse du PC invalide".into());
    }
    let (authority, prefix) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{}", p.trim_end_matches('/'))),
        None => (rest, String::new()),
    };
    if authority.is_empty() || authority.contains(char::is_whitespace) {
        return Err("Adresse du PC invalide".into());
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let Some((h, tail)) = stripped.split_once(']') else {
            return Err("Adresse IPv6 invalide".into());
        };
        let port = match tail {
            "" => 80,
            t if t.starts_with(':') => t[1..]
                .parse::<u16>()
                .map_err(|_| "Port invalide".to_string())?,
            _ => return Err("Adresse du PC invalide".into()),
        };
        (h.to_string(), port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        if h.is_empty() || p.is_empty() {
            return Err("Adresse du PC invalide".into());
        }
        let port = p.parse::<u16>().map_err(|_| "Port invalide".to_string())?;
        if port == 0 {
            return Err("Port invalide".into());
        }
        (h.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err("Adresse du PC invalide".into());
    }
    let shown_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let text = if port == 80 {
        format!("http://{shown_host}{prefix}")
    } else {
        format!("http://{shown_host}:{port}{prefix}")
    };
    Ok(BaseUrl {
        text,
        host,
        port,
        prefix: prefix.trim_end_matches('/').to_string(),
    })
}

pub fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Value,
}

impl HttpResponse {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status) && self.body.get("error").is_none()
    }
    pub fn error_code(&self) -> Option<String> {
        if let Some(e) = self.body.get("error").and_then(Value::as_str) {
            return Some(e.to_string());
        }
        if !(200..300).contains(&self.status) {
            return Some(format!("HTTP {}", self.status));
        }
        None
    }
    pub fn describe_error(&self) -> String {
        match self.error_code().as_deref() {
            Some("invalid_code") => "Code d’appairage incorrect".into(),
            Some("unauthorized") => "Jeton refusé : associez à nouveau ce téléphone".into(),
            Some("busy") => "Une tâche est déjà en cours sur le PC".into(),
            Some("no_model") => "Aucun modèle n’est sélectionné sur le PC".into(),
            Some("server_running") => "Le serveur API du PC occupe le modèle".into(),
            Some("invalid_prompt") => "Message vide ou trop long".into(),
            Some("not_found") => "Tâche introuvable".into(),
            Some("timeout") => "Le PC n’a pas répondu à temps".into(),
            Some(e) => e.to_string(),
            None => format!("Réponse inattendue du PC (HTTP {})", self.status),
        }
    }
}

fn dechunk(body: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let Some(pos) = rest.windows(2).position(|w| w == b"\r\n") else {
            return Err("Réponse chunked invalide".into());
        };
        let line = std::str::from_utf8(&rest[..pos]).map_err(|_| "Réponse invalide")?;
        let size = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "Taille de bloc invalide".to_string())?;
        rest = &rest[pos + 2..];
        if size == 0 {
            return Ok(out);
        }
        if rest.len() < size + 2 {
            return Err("Réponse tronquée".into());
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

pub fn request(
    base: &BaseUrl,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<HttpResponse, String> {
    let addr = format!("{}:{}", base.host, base.port)
        .to_socket_addrs()
        .map_err(|e| format!("Adresse du PC introuvable : {e}"))?
        .next()
        .ok_or_else(|| "Adresse du PC introuvable".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| format!("Connexion au PC impossible : {e}"))?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let payload = body
        .map(|b| serde_json::to_vec(b).unwrap_or_default())
        .unwrap_or_default();
    let full_path = format!("{}{}", base.prefix, path);
    let host_header = if base.port == 80 {
        base.host.clone()
    } else {
        format!("{}:{}", base.host, base.port)
    };
    let mut head = format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\nUser-Agent: Rune-Android/{}\r\n",
        env!("CARGO_PKG_VERSION")
    );
    if let Some(t) = token {
        head.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if body.is_some() {
        head.push_str("Content-Type: application/json\r\n");
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", payload.len()));
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(&payload))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Envoi au PC impossible : {e}"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len() + n > MAX_RESPONSE {
                    return Err("Réponse du PC trop volumineuse".into());
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Lecture de la réponse impossible : {e}")),
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Réponse HTTP incomplète".to_string())?;
    let header_text = String::from_utf8_lossy(&raw[..split]);
    let mut lines = header_text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| "Réponse HTTP vide".to_string())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| "Statut HTTP illisible".to_string())?;
    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim();
            if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            } else if k.eq_ignore_ascii_case("content-length") {
                content_length = v.parse::<usize>().ok();
            }
        }
    }
    let mut body_bytes = raw[split + 4..].to_vec();
    if chunked {
        body_bytes = dechunk(&body_bytes)?;
    } else if let Some(len) = content_length {
        if body_bytes.len() < len {
            return Err("Réponse HTTP tronquée".into());
        }
        body_bytes.truncate(len);
    }
    let body = if body_bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body_bytes).unwrap_or_else(|_| {
            Value::Object(
                [(
                    "raw".to_string(),
                    Value::String(String::from_utf8_lossy(&body_bytes).into_owned()),
                )]
                .into_iter()
                .collect(),
            )
        })
    };
    Ok(HttpResponse { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn serve_once(
        response: &'static str,
        expected: &'static str,
        captured: std::sync::mpsc::Sender<String>,
    ) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let need = loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break raw.len();
                }
                raw.extend_from_slice(&buf[..n]);
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..pos]).to_ascii_lowercase();
                    let len = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if raw.len() >= pos + 4 + len {
                        break pos + 4 + len;
                    }
                }
            };
            let req = String::from_utf8_lossy(&raw[..need.min(raw.len())]).to_string();
            assert!(req.starts_with(expected), "unexpected request: {req}");
            stream.write_all(response.as_bytes()).unwrap();
            let _ = stream.flush();
            captured.send(req).unwrap();
            let _ = stream.shutdown(std::net::Shutdown::Write);
        });
        (port, handle)
    }

    #[test]
    fn parses_urls_and_rejects_bad_ones() {
        let u = parse_base_url("192.168.1.20:47831/").unwrap();
        assert_eq!(u.text, "http://192.168.1.20:47831");
        assert_eq!(
            (u.host.as_str(), u.port, u.prefix.as_str()),
            ("192.168.1.20", 47831, "")
        );
        let u = parse_base_url("http://mac.local:47831/base/").unwrap();
        assert_eq!(u.prefix, "/base");
        assert_eq!(u.text, "http://mac.local:47831/base");
        assert_eq!(parse_base_url("host").unwrap().port, 80);
        for bad in ["", "https://x:1", "host:notaport", "host:0", ":", "a b:3"] {
            assert!(parse_base_url(bad).is_err(), "{bad}");
        }
        assert_eq!(encode_segment("a b/c"), "a%20b%2Fc");
    }

    #[test]
    fn posts_json_and_reads_response() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (port, handle) = serve_once(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"ok\":true}",
            "POST /api/sessions HTTP/1.1",
            tx,
        );
        let base = parse_base_url(&format!("127.0.0.1:{port}")).unwrap();
        let res = request(
            &base,
            "POST",
            "/api/sessions",
            Some("tok"),
            Some(&serde_json::json!({"prompt":"Salut"})),
        )
        .unwrap();
        assert_eq!(res.status, 200);
        assert!(res.ok());
        assert_eq!(res.body["ok"], true);
        let req = rx.recv().unwrap();
        assert!(req.contains("Authorization: Bearer tok\r\n"));
        assert!(req.contains("Content-Length: 18\r\n"));
        assert!(req.ends_with("{\"prompt\":\"Salut\"}"));
        handle.join().unwrap();
    }

    #[test]
    fn reports_errors_and_chunked_bodies() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let (port, handle) = serve_once(
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 24\r\n\r\n{\"error\":\"invalid_code\"}",
            "GET /api/ping HTTP/1.1",
            tx,
        );
        let base = parse_base_url(&format!("127.0.0.1:{port}")).unwrap();
        let res = request(&base, "GET", "/api/ping", None, None).unwrap();
        assert_eq!(res.status, 403);
        assert!(!res.ok());
        assert_eq!(res.describe_error(), "Code d’appairage incorrect");
        handle.join().unwrap();

        let (tx, _rx) = std::sync::mpsc::channel();
        let (port, handle) = serve_once(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"ok\"\r\n3\r\n:1}\r\n0\r\n\r\n",
            "GET /api/ping HTTP/1.1",
            tx,
        );
        let base = parse_base_url(&format!("127.0.0.1:{port}")).unwrap();
        let res = request(&base, "GET", "/api/ping", None, None).unwrap();
        assert_eq!(res.body["ok"], 1);
        handle.join().unwrap();
    }
}
