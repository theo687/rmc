//! Kleine Textformatierungen für die Ansichten.

use std::ops::Range;

use chrono::{DateTime, Datelike, Local, NaiveDate};

fn local(timestamp_ms: u64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp_millis(i64::try_from(timestamp_ms).ok()?)
        .map(|utc| utc.with_timezone(&Local))
}

pub fn time(timestamp_ms: u64) -> String {
    local(timestamp_ms).map_or_else(String::new, |at| at.format("%H:%M").to_string())
}

const DAYS: [&str; 7] = [
    "Montag",
    "Dienstag",
    "Mittwoch",
    "Donnerstag",
    "Freitag",
    "Samstag",
    "Sonntag",
];

fn weekday(date: NaiveDate) -> &'static str {
    DAYS[date.weekday().num_days_from_monday() as usize]
}

/// Tag für Trennlinien: „Heute“, „Gestern“ oder Wochentag mit Datum.
pub fn day(timestamp_ms: u64) -> String {
    local(timestamp_ms).map_or_else(String::new, |at| {
        day_label(at.date_naive(), Local::now().date_naive())
    })
}

fn day_label(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "Heute".to_owned(),
        1 => "Gestern".to_owned(),
        _ => format!("{}, {}", weekday(date), date.format("%d.%m.%Y")),
    }
}

/// Knappe Angabe für die Raumliste: Uhrzeit, Wochentag oder Datum.
pub fn recent(timestamp_ms: u64) -> String {
    local(timestamp_ms).map_or_else(String::new, |at| {
        let date = at.date_naive();
        match (Local::now().date_naive() - date).num_days() {
            0 => at.format("%H:%M").to_string(),
            1 => "Gestern".to_owned(),
            2..7 => weekday(date).to_owned(),
            _ => date.format("%d.%m.%y").to_string(),
        }
    })
}

pub fn first_line(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .to_owned()
}

/// `@anna:example.org` wird zu `anna`.
pub fn local_part(user_id: &str) -> &str {
    let name = user_id.strip_prefix('@').unwrap_or(user_id);
    name.split(':').next().unwrap_or(name)
}

/// Fundstellen ohne Rücksicht auf Groß- und Kleinschreibung, als Bytebereiche.
pub fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    // Kleinschreibung kann die Bytelänge ändern, deshalb je Zeichen mitführen.
    let folded: Vec<(char, Range<usize>)> = text
        .char_indices()
        .flat_map(|(start, c)| {
            c.to_lowercase()
                .map(move |lower| (lower, start..start + c.len_utf8()))
        })
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while !query.is_empty() && at + query.len() <= folded.len() {
        let window = &folded[at..at + query.len()];
        if window.iter().map(|(c, _)| c).eq(query.iter()) {
            let range = window[0].1.start..window[window.len() - 1].1.end;
            // Ein Zeichen kann zu mehreren werden; Bereiche dürfen nicht überlappen.
            if found
                .last()
                .is_none_or(|last: &Range<usize>| last.end <= range.start)
            {
                found.push(range);
            }
            at += query.len();
        } else {
            at += 1;
        }
    }
    found
}

pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

/// Ordnet eine ID stabil einem von `count` Fächern zu.
pub fn bucket(id: &str, count: usize) -> usize {
    let hash = id.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    // Die unteren Bits streuen bei FNV schlecht.
    (hash ^ (hash >> 10)) as usize % count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_skips_symbols() {
        assert_eq!(initial("#öffentlich"), "Ö");
        assert_eq!(initial("…"), "?");
    }

    #[test]
    fn days_near_today_are_named() {
        let date = |day| NaiveDate::from_ymd_opt(2026, 3, day).unwrap();
        assert_eq!(day_label(date(4), date(4)), "Heute");
        assert_eq!(day_label(date(3), date(4)), "Gestern");
        assert_eq!(day_label(date(2), date(4)), "Montag, 02.03.2026");
    }

    #[test]
    fn matches_ignore_case_and_stay_on_char_boundaries() {
        assert_eq!(matches("Öl und öl", "ÖL"), [0..3, 8..11]);
        assert_eq!(matches("aaa", "aa"), vec![Range { start: 0, end: 2 }]);
        // „İ“ wird klein zu zwei Zeichen.
        for range in matches("xİİx", "i") {
            assert!("xİİx".get(range).is_some());
        }
        assert!(matches("abc", "").is_empty());
    }
}
