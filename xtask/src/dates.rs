//! UTC receipt timestamps and calendar dates used by policy checks.

use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};

pub(crate) fn timestamp() -> Result<String, time::error::Format> {
    OffsetDateTime::now_utc().format(&Rfc3339)
}

pub(crate) fn today() -> Date {
    OffsetDateTime::now_utc().date()
}

pub(crate) fn parse_date(input: &str) -> Result<Date, time::error::Parse> {
    Date::parse(
        input,
        time::macros::format_description!("[year]-[month]-[day]"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_are_rfc3339_utc() -> anyhow::Result<()> {
        let timestamp = OffsetDateTime::parse(&timestamp()?, &Rfc3339)?;
        assert!(timestamp.offset().is_utc());
        Ok(())
    }

    #[test]
    fn policy_dates_are_valid_calendar_days() -> anyhow::Result<()> {
        assert_eq!(parse_date("2024-02-29")?.to_string(), "2024-02-29");
        for invalid in [
            "2025-02-29",
            "2026-13-01",
            "2026-03-00",
            "2026-01-01T00:00:00Z",
        ] {
            assert!(parse_date(invalid).is_err());
        }
        Ok(())
    }
}
