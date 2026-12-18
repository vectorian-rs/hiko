use hiko_builtin_meta::DateError;
use jiff::fmt::{strtime, temporal::DateTimeParser};
use jiff::tz::Offset;
pub use jiff::{Timestamp, Zoned, tz::TimeZone};
static TEMPORAL_PARSER: DateTimeParser = DateTimeParser::new();

fn parse_offset_minutes(text: &str) -> Result<i32, String> {
    if text.eq_ignore_ascii_case("z") {
        return Ok(0);
    }

    let (sign, rest) = match text.as_bytes().first().copied() {
        Some(b'+') => (1, &text[1..]),
        Some(b'-') => (-1, &text[1..]),
        _ => return Err(format!("invalid offset '{text}'")),
    };
    // Digits only, so the fixed-width slices below stay on char boundaries
    // and `parse` cannot accept a second sign.
    if !rest.bytes().all(|b| b.is_ascii_digit() || b == b':') {
        return Err(format!("invalid offset '{text}'"));
    }

    let (hours, minutes) = if let Some((h, m)) = rest.split_once(':') {
        let hours = h
            .parse::<i32>()
            .map_err(|_| format!("invalid offset '{text}'"))?;
        let minutes = m
            .parse::<i32>()
            .map_err(|_| format!("invalid offset '{text}'"))?;
        (hours, minutes)
    } else if rest.len() == 2 {
        let hours = rest
            .parse::<i32>()
            .map_err(|_| format!("invalid offset '{text}'"))?;
        (hours, 0)
    } else if rest.len() == 4 {
        let hours = rest[0..2]
            .parse::<i32>()
            .map_err(|_| format!("invalid offset '{text}'"))?;
        let minutes = rest[2..4]
            .parse::<i32>()
            .map_err(|_| format!("invalid offset '{text}'"))?;
        (hours, minutes)
    } else {
        return Err(format!("invalid offset '{text}'"));
    };

    // jiff accepts offsets up to 25:59:59; the bound also keeps the
    // arithmetic below from overflowing.
    if !(0..=59).contains(&minutes) || !(0..=25).contains(&hours) {
        return Err(format!("invalid offset '{text}'"));
    }

    Ok(sign * (hours * 60 + minutes))
}

pub fn format_offset_minutes(minutes: i32) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let abs = minutes.unsigned_abs();
    let hours = abs / 60;
    let mins = abs % 60;
    format!("{sign}{hours:02}:{mins:02}")
}

fn offset_from_minutes(minutes: i32) -> Result<Offset, String> {
    Offset::from_seconds(minutes.saturating_mul(60))
        .map_err(|e| format!("invalid fixed offset {minutes} minutes: {e}"))
}

pub fn canonical_offset_string(offset: Offset) -> String {
    let offset_seconds = offset.seconds();
    if offset_seconds % 60 == 0 {
        format_offset_minutes(offset_seconds / 60)
    } else {
        offset.to_string()
    }
}

pub fn zone_name(tz: TimeZone) -> Result<String, DateError> {
    if tz.is_unknown() {
        return Err(DateError::TimezoneUnavailable);
    }
    if let Some(name) = tz.iana_name() {
        return Ok(name.to_owned());
    }
    tz.to_fixed_offset()
        .map(canonical_offset_string)
        .map_err(|_| DateError::TimezoneUnavailable)
}

pub fn parse_timezone_canonical(text: &str) -> Result<TimeZone, String> {
    if text == "UTC" {
        return Ok(TimeZone::UTC);
    }

    if text.starts_with('+') || text.starts_with('-') {
        return Ok(TimeZone::fixed(offset_from_minutes(parse_offset_minutes(
            text,
        )?)?));
    }

    TimeZone::get(text).map_err(|e| format!("invalid timezone '{text}': {e}"))
}

pub fn parse_date_canonical(text: &str, name: &str) -> Result<Zoned, String> {
    text.parse::<Zoned>().map_err(|e| format!("{name}: {e}"))
}

fn extract_rfc3339_offset(input: &str) -> Result<TimeZone, String> {
    if input.ends_with('Z') || input.ends_with('z') {
        return Ok(TimeZone::UTC);
    }

    let marker = input
        .rfind(['T', 't', ' '])
        .ok_or_else(|| "missing datetime separator in RFC3339 string".to_string())?;
    let tail = &input[marker + 1..];
    let plus = tail.rfind('+');
    let minus = tail.rfind('-');
    let offset_start = match (plus, minus) {
        (Some(p), Some(m)) => marker + 1 + p.max(m),
        (Some(p), None) => marker + 1 + p,
        (None, Some(m)) => marker + 1 + m,
        (None, None) => {
            return Err("missing UTC offset in RFC3339 string".into());
        }
    };

    let offset_text = &input[offset_start..];
    Ok(TimeZone::fixed(offset_from_minutes(parse_offset_minutes(
        offset_text,
    )?)?))
}

pub fn render(date: Result<Zoned, DateError>, pattern: &str) -> Result<String, DateError> {
    date.and_then(|zoned| strtime::format(pattern, &zoned).map_err(|_| DateError::InvalidFormat))
}

pub fn rfc3339(input: &str) -> Result<String, DateError> {
    TEMPORAL_PARSER
        .parse_timestamp(input)
        .map_err(|_| DateError::InvalidSyntax)
        .and_then(|ts| {
            extract_rfc3339_offset(input)
                .map(|tz| ts.to_zoned(tz).to_string())
                .map_err(|_| DateError::InvalidSyntax)
        })
}

pub fn rfc9557(input: &str) -> Result<String, DateError> {
    input
        .parse::<Zoned>()
        .map(|date| date.to_string())
        .map_err(|_| DateError::InvalidSyntax)
}

pub fn sealed(text: &str) -> Result<Zoned, DateError> {
    text.parse().map_err(|_| DateError::TimezoneUnavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimum_offset_does_not_overflow() {
        assert_eq!(format_offset_minutes(i32::MIN), "-35791394:08");
    }

    #[test]
    fn parse_offset_minutes_accepts_supported_forms() {
        assert_eq!(parse_offset_minutes("Z"), Ok(0));
        assert_eq!(parse_offset_minutes("+05:30"), Ok(330));
        assert_eq!(parse_offset_minutes("-0130"), Ok(-90));
        assert_eq!(parse_offset_minutes("+02"), Ok(120));
    }

    #[test]
    fn parse_offset_minutes_rejects_malformed_input_without_panicking() {
        for text in ["+1\u{e9}1", "+99999999:00", "+-5:00", "+25:60", "+26:00"] {
            assert!(parse_offset_minutes(text).is_err(), "{text}");
        }
    }
}
