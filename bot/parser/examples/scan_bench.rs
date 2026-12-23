//! Offline HTTP/1.1 replay of discovery plus two resale GETs.

use curl::easy::Easy;
use flate2::read::GzDecoder;
use parser::app::clubs::larochelle::{parse_match::parse_match, parse_seat::parse_seat};
use parser::controller::html_extract::FetchHtml;
use parser::core::{
    club::ClubType,
    encounter::{Encounter, MatchNature},
};
use parser::interface::curl::web::WebClient;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

const PAGES: [&[u8]; 3] = [
    include_bytes!("../src/app/clubs/larochelle/fixtures/match_list.html.gz"),
    include_bytes!("../src/app/clubs/larochelle/fixtures/seat_page_resale_open.html.gz"),
    include_bytes!("../src/app/clubs/larochelle/fixtures/seat_page.html.gz"),
];

/// Model how long the server lets one connection stay open.
#[derive(Clone, Copy, Debug)]
enum Lifetime {
    Page,
    Cycle,
    Persistent,
}

/// Server behavior held constant between the fresh and reusable client.
#[derive(Clone, Copy, Debug)]
struct Scenario {
    gzip: bool,
    lifetime: Lifetime,
    setup_ms: u64,
}

impl Scenario {
    /// Decide whether the response should close the current connection.
    fn close_after(self, page: usize) -> bool {
        match self.lifetime {
            Lifetime::Page => true,
            Lifetime::Cycle => page == 2,
            Lifetime::Persistent => false,
        }
    }
}

/// Reproduce the pre-optimization anonymous GET (b270696).
fn original(url: &str) -> String {
    let mut easy = Easy::new();
    easy.url(url).unwrap();
    easy.connect_timeout(Duration::from_secs(5)).unwrap();
    easy.timeout(Duration::from_secs(30)).unwrap();
    easy.follow_location(true).unwrap();
    let mut html = Vec::new();
    {
        let mut transfer = easy.transfer();
        transfer
            .write_function(|data| {
                html.extend_from_slice(data);
                Ok(data.len())
            })
            .unwrap();
        transfer.perform().unwrap();
    }
    assert_eq!(easy.effective_url().unwrap(), Some(url));
    String::from_utf8(html).unwrap()
}

/// Prebuild response bytes outside the timed section.
fn response(source: &[u8], gzip: bool, close: bool) -> Vec<u8> {
    let mut body = Vec::new();
    if gzip {
        body.extend_from_slice(source);
    } else {
        GzDecoder::new(source).read_to_end(&mut body).unwrap();
    }
    let encoding = if gzip {
        "Content-Encoding: gzip\r\n"
    } else {
        ""
    };
    let connection = if close { "close" } else { "keep-alive" };
    let mut bytes = format!(
        "HTTP/1.1 200 OK\r\n{encoding}Connection: {connection}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend(body);
    bytes
}

/// Serve all requests on one worker, counting actual connections and HTTP bytes.
fn serve(
    listener: TcpListener,
    scenario: Scenario,
    total: usize,
    responses: [[Vec<u8>; 2]; 3],
) -> (usize, usize) {
    let (mut requests, mut connections, mut bytes) = (0, 0, 0);
    while requests < total {
        let (stream, _) = listener.accept().unwrap();
        stream.set_nodelay(true).unwrap();
        let mut conn = BufReader::new(stream);
        connections += 1;
        if scenario.setup_ms > 0 {
            thread::sleep(Duration::from_millis(scenario.setup_ms));
        }
        while requests < total {
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                if conn.read_line(&mut headers).unwrap() == 0 {
                    break;
                }
            }
            if headers.is_empty() {
                break;
            }
            let page = requests % 3;
            assert!(headers.starts_with(&format!("GET /{page} ")));
            let gzip = scenario.gzip
                && headers
                    .to_ascii_lowercase()
                    .contains("accept-encoding: gzip");
            let payload = &responses[page][usize::from(gzip)];
            conn.get_mut().write_all(payload).unwrap();
            bytes += payload.len();
            requests += 1;
            if scenario.close_after(page) {
                break;
            }
        }
    }
    (connections, bytes)
}

/// Use the same parser for both clients. Time one home and two resale pages.
fn run(scenario: Scenario, reuse: bool) {
    const ROUNDS: usize = 100;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let responses = std::array::from_fn(|i| {
        [false, true].map(|gzip| response(PAGES[i], gzip, scenario.close_after(i)))
    });
    let worker = thread::spawn(move || serve(listener, scenario, ROUNDS * 3, responses));
    let client = WebClient::new();
    let mut times = Vec::new();
    for _ in 0..ROUNDS {
        let start = Instant::now();
        for page in 0..3 {
            let url = format!("{base}/{page}");
            let html = if reuse {
                client.get_html(&url).unwrap()
            } else {
                original(&url)
            };
            if page == 0 {
                assert_eq!(parse_match(&html).len(), 31);
            } else {
                let encounter = Encounter::new(
                    ClubType::StadeRochelais,
                    String::new(),
                    String::new(),
                    MatchNature::Other,
                    None,
                );
                assert_eq!(parse_seat(&html, encounter).len(), 3);
            }
        }
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let (connections, bytes) = worker.join().unwrap();
    let expected = match (reuse, scenario.lifetime) {
        (false, _) | (true, Lifetime::Page) => ROUNDS * 3,
        (true, Lifetime::Cycle) => ROUNDS,
        (true, Lifetime::Persistent) => 1,
    };
    assert_eq!(connections, expected);
    let cold = times[0];
    times.sort_by(f64::total_cmp);
    println!(
        "{scenario:?} reuse={reuse} sockets={connections} bytes/cycle={} first={cold:.3}ms p50={:.3}ms p95={:.3}ms p99={:.3}ms",
        bytes / ROUNDS,
        times[49],
        times[94],
        times[98]
    );
}

/// Separate transfer size, connection reuse and simulated setup cost.
fn main() {
    for (gzip, lifetime, setup_ms) in [
        (false, Lifetime::Persistent, 0),
        (true, Lifetime::Persistent, 0),
        (true, Lifetime::Page, 0),
        (true, Lifetime::Cycle, 10),
        (true, Lifetime::Persistent, 10),
    ] {
        for reuse in [false, true] {
            run(
                Scenario {
                    gzip,
                    lifetime,
                    setup_ms,
                },
                reuse,
            );
        }
    }
}
