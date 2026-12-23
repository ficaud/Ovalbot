//! Compare production parsing and allocation with the frozen Git baseline.
use parser::app::clubs::parsers::ParseSeat;
use parser::core::{
    club::ClubType,
    encounter::{Encounter, MatchNature},
    seat::{Seat, SeatComposition, SeatId, SeatInfo},
};
use std::{
    collections::{HashMap, HashSet},
    hint::black_box,
    time::Instant,
};

/// The three request kinds returned by the purchasing query.
#[derive(Clone, Copy, Debug)]
pub enum TicketKind {
    Single = 1,
    Duo = 2,
    Group = 3,
}

include!("candidate.rs");
type Decisions = Vec<(Option<Vec<Seat>>, String)>;

mod baseline {
    use super::*;
    include!("baseline.rs");
    pub mod html {
        include!("baseline_page.rs");
    }

    /// Original parser with a neutral encounter.
    pub fn page(input: &str) -> Vec<Seat> {
        html::LarochellSeatParser.parse_seat(input, encounter())
    }

    /// Preserve diagnostic construction even when no seats are assigned.
    pub fn plan(w: &Wave) -> Decisions {
        let mut seats: Vec<_> = w.seats.iter().collect();
        let fresh = w.fresh.iter().cloned().collect();
        sort_available(&mut seats, &fresh);
        w.users
            .iter()
            .map(|c| match c.kind {
                TicketKind::Single => plan_single(1, c, &mut seats),
                TicketKind::Duo => plan_duo(1, c, &mut seats, &fresh),
                TicketKind::Group => plan_group(1, c, &mut seats),
            })
            .collect()
    }
}

mod optimized {
    use super::*;
    include!("optimized.rs");
    pub mod html {
        include!("optimized_page.rs");
    }

    /// Current parser with the same neutral encounter.
    pub fn page(input: &str) -> Vec<Seat> {
        html::LarochellSeatParser.parse_seat(input, encounter())
    }

    /// Include all wave preparation and diagnostics in the optimized measurement.
    pub fn plan(w: &Wave) -> Decisions {
        let fresh = w
            .fresh
            .iter()
            .map(|(id, ticket)| (*id, ticket.as_str()))
            .collect();
        let mut pool = Pool::new(&w.seats, &fresh);
        w.users
            .iter()
            .map(|c| match c.kind {
                TicketKind::Single => plan_single(1, c, &mut pool),
                TicketKind::Duo => plan_duo(1, c, &mut pool),
                TicketKind::Group => plan_group(1, c, &mut pool),
            })
            .collect()
    }
}

/// Empty metadata: both parsers ignore this parameter.
fn encounter() -> Encounter {
    Encounter::new(
        ClubType::StadeRochelais,
        String::new(),
        String::new(),
        MatchNature::Other,
        None,
    )
}

/// Generate packs with real HTML fragments and unique ticket identifiers.
fn synthetic(count: usize, fragment: &str) -> String {
    let mut html = String::new();
    for id in 0..count {
        let pack = serde_json::json!({"pack_id":id,"amount_by_ticket":"49.00",
            "tickets":{(id.to_string()):{"seat_info":fragment}}});
        let escaped = pack
            .to_string()
            .replace('&', "&amp;")
            .replace('\'', "&#39;");
        html.push_str(&format!(
            "<div class=\"js-listing-plain\" data-json='{escaped}'></div>"
        ));
    }
    html
}

/// A wave after removing previously claimed packs, in request priority order.
struct Wave {
    seats: Vec<Seat>,
    fresh: HashSet<(u64, String)>,
    users: Vec<PurchaseCandidate>,
}

/// Create a contested pool including stale, invalid and unaffordable packs.
fn wave(count: usize, seed: usize) -> Wave {
    let mut seats = Vec::new();
    let mut fresh = HashSet::new();
    for p in 0..48 {
        let k = p + seed;
        for j in 0..[1, 2, 2, 3, 1, 2][k % 6] {
            let id = SeatId {
                pack_id: p as u64,
                ticket_id: format!("{p}-{j}"),
            };
            if (k + j) % 7 != 0 {
                fresh.insert((id.pack_id, id.ticket_id.clone()));
            }
            let mut seat = Seat {
                id,
                price: ["15", "44.00", "59", "15", "bad", "33,50", "99", "15", "49"]
                    [(k + seed) % 9]
                    .into(),
                seat_info: SeatInfo {
                    full_name: String::new(),
                    composition: SeatComposition {
                        category: String::new(),
                        bloc: "NORD".into(),
                        row: "I".into(),
                        seat_number: 19 + 2 * j as u64,
                    },
                },
            };
            if j == 1 {
                match k % 13 {
                    0 => seat.seat_info.composition.row.clear(),
                    1 => seat.seat_info.composition.seat_number = 25,
                    2 => seat.price = "15".into(),
                    3 => seat.price = "bad".into(),
                    4 => seat.seat_info.composition.bloc = "SUD".into(),
                    _ => {}
                }
            }
            seats.push(seat);
        }
    }
    let users = (0..count)
        .map(|i| {
            let k = i + seed;
            PurchaseCandidate {
                request_id: i.to_string(),
                user_id: i as i64,
                shop_email: (k % 17 != 0).then(String::new),
                kind: [TicketKind::Duo, TicketKind::Group, TicketKind::Single][k % 3],
                quantity: Some(1 + (k % 4) as u8),
                places: Some(2 + (k % 5) as u8),
                max_price_cents: Some([1499, 1500, 4400, 5900, 3300][k % 5]),
                created_at: String::new(),
                claimed: (k % 7 == 0) as i64,
            }
        })
        .collect();
    Wave {
        seats,
        fresh,
        users,
    }
}

/// Replay a real listing with competing buyers and exact per-seat budgets.
fn rugby_wave() -> Wave {
    let mut w = wave(3, 1);
    w.seats = baseline::page(include_str!("seat_page_resale_open"));
    w.fresh = w
        .seats
        .iter()
        .map(|s| (s.id.pack_id, s.id.ticket_id.clone()))
        .collect();
    for (c, kind) in
        w.users
            .iter_mut()
            .zip([TicketKind::Duo, TicketKind::Single, TicketKind::Group])
    {
        c.kind = kind;
        c.max_price_cents = Some(5900);
        c.quantity = Some(1);
        c.places = Some(2);
    }
    w
}

/// Compare every field and diagnostic for each user, including ticket order.
fn verify_wave(w: &Wave) {
    for (old, new) in baseline::plan(w).iter().zip(optimized::plan(w)) {
        assert_eq!(old.1, new.1);
        assert_eq!(format!("{:?}", old.0), format!("{:?}", new.0));
    }
}

/// Alternate the first run and report percentiles of microseconds per input.
fn measure<T>(name: &str, repeats: usize, old: impl Fn() -> T, new: impl Fn() -> T) {
    let runs: [&dyn Fn() -> T; 2] = [&old, &new];
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..110 {
        for i in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            for _ in 0..repeats {
                drop(black_box(runs[i]()));
            }
            let elapsed = start.elapsed().as_secs_f64() * 1e6 / repeats as f64;
            if round >= 10 {
                samples[i].push(elapsed);
            }
        }
    }
    for (label, mut s) in ["baseline", "optimized"].into_iter().zip(samples) {
        s.sort_by(f64::total_cmp);
        println!(
            "{name} {label} us p50={:.3} p95={:.3} p99={:.3}",
            s[49], s[94], s[98]
        );
    }
}

/// Compare full pages independently of randomized ticket map order.
fn check_page(html: &str, expected: usize) {
    let snapshot = |mut seats: Vec<Seat>| {
        assert_eq!(seats.len(), expected);
        seats.sort_by(|a, b| a.id.ticket_id.cmp(&b.id.ticket_id));
        format!("{seats:?}")
    };
    assert_eq!(
        snapshot(baseline::page(html)),
        snapshot(optimized::page(html))
    );
    let sorted = |mut packs: Vec<(u64, Vec<String>)>| {
        for (_, ids) in &mut packs {
            ids.sort();
        }
        packs
    };
    assert_eq!(
        sorted(baseline::html::parse_pack_ticket_ids(html)),
        sorted(optimized::html::parse_pack_ticket_ids(html))
    );
}

/// Replay fixtures and scale the number of competing users with fixed supply.
fn main() {
    let large = synthetic(
        1000,
        "<div class=\"seat\"><span>Bloc SUD &bull; Rang I &bull; Siège 21</span></div>",
    );
    for (name, html, n) in [
        ("basket", include_str!("seat_page"), 3),
        ("rugby", include_str!("seat_page_resale_open"), 3),
        ("empty", include_str!("page_out_of_stock"), 0),
        ("synthetic", large.as_str(), 1000),
    ] {
        check_page(html, n);
        measure(name, 1, || baseline::page(html), || optimized::page(html));
    }
    for seed in 0..100 {
        verify_wave(&wave(seed + 1, seed));
    }
    for n in [3, 100, 1000, 10000] {
        let w = if n == 3 { rugby_wave() } else { wave(n, 0) };
        verify_wave(&w);
        measure(
            &format!("requests={n}"),
            if n == 3 { 1000 } else { 1 },
            || baseline::plan(&w),
            || optimized::plan(&w),
        );
    }
}
