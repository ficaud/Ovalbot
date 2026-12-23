//! Async scanner with a reusable, anonymous transport per scan loop.

use parser::core::club::Club;
use parser::core::encounter::Encounter;
use parser::core::seat::Seat;
use parser::interface::{ScanError, curl::web::WebClient, match_manager};
use std::sync::Arc;

/// One anonymous client per loop, independent of checkout sessions.
#[derive(Default)]
pub struct Scanner {
    client: Arc<WebClient>,
}

impl Scanner {
    /// Discover cards without blocking the async runtime.
    ///
    /// # Errors
    /// Propagates the queue, transport and blocking task errors.
    pub async fn discover(&self, club: Club) -> Result<Vec<Encounter>, ScanError> {
        let client = Arc::clone(&self.client);
        tokio::task::spawn_blocking(move || match_manager::get_matches(&club, client.as_ref()))
            .await
            .map_err(|_| ScanError::Fetch("discovery task panicked or was cancelled".to_string()))?
    }

    /// Fetch and parse a resale page with the same client as discovery.
    ///
    /// # Errors
    /// Propagates the queue, transport and blocking task errors.
    pub async fn fetch_seats(&self, encounter: Encounter) -> Result<Vec<Seat>, ScanError> {
        let client = Arc::clone(&self.client);
        tokio::task::spawn_blocking(move || {
            match_manager::get_seats_with(client.as_ref(), encounter)
        })
        .await
        .map_err(|_| ScanError::Fetch("seat fetch task panicked or was cancelled".to_string()))?
    }
}

/// Discovery pass of the ticketing website: fetch and parse the match list
/// (one encounter per card, resale link attached when open) — **no resale
/// page is fetched here**. The caller persists the discovered links so the
/// seat pages can be polled directly.
///
/// Work is done in a blocking task to avoid blocking the async runtime.
/// No dedup, no filter, no notification — the caller owns everything else.
///
/// # Arguments
/// * `club` - The club to scan (name + ticketing URL)
/// # Returns
/// All encounters found on the match list
/// # Errors
/// [`ScanError::WaitingQueue`] when the shop served its waiting-queue page,
/// [`ScanError::Fetch`] on any other fetch failure
pub async fn discover(club: Club) -> Result<Vec<Encounter>, ScanError> {
    Scanner::default().discover(club).await
}

/// Direct poll of one encounter's resale product page (a link discovered
/// earlier). Returns the seats currently on resale.
///
/// Work is done in a blocking task to avoid blocking the async runtime.
///
/// # Arguments
/// * `encounter` - The encounter to poll; its `resale_link` must be set
/// # Returns
/// The seats currently on the resale page (empty when none are left)
/// # Errors
/// [`ScanError::WaitingQueue`] when the shop served its waiting-queue page,
/// [`ScanError::Fetch`] on any other fetch failure
pub async fn fetch_seats(encounter: Encounter) -> Result<Vec<Seat>, ScanError> {
    Scanner::default().fetch_seats(encounter).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use parser::core::{club::ClubType, encounter::MatchNature};
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::Duration,
    };

    #[test]
    fn discovery_and_poll_share_one_socket_and_detect_the_queue() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut conn = BufReader::new(socket);
            for (path, body) in [
                ("/home", "<html></html>"),
                ("/sale", "Move to waiting queue"),
            ] {
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert_ne!(conn.read_line(&mut headers).unwrap(), 0);
                }
                assert!(headers.starts_with(&format!("GET {path} ")));
                write!(
                    conn.get_mut(),
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let scanner = Scanner::default();
            let club = Club::new(
                String::new(),
                ClubType::StadeRochelais,
                format!("{base}/home"),
            );
            assert!(scanner.discover(club).await.unwrap().is_empty());
            let event = Encounter::new(
                ClubType::StadeRochelais,
                String::new(),
                String::new(),
                MatchNature::Rugby,
                Some(format!("{base}/sale")),
            );
            assert!(matches!(
                scanner.fetch_seats(event).await,
                Err(ScanError::WaitingQueue)
            ));
        });
        server.join().unwrap();
    }
}
