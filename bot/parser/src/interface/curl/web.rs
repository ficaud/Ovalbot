//! Anonymous scanner GETs. No checkout cookies or user credentials.

use crate::controller::html_extract::{FetchHtml, Fetched};
use curl::easy::Easy;
use std::sync::Mutex;
use std::time::Duration;

/// Upper bound on decoded HTML, including compressed responses.
const MAX_HTML: usize = 16 * 1024 * 1024;

/// Rate-limit signal across the string-based FetchHtml boundary.
pub const RATE_LIMITED: &str = "HTTP 429";

/// One sequential scan loop can use different blocking threads over time.
/// Retain curl's connection, TLS session and DNS caches between those GETs.
pub struct WebClient {
    easy: Mutex<Easy>,
}

impl WebClient {
    /// Creates the client (direct connections only).
    #[must_use]
    pub fn new() -> Self {
        Self {
            easy: Mutex::new(Easy::new()),
        }
    }
}

impl Default for WebClient {
    /// Same as [`WebClient::new`] — a direct-connection GET client.
    fn default() -> Self {
        Self::new()
    }
}

impl FetchHtml for WebClient {
    /// Performs the GET and maps the error into the trait's string form.
    fn get_html(&self, url: &str) -> Result<String, String> {
        self.get_html_tracked(url).map(|page| page.body)
    }

    /// Performs the GET and returns the body **with the effective URL**, so the
    /// caller can detect the billetterie waiting-queue redirect.
    fn get_html_tracked(&self, url: &str) -> Result<Fetched, String> {
        let mut easy = self.easy.lock().map_err(|_| "scanner transport poisoned")?;
        fetch_html(&mut easy, url).map_err(|e| e.to_string())
    }
}

/// Fetches HTML content from the given URL over a direct connection.
///
/// # Arguments
/// * `easy` - The scanner's reusable curl handle
/// * `url` - The URL from which to fetch HTML content
/// # Returns
/// The effective URL after following redirects and the fetched HTML content,
/// or an error if the fetch operation fails
fn fetch_html(easy: &mut Easy, url: &str) -> Result<Fetched, Box<dyn std::error::Error>> {
    // Reset request options while keeping live connections and DNS/TLS caches.
    easy.reset();
    easy.url(url)?;
    easy.connect_timeout(Duration::from_secs(5))?;
    easy.timeout(Duration::from_secs(30))?;
    easy.follow_location(true)?;
    if curl::Version::get().feature_libz() {
        easy.accept_encoding("gzip")?;
    }
    let mut html = Vec::new();
    let mut oversized = false;
    let result = {
        let mut transfer = easy.transfer();
        transfer.write_function(|data| {
            if data.len() > MAX_HTML - html.len() {
                oversized = true;
                return Ok(0);
            }
            html.extend_from_slice(data);
            Ok(data.len())
        })?;
        transfer.perform()
    };
    if oversized {
        return Err("scanner HTML exceeds 16 MiB decoded".into());
    }
    result?;
    if easy.response_code()? == 429 {
        return Err(RATE_LIMITED.into());
    }
    let final_url = match easy.effective_url()? {
        Some(u) => u.to_owned(),
        None => url.to_owned(),
    };
    log::debug!(
        "scan GET: status={:?} new_connections={:?} total={:?} ttfb={:?} downloaded={:?} decoded={}",
        easy.response_code().ok(),
        easy.num_connects().ok(),
        easy.total_time().ok(),
        easy.starttransfer_time().ok(),
        easy.download_size().ok(),
        html.len()
    );
    Ok(Fetched {
        final_url,
        body: String::from_utf8(html)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn rate_limit_is_not_an_empty_listing() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let _ = socket.read(&mut [0; 4096]).unwrap();
            socket
                .write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
        });
        assert_eq!(WebClient::new().get_html(&url).unwrap_err(), RATE_LIMITED);
        server.join().unwrap();
    }

    #[test]
    fn reuses_socket_across_redirect_and_gzip_then_reconnects() {
        use flate2::{Compression, write::GzEncoder};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut conn = BufReader::new(stream);
            for path in ["/home", "/redirect", "/resale"] {
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert_ne!(conn.read_line(&mut headers).unwrap(), 0);
                }
                assert!(headers.starts_with(&format!("GET {path} ")));
                assert!(!headers.to_ascii_lowercase().contains("cookie:"));
                let stream = conn.get_mut();
                match path {
                    "/home" => write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nSet-Cookie: x=1\r\nContent-Length: 4\r\n\r\nhome"
                    )
                    .unwrap(),
                    "/redirect" => write!(
                        stream,
                        "HTTP/1.1 302 Found\r\nLocation: /resale\r\nContent-Length: 0\r\n\r\n"
                    )
                    .unwrap(),
                    _ => {
                        let mut body = "Siège 21".as_bytes().to_vec();
                        let mut encoding = "";
                        if curl::Version::get().feature_libz() {
                            assert!(
                                headers
                                    .to_ascii_lowercase()
                                    .contains("accept-encoding: gzip")
                            );
                            let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
                            gzip.write_all(&body).unwrap();
                            body = gzip.finish().unwrap();
                            encoding = "Content-Encoding: gzip\r\n";
                        }
                        write!(stream,"HTTP/1.1 200 OK\r\n{encoding}Content-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                        stream.write_all(&body).unwrap();
                    }
                }
            }
        });
        let client = WebClient::new();
        assert_eq!(client.get_html(&format!("{base}/home")).unwrap(), "home");
        let page = client
            .get_html_tracked(&format!("{base}/redirect"))
            .unwrap();
        assert_eq!(page.final_url, format!("{base}/resale"));
        assert_eq!(page.body, "Siège 21");
        server.join().unwrap();
        let url = serve("next", 2);
        for _ in 0..2 {
            assert_eq!(client.get_html(&url).unwrap(), "next");
        }
    }

    #[test]
    fn oversized_body_fails_without_poisoning_next_fetch() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/large", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                MAX_HTML + 1
            )
            .unwrap();
            stream.write_all(&vec![b'x'; MAX_HTML + 1]).unwrap();
        });
        let client = WebClient::new();
        assert!(client.get_html(&url).unwrap_err().contains("16 MiB"));
        server.join().unwrap();
        assert_eq!(
            client.get_html(&serve("recovered", 1)).unwrap(),
            "recovered"
        );
    }

    /// Binds a listener on an ephemeral port and serves a canned HTTP
    /// response for the first `responses` connections.
    fn serve(body: &'static str, responses: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        thread::spawn(move || {
            for stream in listener.incoming().take(responses) {
                let mut stream = stream.expect("accept");
                let mut buffer = [0u8; 4096];
                let _ = stream.read(&mut buffer);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        format!("http://{addr}/page")
    }

    #[test]
    fn get_html_returns_the_server_body() {
        let url = serve("<html>bonjour du mock</html>", 1);
        let client = WebClient::new();
        assert_eq!(
            client.get_html(&url).unwrap(),
            "<html>bonjour du mock</html>"
        );
    }

    // Without redirect, the tracked fetch reports the requested URL as final.
    #[test]
    fn get_html_tracked_reports_the_requested_url_without_redirect() {
        let url = serve("<html>page</html>", 1);
        let client = WebClient::new();
        let page = client.get_html_tracked(&url).unwrap();
        assert_eq!(page.final_url, url);
        assert_eq!(page.body, "<html>page</html>");
    }

    #[test]
    fn get_html_fails_when_the_connection_is_refused() {
        // Bind and drop to grab a port with nothing listening on it.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("local_addr").port();
        drop(listener);

        let client = WebClient::new();
        assert!(
            client
                .get_html(&format!("http://127.0.0.1:{port}/"))
                .is_err()
        );
    }
}
