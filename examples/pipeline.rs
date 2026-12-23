//! Loopback replay of six anonymous reads, SQLite planning and a mock checkout.
use axum::{
    http::{Method, Uri},
    Router,
};
use ovalbot::{
    common::db,
    services::{bot::purchases::plan_checkouts_with_fresh, tickets::record_offers},
};
use parser::{
    core::{
        club::{Club, ClubType},
        encounter::{Encounter, MatchNature},
    },
    interface::curl::checkout::{extract_action_context, ShopSession},
};
use scanner::app::scan::Scanner;
use std::{
    process::Command,
    time::{Duration, Instant},
};

/// Read the same captures in either worktree.
fn fixture(name: &str) -> String {
    let out = Command::new("gzip")
        .args([
            "-dc",
            &format!("bot/parser/src/app/clubs/larochelle/fixtures/{name}.html.gz"),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// Nearest-rank percentiles in milliseconds.
fn report(label: &str, mut values: Vec<Duration>) {
    values.sort_unstable();
    print!("{label}");
    for p in [50, 95, 99] {
        print!(
            " {:.3}",
            values[(values.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.
        );
    }
    println!();
}

/// Run from the repository root with `serial` (V1) or `pairs` (V2).
#[tokio::main(worker_threads = 2)]
async fn main() {
    let mode = std::env::args().nth(1).unwrap();
    assert!(matches!(mode.as_str(), "serial" | "pairs"));
    let delay: u64 = std::env::args().nth(2).unwrap().parse().unwrap();
    let rounds: usize = std::env::args().nth(3).unwrap().parse().unwrap();
    let sale = fixture("seat_page_resale_open");
    let home = fixture("match_list");
    let path = extract_action_context(&sale, None).unwrap().ajax_url;
    assert!(path.starts_with("/fr/product/"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = format!("{base}{}", path.split('?').next().unwrap());
    let app=Router::new().fallback(move |method:Method,uri:Uri| {
        let body=match uri.path(){
            "/" => home.clone(),
            "/fr/user/login" => r#"<input name="form_build_id" value="form-test">"#.into(),
            "/fr/basket" => "<body class=\"user-logged-in\">Se déconnecter</body>".into(),
            _ if method==Method::POST => r#"[{"command":"invoke","method":"addClass","selector":"tr[data-resale-pack=\"33850\"]","args":["added-to-cart"]}]"#.into(),
            _ => sale.clone()
        };
        async move {
            if delay>0 { tokio::time::sleep(Duration::from_millis(delay)).await; }
            body
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    db::migrate(&pool).await.unwrap();
    sqlx::raw_sql("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<200)
        INSERT INTO users(email,password_hash,status,role,created_at,shop_email)
        SELECT i||'@example.org','x','active','user','0',i||'@example.org' FROM n;
        INSERT INTO ticket_requests(user_id,match_id,kind,quantity,max_price_cents,created_at,updated_at)
        SELECT id,1,'single',1,5000,'0','0' FROM users;").execute(&pool).await.unwrap();
    let a = Scanner::default();
    let b = Scanner::default();
    let club = Club::new("SR".into(), ClubType::StadeRochelais, base.clone());
    let event = || {
        Encounter::new(
            ClubType::StadeRochelais,
            String::new(),
            String::new(),
            MatchNature::Rugby,
            Some(url.clone()),
        )
    };
    let seed = a.fetch_seats(event()).await.unwrap();
    let bulk: Vec<_> = (0..1000)
        .map(|id| {
            let mut seat = seed[0].clone();
            seat.id.pack_id = id;
            seat
        })
        .collect();
    let mut inserts = Vec::new();
    for id in 1..=30 {
        let start = Instant::now();
        let fresh = record_offers(&pool, id, "SR", "date", &bulk).await.unwrap();
        inserts.push(start.elapsed());
        assert_eq!(fresh.len(), 1000);
    }
    report("insert1000", inserts);
    let mut samples: [Vec<Duration>; 6] = Default::default();
    for _ in 0..rounds {
        sqlx::query("DELETE FROM ticket_offers WHERE match_id=1 AND pack_id>999")
            .execute(&pool)
            .await
            .unwrap();
        let start = Instant::now();
        // Replay a stable registry; the last of five listings is actionable.
        let mut seats;
        if mode == "pairs" {
            let (cards, first) = tokio::join!(a.discover(club.clone()), b.fetch_seats(event()));
            assert_eq!(cards.unwrap().len(), 31);
            seats = first.unwrap();
            for _ in 0..2 {
                assert_eq!(seats.len(), 3);
                let (left, right) = tokio::join!(a.fetch_seats(event()), b.fetch_seats(event()));
                assert_eq!(left.unwrap().len(), 3);
                seats = right.unwrap();
            }
        } else {
            assert_eq!(a.discover(club.clone()).await.unwrap().len(), 31);
            seats = a.fetch_seats(event()).await.unwrap();
            for _ in 0..4 {
                assert_eq!(seats.len(), 3);
                seats = a.fetch_seats(event()).await.unwrap();
            }
        }
        let detected = Instant::now();
        let fresh = record_offers(&pool, 1, "SR", "date", &seats).await.unwrap();
        assert_eq!(fresh.len(), 3);
        let plans = plan_checkouts_with_fresh(&pool, 1, &seats, &fresh)
            .await
            .unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].seats[0].id.pack_id, 33850);
        let planned = Instant::now();
        let session = ShopSession::login(&base, "local@example.org", "dummy").unwrap();
        let logged = Instant::now();
        session
            .add_pack(
                &url,
                33850,
                &["49432".into()],
                ("44.00".into(), "59".into()),
            )
            .unwrap();
        let end = Instant::now();
        for (series, time) in samples.iter_mut().zip([
            detected - start,
            planned - detected,
            logged - planned,
            end - logged,
            end - detected,
            end - start,
        ]) {
            series.push(time);
        }
    }
    for (label, times) in ["scan", "db+plan", "login", "add", "detected-cart", "total"]
        .into_iter()
        .zip(samples)
    {
        report(label, times);
    }
}
