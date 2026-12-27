//! Kleine Textformatierungen für die Ansichten.

use chrono::{DateTime, Datelike, Local};

fn local(timestamp_ms: u64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp_millis(i64::try_from(timestamp_ms).ok()?)
        .map(|utc| utc.with_timezone(&Local))
}

pub fn time(timestamp_ms: u64) -> String {
    local(timestamp_ms).map_or_else(String::new, |at| at.format("%H:%M").to_string())
}

pub fn day(timestamp_ms: u64) -> String {
    const DAYS: [&str; 7] = [
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
        "Sonntag",
    ];
    local(timestamp_ms).map_or_else(String::new, |at| {
        format!(
            "{}, {}",
            DAYS[at.weekday().num_days_from_monday() as usize],
            at.format("%d.%m.%Y")
        )
    })
}

pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

/// Stabiler Farbton (0..1) je Raum oder Person.
pub fn hue(id: &str) -> f32 {
    let hash = id.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    (hash % 360) as f32 / 360.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_skips_symbols() {
        assert_eq!(initial("#öffentlich"), "Ö");
        assert_eq!(initial("…"), "?");
    }
}
