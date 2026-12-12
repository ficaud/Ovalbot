use crate::core::club::ClubType;
/// This module defines the Encounter struct, which represents a sports match or event,
/// including its title, date, nature, and associated seats.
/// It also includes the MatchNature enum to categorize the type of match (e.g., rugby, basketball).
use crate::core::seat::Seat;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Europe::Paris;
use std::sync::atomic::{AtomicU64, Ordering};
/// MatchNature is an enumeration that categorizes the type of match or event, such as rugby, basketball, or other.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum MatchNature {
    Rugby,
    Basketball,
    Other,
}

/// Implementation of the MatchNature enum, including a method to determine the match nature from a title string.
impl MatchNature {
    /// Determines the MatchNature based on the content of the title string.
    ///
    /// # Arguments
    /// * `title` - The title of the match or event as a string
    /// # Returns
    /// The corresponding MatchNature enum variant based on the title content
    pub fn from_title(title: &str) -> Self {
        let lower = title.to_lowercase();
        if lower.contains("basket") {
            MatchNature::Basketball
        } else if lower.starts_with("stade rochelais") {
            MatchNature::Rugby
        } else {
            MatchNature::Other
        }
    }

    /// Determines the MatchNature from a badge, when the badge names a sport.
    ///
    /// The ticketing site shows the sport as a badge (e.g. "RUGBY", "BASKET"),
    /// but promotional badges also exist ("DERNIÈRE MISE EN VENTE À 18H00",
    /// "REPAS", "INSIDE XPERIENCE"…). Those must not classify a card: the
    /// caller falls back on the title so that, say, a rugby card flagged with
    /// the resale deadline still reaches the seat pages.
    ///
    /// # Arguments
    /// * `badge` - The badge text of the match card
    /// # Returns
    /// `Some` with the detected nature for sport-naming badges, `None` for
    /// unknown (promotional) badges
    pub fn from_badge(badge: &str) -> Option<MatchNature> {
        let upper = badge.to_uppercase();
        if upper.contains("RUGBY") {
            Some(MatchNature::Rugby)
        } else if upper.contains("BASKET") {
            Some(MatchNature::Basketball)
        } else {
            None
        }
    }
}

/// Encounter represents a sports match or event, including its title, date, nature, and associated seats.
///
/// It includes an ID for database storage, the club type, and an optional resale link for tickets.
///
/// The seats field is optional and can be set after the encounter is created,
/// allowing for a two-step parsing process where encounters are first identified and then detailed seat
/// information is added later.
///
#[derive(Debug, Clone)]
pub struct Encounter {
    pub id: u64,
    pub club_type: ClubType,
    pub title: String,
    pub date: String,
    pub nature: MatchNature,
    pub resale_link: Option<String>,
    pub seats: Option<Vec<Seat>>,
}

/// A static atomic counter to generate unique IDs for encounters when they are created.
static ENCOUNTER_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Implementation of the Encounter struct, including a constructor and a method to set the seats information.
impl Encounter {
    /// Creates a new Encounter instance with the given club type, title, date, nature, and optional resale link.
    ///
    /// # Arguments
    /// * `club_type` - The type of the club associated with the encounter (from the ClubType enum)
    /// * `title` - The title of the encounter as a string
    /// * `date` - The date of the encounter as a string in natural language format (e.g., "Samedi 16 septembre 2023 à 14:00")
    /// * `nature` - The nature of the encounter (from the MatchNature enum)
    /// * `resale_link` - An optional resale link for the encounter's tickets
    /// # Returns
    /// A new instance of the Encounter struct with the provided information and a unique ID
    pub fn new(
        club_type: ClubType,
        title: String,
        date: String,
        nature: MatchNature,
        resale_link: Option<String>,
    ) -> Self {
        Self {
            id: ENCOUNTER_COUNTER.fetch_add(1, Ordering::Relaxed),
            club_type,
            title,
            date,
            nature,
            resale_link,
            seats: None,
        }
    }

    /// Sets the seats information for the encounter.
    ///
    /// # Arguments
    /// * `seats` - A vector of Seat instances representing the seats available for the encounter
    /// # Returns
    /// This method does not return a value, but it updates the seats field of the Encounter instance with the provided seats information
    pub fn set_seats(&mut self, seats: Vec<Seat>) {
        self.seats = Some(seats);
    }

    /// Resolve a standalone card within the current July–June season in Paris.
    fn try_parse_date(&self) -> Option<NaiveDateTime> {
        let today = Utc::now().with_timezone(&Paris);
        parse_french_date(&self.date, today.year() - i32::from(today.month() <= 6))
    }

    /// Whether a standalone card in the current season has passed.
    pub fn date_passed(&self) -> bool {
        let now = Utc::now().with_timezone(&Paris).naive_local();
        self.date_passed_at(now.year() - i32::from(now.month() <= 6), now)
    }

    /// Check a persisted card against the configured season, even after it ends.
    pub fn date_passed_in_season(&self, season_start: i32) -> bool {
        self.date_passed_at(season_start, Utc::now().with_timezone(&Paris).naive_local())
    }

    /// Compare Paris wall times; keep links whose dates cannot be resolved.
    pub fn date_passed_at(&self, season_start: i32, now: NaiveDateTime) -> bool {
        parse_french_date(&self.date, season_start).is_some_and(|end| end < now)
    }

    /// Returns the date as a formatted string suitable for sorting: `"2025-06-15 21:05"`.
    /// Falls back to the original raw string if parsing fails.
    pub fn formatted_date(&self) -> String {
        self.try_parse_date()
            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| self.date.clone())
    }
}

/// Parse a French natural-language date string into a `NaiveDateTime`.
///
/// Supported input examples:
/// - `"samedi 6 juin à 21h05"`
/// - `"samedi 6 juin 2025 à 21h05"`
/// - `"week-end du 06/07 mai"`
/// - `"week-end du 06/07 mai 2025"`
///
/// Yearless dates use the July–June season. Without a kickoff time the
/// listing remains valid through the last advertised day.
///
/// # Arguments
/// * `s` - A string slice containing the French date string to be parsed
/// * `season_start` - Calendar year containing the first July of the season
///
/// # Returns
/// An `Option<NaiveDateTime>` containing the parsed date and time, or `None` if the string cannot be parsed
fn parse_french_date(s: &str, season_start: i32) -> Option<NaiveDateTime> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }

    // Map French month names to numbers (1-based)
    let months: &[(&str, u32)] = &[
        ("janvier", 1),
        ("février", 2),
        ("mars", 3),
        ("avril", 4),
        ("mai", 5),
        ("juin", 6),
        ("juillet", 7),
        ("août", 8),
        ("septembre", 9),
        ("octobre", 10),
        ("novembre", 11),
        ("décembre", 12),
    ];

    // 1) Normalize time: "21h05" → "21:05"
    let s = s.replace('h', ":");

    // 2) Extract day + month from either "week-end du 06/07 month" or "week-day DD month"
    let words: Vec<&str> = s.split_whitespace().collect();

    // Find the month name position and get the day number from the preceding word
    let mut day: Option<u32> = None;
    let mut month: Option<u32> = None;
    let mut year: Option<i32> = None;
    let mut time_part: Option<&str> = None;

    for (i, word) in words.iter().enumerate() {
        if let Some(&(_, m)) = months.iter().find(|(name, _)| *name == *word) {
            month = Some(m);
            // A weekend remains eligible through its last day.
            if i > 0 {
                let prev = words[i - 1];
                if let Some(d) = parse_french_day(prev) {
                    day = Some(d);
                }
            }
        }
        // Check for year (a 4-digit number)
        if word.len() == 4
            && word.chars().all(|c| c.is_ascii_digit())
            && let Ok(y) = word.parse::<i32>()
            && (2020..=2100).contains(&y)
        {
            year = Some(y);
        }
        // Check for time (HH:MM pattern)
        if word.contains(':') && word.len() <= 5 {
            let parts: Vec<&str> = word.split(':').collect();
            if parts.len() == 2
                && parts[0].len() <= 2
                && parts[1].len() == 2
                && parts[0].chars().all(|c| c.is_ascii_digit())
                && parts[1].chars().all(|c| c.is_ascii_digit())
            {
                time_part = Some(word);
            }
        }
    }

    let month = month?;
    let day = day?;
    let year = year.or_else(|| season_start.checked_add(i32::from(month <= 6)))?;

    // Build the date string
    if let Some(time) = time_part {
        NaiveDateTime::parse_from_str(
            &format!("{:04}-{:02}-{:02} {}", year, month, day, time),
            "%Y-%m-%d %H:%M",
        )
        .ok()
    } else {
        NaiveDate::from_ymd_opt(year, month, day)?.and_hms_nano_opt(23, 59, 59, 999_999_999)
    }
}

/// Parser for a French day string, which may be a simple number or a range (e.g., "06/07").
///
/// # Arguments
/// * `word` - A string slice representing the day or day range in French format
///
/// # Returns
/// An `Option<u32>` containing the parsed day number, or `None` if the string cannot be parsed.
///
/// Extract a day number from a word that may be:
/// - A simple number: `"6"` → `6`
/// - A day range: `"06/07"` → `7` (last day)
fn parse_french_day(word: &str) -> Option<u32> {
    if word.contains('/') {
        let last = word.split('/').nth(1)?;
        return last.parse::<u32>().ok();
    }
    word.parse::<u32>().ok()
}

/// Command to launch these tests :  cargo test -p parser --lib encounter -- --nocapture
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::club::ClubType;
    use chrono::Timelike;

    // Builds a minimal encounter (Rugby, "Test") for date parsing checks.
    fn enc(date: &str) -> Encounter {
        Encounter::new(
            ClubType::StadeRochelais,
            "Test".to_string(),
            date.to_string(),
            MatchNature::Rugby,
            None,
        )
    }

    #[test]
    fn parse_weekday_day_month_time() {
        let e = enc("samedi 6 juin à 21h05");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.month(), 6);
        assert_eq!(dt.day(), 6);
        assert_eq!(dt.hour(), 21);
        assert_eq!(dt.minute(), 5);
    }

    #[test]
    fn parse_weekday_day_month_time_without_h() {
        let e = enc("dimanche 17 mai à 21:05");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.month(), 5);
        assert_eq!(dt.day(), 17);
        assert_eq!(dt.hour(), 21);
    }

    #[test]
    fn parse_weekend_range_uses_last_day() {
        let e = enc("week-end du 06/07 juin");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.month(), 6);
        assert_eq!(dt.day(), 7);
    }

    #[test]
    fn parse_weekend_range_second() {
        let e = enc("week-end du 16/17 mai");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.month(), 5);
        assert_eq!(dt.day(), 17);
    }

    #[test]
    fn parse_empty_returns_none() {
        let e = enc("");
        assert!(e.try_parse_date().is_none());
    }

    #[test]
    fn parse_garbage_returns_none() {
        let e = enc("not a date at all");
        assert!(e.try_parse_date().is_none());
    }

    #[test]
    fn formatted_date_output() {
        let e = enc("samedi 6 juin à 21h05");
        let formatted = e.formatted_date();
        // Should contain the date in YYYY-MM-DD HH:MM format
        assert!(
            formatted.contains("06-06"),
            "Expected month-day in formatted date, got: {}",
            formatted
        );
        assert!(
            formatted.contains("21:05"),
            "Expected time in formatted date, got: {}",
            formatted
        );
    }

    #[test]
    fn resale_cutoff_uses_the_season_and_respects_explicit_years() {
        let december = "2026-12-12T12:00:00".parse().unwrap();
        let january = "2027-01-15T20:01:00".parse().unwrap();
        let next = enc("vendredi 15 janvier à 20h00");
        assert!(!next.date_passed_at(2026, december));
        assert!(next.date_passed_at(2026, january));
        assert!(enc("samedi 19 décembre").date_passed_at(2026, january));
        assert!(enc("15 janvier 2026").date_passed_at(2026, december));
        assert!(!enc("15 janvier 2028").date_passed_at(2026, january));
    }

    #[test]
    fn untimed_cards_remain_live_through_the_last_day() {
        let evening = "2027-01-03T23:59:59".parse().unwrap();
        let midnight = "2027-01-04T00:00:00".parse().unwrap();
        for date in ["week-end du 02/03 janvier", "dimanche 3 janvier"] {
            assert!(!enc(date).date_passed_at(2026, evening));
            assert!(enc(date).date_passed_at(2026, midnight));
        }
    }

    #[test]
    fn date_passed_returns_true_for_past_date() {
        let e = enc("samedi 6 juin 2020 à 21h05");
        assert!(e.date_passed(), "2020 date should be passed");
    }

    #[test]
    fn date_passed_returns_false_for_future_date() {
        let e = enc("samedi 6 juin 2099 à 21h05");
        assert!(!e.date_passed(), "2099 date should NOT be passed");
    }

    #[test]
    fn date_passed_returns_false_for_weekend_future() {
        let e = enc("week-end du 06/07 juin 2099");
        assert!(!e.date_passed(), "2099 weekend should NOT be passed");
    }

    #[test]
    fn date_passed_returns_false_when_unparseable() {
        let e = enc("");
        assert!(
            !e.date_passed(),
            "Empty date should not be considered passed"
        );
    }

    #[test]
    fn parse_basketball_date() {
        let e = enc("jeudi 30 avril à 20h00");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.month(), 4);
        assert_eq!(dt.day(), 30);
        assert_eq!(dt.hour(), 20);
    }

    #[test]
    fn parse_with_explicit_year() {
        let e = enc("samedi 6 juin 2025 à 21h05");
        let dt = e.try_parse_date();
        assert!(dt.is_some(), "Failed to parse: {}", e.date);
        let dt = dt.unwrap();
        assert_eq!(dt.year(), 2025);
        assert_eq!(dt.month(), 6);
        assert_eq!(dt.day(), 6);
    }

    // Sport-naming badges classify; promotional badges return `None` so the
    // caller falls back on the title.
    #[test]
    fn from_badge_classifies_sports_and_ignores_promos() {
        assert_eq!(MatchNature::from_badge("RUGBY"), Some(MatchNature::Rugby));
        assert_eq!(MatchNature::from_badge("rugby"), Some(MatchNature::Rugby));
        assert_eq!(
            MatchNature::from_badge("BASKET"),
            Some(MatchNature::Basketball)
        );
        // Live 2026-10-21: the UBB card shows its resale deadline as badge.
        assert_eq!(
            MatchNature::from_badge("DERNIÈRE MISE EN VENTE À 18H00"),
            None
        );
        assert_eq!(MatchNature::from_badge("REPAS"), None);
        assert_eq!(MatchNature::from_badge("INSIDE XPERIENCE"), None);
        assert_eq!(MatchNature::from_badge(""), None);
    }
}
