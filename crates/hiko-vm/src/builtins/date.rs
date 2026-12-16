use super::*;
use hiko_builtin_meta::DateError;
use hiko_std_native::date::{
    self, TimeZone, Timestamp, Zoned, canonical_offset_string, format_offset_minutes,
    parse_date_canonical, parse_timezone_canonical, zone_name,
};

pub(crate) fn entries() -> &'static [(&'static str, BuiltinFn)] {
    &[
        ("date_utc_tz", utc_tz as BuiltinFn),
        ("date_local_tz", local_tz),
        ("date_timezone_of", timezone_of),
        ("date_fixed_offset", fixed_offset),
        ("date_utc_now", utc_now),
        ("date_now_in", now_in),
        ("date_from_instant", from_instant),
        ("date_to_epoch_ms", to_epoch_ms),
        ("date_to_timezone", to_timezone),
        ("date_in_timezone", in_timezone),
        ("date_year", year),
        ("date_month", month),
        ("date_day", day),
        ("date_hour", hour),
        ("date_minute", minute),
        ("date_second", second),
        ("date_millisecond", millisecond),
        ("date_weekday", weekday),
        ("date_to_rfc3339", to_rfc3339),
        ("date_to_rfc2822", to_rfc2822),
        ("date_format", format),
        ("date_parse_rfc3339", parse_rfc3339),
        ("date_parse_rfc9557", parse_rfc9557),
    ]
}

fn alloc_string(heap: &mut Heap, text: impl Into<String>) -> Result<Value, String> {
    let text: String = text.into();
    heap_alloc(heap, HeapObject::String(text.into()))
}

fn text_result(heap: &mut Heap, result: Result<String, DateError>) -> Result<Value, String> {
    let value = match result {
        Ok(text) => Ok(alloc_string(heap, text)?),
        Err(error) => Err(error),
    };
    crate::outcome::alloc(heap, value)
}

fn extract_string_value(value: Value, heap: &Heap, name: &str) -> Result<String, String> {
    match value {
        Value::Heap(r) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::String(s) => Ok(s.to_string()),
            _ => Err(format!("{name}: expected String")),
        },
        _ => Err(format!("{name}: expected String")),
    }
}

fn extract_int_value(value: Value, name: &str) -> Result<i64, String> {
    match value {
        Value::Int(n) => Ok(n),
        _ => Err(format!("{name}: expected Int")),
    }
}

fn extract_string_pair(
    args: &[Value],
    heap: &Heap,
    name: &str,
) -> Result<(String, String), String> {
    match args.first().copied() {
        Some(Value::Heap(r)) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) if t.len() >= 2 => Ok((
                extract_string_value(t[0], heap, name)?,
                extract_string_value(t[1], heap, name)?,
            )),
            _ => Err(format!("{name}: expected (String, String)")),
        },
        _ => Err(format!("{name}: expected (String, String)")),
    }
}

fn extract_int_string_pair(
    args: &[Value],
    heap: &Heap,
    name: &str,
) -> Result<(i64, String), String> {
    match args.first().copied() {
        Some(Value::Heap(r)) => match heap.get(r).map_err(|e| e.to_string())? {
            HeapObject::Tuple(t) if t.len() >= 2 => Ok((
                extract_int_value(t[0], name)?,
                extract_string_value(t[1], heap, name)?,
            )),
            _ => Err(format!("{name}: expected (Int, String)")),
        },
        _ => Err(format!("{name}: expected (Int, String)")),
    }
}

fn extract_date_arg(args: &[Value], heap: &Heap, name: &str) -> Result<Zoned, String> {
    let text = extract_string_arg(args, heap, name)?;
    parse_date_canonical(&text, name)
}

pub(super) fn utc_tz(_args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    alloc_string(heap, "UTC")
}

pub(super) fn local_tz(_args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    local_zone(heap, TimeZone::try_system().ok())
}

pub(crate) fn local_zone(heap: &mut Heap, zone: Option<TimeZone>) -> Result<Value, String> {
    text_result(
        heap,
        zone.ok_or(DateError::TimezoneUnavailable)
            .and_then(zone_name),
    )
}

pub(super) fn timezone_of(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = extract_string_arg(args, heap, "date_timezone_of")?;
    let zone = TimeZone::get(&name).map_err(|_| DateError::TimezoneUnavailable);
    text_result(heap, zone.and_then(zone_name))
}

pub(super) fn fixed_offset(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let minutes = extract_int_value(args[0], "date_fixed_offset")?;
    if !(-1559..=1559).contains(&minutes) {
        return text_result(heap, Err(DateError::InvalidOffset));
    }
    text_result(heap, Ok(format_offset_minutes(minutes as i32)))
}

pub(crate) fn clock_date(
    heap: &mut Heap,
    zone: TimeZone,
    now: Option<Timestamp>,
) -> Result<Value, String> {
    text_result(
        heap,
        now.ok_or(DateError::ClockUnavailable)
            .map(|ts| ts.to_zoned(zone).to_string()),
    )
}

fn clock() -> Option<Timestamp> {
    Timestamp::try_from(std::time::SystemTime::now()).ok()
}

pub(super) fn utc_now(_args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    clock_date(heap, TimeZone::UTC, clock())
}

pub(super) fn now_in(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let name = extract_string_arg(args, heap, "date_now_in")?;
    match parse_timezone_canonical(&name) {
        Ok(zone) => clock_date(heap, zone, clock()),
        Err(_) => text_result(heap, Err(DateError::TimezoneUnavailable)),
    }
}

pub(super) fn from_instant(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (epoch_ms, tz_text) = extract_int_string_pair(args, heap, "date_from_instant")?;
    let result = Timestamp::from_millisecond(epoch_ms)
        .map_err(|_| DateError::OutOfRange)
        .and_then(|ts| {
            parse_timezone_canonical(&tz_text)
                .map(|tz| ts.to_zoned(tz).to_string())
                .map_err(|_| DateError::TimezoneUnavailable)
        });
    text_result(heap, result)
}

// A sealed canonical date has already parsed. Re-resolving its zone may fail
// if the timezone database has changed; jiff has no finer typed cause.
fn sealed_date(
    args: &[Value],
    heap: &Heap,
    name: &str,
) -> Result<Result<Zoned, DateError>, String> {
    let text = extract_string_arg(args, heap, name)?;
    Ok(date::sealed(&text))
}

pub(super) fn to_epoch_ms(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let date = sealed_date(args, heap, "date_to_epoch_ms")?;
    crate::outcome::alloc(
        heap,
        date.map(|zoned| Value::Int(zoned.timestamp().as_millisecond())),
    )
}

pub(super) fn to_timezone(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let date = sealed_date(args, heap, "date_to_timezone")?;
    text_result(
        heap,
        date.map(|zoned| {
            zoned
                .time_zone()
                .iana_name()
                .map(ToString::to_string)
                .unwrap_or_else(|| canonical_offset_string(zoned.offset()))
        }),
    )
}

pub(super) fn in_timezone(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (date_text, tz_text) = extract_string_pair(args, heap, "date_in_timezone")?;
    let result = parse_date_canonical(&date_text, "date_in_timezone")
        .and_then(|zoned| {
            parse_timezone_canonical(&tz_text).map(|tz| zoned.with_time_zone(tz).to_string())
        })
        .map_err(|_| DateError::TimezoneUnavailable);
    text_result(heap, result)
}

pub(super) fn year(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_year")?.year().into(),
    ))
}

pub(super) fn month(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_month")?.month().into(),
    ))
}

pub(super) fn day(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_day")?.day().into(),
    ))
}

pub(super) fn hour(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_hour")?.hour().into(),
    ))
}

pub(super) fn minute(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_minute")?.minute().into(),
    ))
}

pub(super) fn second(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_second")?.second().into(),
    ))
}

pub(super) fn millisecond(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    Ok(Value::Int(
        extract_date_arg(args, heap, "date_millisecond")?
            .millisecond()
            .into(),
    ))
}

pub(super) fn weekday(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let weekday = extract_date_arg(args, heap, "date_weekday")?
        .weekday()
        .to_monday_one_offset();
    Ok(Value::Int(i64::from(weekday)))
}

fn render(heap: &mut Heap, date: Result<Zoned, DateError>, pattern: &str) -> Result<Value, String> {
    text_result(heap, date::render(date, pattern))
}

pub(super) fn to_rfc3339(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let date = sealed_date(args, heap, "date_to_rfc3339")?;
    render(heap, date, "%Y-%m-%dT%H:%M:%S%.3f%:z")
}

pub(super) fn to_rfc2822(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let date = sealed_date(args, heap, "date_to_rfc2822")?;
    render(heap, date, "%a, %d %b %Y %H:%M:%S %z")
}

pub(super) fn format(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let (pattern, text) = extract_string_pair(args, heap, "date_format")?;
    render(heap, date::sealed(&text), &pattern)
}

pub(super) fn parse_rfc3339(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let input = extract_string_arg(args, heap, "date_parse_rfc3339")?;
    text_result(heap, date::rfc3339(&input))
}

pub(super) fn parse_rfc9557(args: &[Value], heap: &mut Heap) -> Result<Value, String> {
    let input = extract_string_arg(args, heap, "date_parse_rfc9557")?;
    text_result(heap, date::rfc9557(&input))
}

#[cfg(test)]
mod tests {
    use super::super::test_helpers::{failure, success};
    use super::*;
    use smallvec::smallvec;

    fn heap_string(value: Value, heap: &Heap) -> String {
        match success(value, heap) {
            Value::Heap(r) => match heap.get(r).unwrap() {
                HeapObject::String(text) => text.to_string(),
                other => panic!("expected string, got {other:?}"),
            },
            other => panic!("expected heap string, got {other:?}"),
        }
    }

    fn string_arg(heap: &mut Heap, text: &str) -> Value {
        alloc_string(heap, text).unwrap()
    }

    fn tuple2(heap: &mut Heap, left: Value, right: Value) -> Value {
        heap_alloc(heap, HeapObject::Tuple(smallvec![left, right])).unwrap()
    }

    #[test]
    fn timezone_lookup_accepts_budapest() {
        let mut heap = Heap::new();
        let result = timezone_of(&[string_arg(&mut heap, "Europe/Budapest")], &mut heap).unwrap();
        let value = heap_string(result, &heap);
        assert_eq!(value, "Europe/Budapest");
    }

    #[test]
    fn timezone_lookup_rejects_unknown_name() {
        let mut heap = Heap::new();
        let result = timezone_of(&[string_arg(&mut heap, "Mars/Olympus")], &mut heap).unwrap();
        failure(result, &heap, 1);
    }

    #[test]
    fn rfc9557_round_trip_preserves_zone_name() {
        let mut heap = Heap::new();
        let parsed = parse_rfc9557(
            &[string_arg(
                &mut heap,
                "2026-04-19T14:23:07+02:00[Europe/Budapest]",
            )],
            &mut heap,
        )
        .unwrap();
        let canonical = heap_string(parsed, &heap);
        assert!(canonical.contains("[Europe/Budapest]"));
        let tz = to_timezone(&[string_arg(&mut heap, &canonical)], &mut heap).unwrap();
        assert_eq!(heap_string(tz, &heap), "Europe/Budapest");
    }

    #[test]
    fn rfc3339_round_trip_preserves_fixed_offset() {
        let mut heap = Heap::new();
        let parsed = parse_rfc3339(
            &[string_arg(&mut heap, "2026-04-19T14:23:07+02:00")],
            &mut heap,
        )
        .unwrap();
        let canonical = heap_string(parsed, &heap);
        assert!(canonical.contains("[+02:00]"));
        let tz = to_timezone(&[string_arg(&mut heap, &canonical)], &mut heap).unwrap();
        assert_eq!(heap_string(tz, &heap), "+02:00");
    }

    #[test]
    fn timezone_conversion_preserves_epoch() {
        let mut heap = Heap::new();
        let source = "2026-04-19T14:23:07+02:00[Europe/Budapest]";
        let source_arg = string_arg(&mut heap, source);
        let utc_arg = string_arg(&mut heap, "UTC");
        let source_and_tz = tuple2(&mut heap, source_arg, utc_arg);
        let converted = in_timezone(&[source_and_tz], &mut heap).unwrap();
        let source_ms = to_epoch_ms(&[string_arg(&mut heap, source)], &mut heap).unwrap();
        let converted_text = heap_string(converted, &heap);
        let converted_arg = string_arg(&mut heap, &converted_text);
        let converted_ms = to_epoch_ms(&[converted_arg], &mut heap).unwrap();
        match (success(source_ms, &heap), success(converted_ms, &heap)) {
            (Value::Int(source_ms), Value::Int(converted_ms)) => {
                assert_eq!(source_ms, converted_ms)
            }
            other => panic!("expected Ints, got {other:?}"),
        }
    }

    #[test]
    fn fixed_offset_formats_canonically() {
        let mut heap = Heap::new();
        let text = fixed_offset(&[Value::Int(90)], &mut heap).unwrap();
        assert_eq!(heap_string(text, &heap), "+01:30");
    }
}
