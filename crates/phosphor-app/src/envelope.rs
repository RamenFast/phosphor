// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared station envelopes for desktop one-shot commands.

use std::io::{IsTerminal, Write};
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json::{Map, Value, json};

pub(crate) const TOOL: &str = "phosphor";

pub(crate) fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

// Gregorian civil date from Unix days. UTC needs no subprocess or timezone database.
fn timestamp(seconds: u64) -> String {
    let days = (seconds / 86400) as i64 + 719468;
    let era = days / 146097;
    let doe = days - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let hour = seconds / 3600 % 24;
    let minute = seconds / 60 % 60;
    let second = seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub(crate) fn now() -> String {
    timestamp(SystemTime::now().duration_since(UNIX_EPOCH)
        .unwrap_or_default().as_secs())
}

pub(crate) fn wants_json(args: &[String]) -> bool {
    args.iter().any(|a| a == "--json")
        || args.windows(2).any(|a| a == ["--output", "json"])
        || !std::io::stdout().is_terminal()
}

pub(crate) fn base_envelope(status: &str) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("status".into(), json!(status));
    map.insert("tool".into(), json!(TOOL));
    map.insert("version".into(), json!(version()));
    map.insert("ts".into(), json!(now()));
    map
}

pub(crate) fn ok_envelope() -> Map<String, Value> {
    base_envelope("ok")
}

pub(crate) fn error_envelope(error: &str, fix: &str) -> Map<String, Value> {
    let mut map = base_envelope("error");
    map.insert("error".into(), json!(error));
    map.insert("fix".into(), json!(fix));
    map
}

pub(crate) fn emit_json(map: &Map<String, Value>) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", Value::Object(map.clone()));
}

pub(crate) fn fail(json: bool, code: i32, error: &str, fix: &str) -> i32 {
    if json {
        emit_json(&error_envelope(error, fix));
    } else {
        eprintln!("{error}\nfix: {fix}");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates_cover_epoch_leap_day_and_century() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(951827696), "2000-02-29T12:34:56Z");
        assert_eq!(timestamp(4107542400), "2100-03-01T00:00:00Z");
    }
}
