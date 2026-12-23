//! The wall clock, in one place: the epoch seconds the modules read.
//!
//! One implementation, so two modules cannot disagree about what "now" is.
//! The kept answers carry the moment they were taken, and the tool list is
//! kept under a window the server gave: both are read against this clock,
//! and a second copy of it would be a second answer to "what time is it".

use time::format_description::well_known::Rfc3339;

/// Epoch seconds now.
#[must_use]
pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// An epoch second as a log writes it: `2026-12-23T00:05:09Z`.
#[must_use]
pub fn utc(epoch: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(epoch)
        .ok()
        .and_then(|at| at.format(&Rfc3339).ok())
        .unwrap_or_else(|| epoch.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second no calendar can write is logged as the number it is, so the
    /// line still says when.
    #[test]
    fn a_second_past_the_calendar_is_its_number() {
        assert_eq!(utc(1_797_984_309), "2026-12-23T00:05:09Z");
        assert_eq!(utc(i64::MAX), "9223372036854775807");
    }
}
