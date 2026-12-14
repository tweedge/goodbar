//! A small HTTP client for the GitHub API: GET, JSON, bearer token, timeout.
//!
//! TLS is rustls with the `ring` crypto provider and Mozilla's roots compiled
//! in, so the binary needs no system TLS library and no certificate store: the
//! scratch container image can make requests as it is. Proxies are read from
//! the usual environment variables.

use serde_json::Value;
use std::sync::Once;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(25);

/// What an API call came back with. A call that failed is not the same as a
/// resource that does not exist, so the caller records it as unreadable.
pub enum Api {
    Value(Value),
    NotFound,
    Failed,
}

/// ureq is built without a crypto provider; `ring` becomes the process-wide
/// default. Installing twice is not an error.
///
/// ring has no post-quantum key exchange. This client sends a short-lived
/// token and reads repository metadata, and ring builds without cmake or a
/// system TLS library, which keeps the musl and scratch builds simple.
#[allow(deprecated)]
fn install_crypto_provider() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// GET `url` and parse the body as JSON.
pub fn get(url: &str, token: Option<&str>) -> Api {
    install_crypto_provider();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(format!("goodbar/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut request = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Api::NotFound,
        Err(_) => return Api::Failed,
    };
    match response.body_mut().read_to_string() {
        Ok(body) => serde_json::from_str(&body).map_or(Api::Failed, Api::Value),
        Err(_) => Api::Failed,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{get, Api};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// A single-threaded HTTP server on 127.0.0.1 that answers `routes`
    /// (path, status, body; a path ending in `*` matches by prefix) and
    /// records every request it receives. Returns (base URL, requests seen).
    pub(crate) fn serve(routes: Vec<(String, u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("address").port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Ok(cloned) = stream.try_clone() else {
                    continue;
                };
                let mut reader = BufReader::new(cloned);
                let mut request = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    request.push_str(&line);
                }
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                log.lock().expect("log").push(request);
                let (status, body) = routes
                    .iter()
                    .find(|(route, _, _)| match route.strip_suffix('*') {
                        Some(prefix) => path.starts_with(prefix),
                        None => *route == path,
                    })
                    .map(|(_, status, body)| (*status, body.clone()))
                    .unwrap_or((404, "{\"message\":\"Not Found\"}".to_string()));
                let head = format!(
                    "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        (format!("http://127.0.0.1:{port}"), seen)
    }

    #[test]
    fn parses_json_and_sends_the_expected_headers() {
        let (base, seen) = serve(vec![("/ok".to_string(), 200, "{\"a\":1}".to_string())]);
        match get(&format!("{base}/ok"), Some("t0ken")) {
            Api::Value(value) => assert_eq!(value["a"], 1),
            _ => panic!("expected a value"),
        }
        let request = seen.lock().expect("log").join("").to_lowercase();
        assert!(request.starts_with("get /ok http/1.1"), "{request}");
        assert!(request.contains("authorization: bearer t0ken"), "{request}");
        assert!(
            request.contains("accept: application/vnd.github+json"),
            "{request}"
        );
        assert!(
            request.contains("x-github-api-version: 2022-11-28"),
            "{request}"
        );
        assert!(request.contains("user-agent: goodbar/"), "{request}");
    }

    #[test]
    fn tells_a_missing_resource_from_a_failed_call() {
        let (base, _) = serve(vec![("/boom".to_string(), 500, "{}".to_string())]);
        assert!(matches!(
            get(&format!("{base}/missing"), None),
            Api::NotFound
        ));
        assert!(matches!(get(&format!("{base}/boom"), None), Api::Failed));
        // Nothing listens on port 1.
        assert!(matches!(
            get("http://127.0.0.1:1/nothing", None),
            Api::Failed
        ));
    }
}
