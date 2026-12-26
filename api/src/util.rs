use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Utc};
use sqlx::postgres::{PgColumn, PgRow};
use sqlx::{Column, Row, Type};

/// Display format for date columns: "D.M.YYYY".
pub fn fmt_date(d: &NaiveDate) -> String {
    d.format("%-d.%-m.%Y").to_string()
}

/// Display format for timestamp columns, localized (sk-SK).
/// Stored timestamps are UTC; displayed in Europe/Bratislava (CET/CEST).
pub fn fmt_ts(dt: &NaiveDateTime) -> String {
    use chrono::format::Locale;
    dt.and_utc()
        .with_timezone(&chrono_tz::Europe::Bratislava)
        .format_localized("%c", Locale::sk_SK)
        .to_string()
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s.to_string(),
    }
}

/// Two-digit school-year suffix: Sep–Dec belongs to the ending year, e.g. "27" for 2026/27.
pub fn school_year_yy() -> String {
    let now = Local::now();
    let ending = if now.month() >= 9 {
        now.year() + 1
    } else {
        now.year()
    };
    format!("{:02}", ending.rem_euclid(100))
}

/// `{abbrev}{volume}{round}{category}{part?}{type}{yy}{m?}.{ext}`
// Phase 2 refactor will collapse these into a struct; allow until then.
#[allow(clippy::too_many_arguments)]
pub fn document_name(
    abbrev: &str,
    volume: i16,
    round: &str,
    category: &str,
    part: Option<&str>,
    dtype: &str,
    yy: &str,
    is_hungarian: bool,
    ext: &str,
) -> String {
    format!(
        "{abbrev}{volume}{round}{category}{}{}{}{}.{ext}",
        part.unwrap_or(""),
        dtype,
        yy,
        if is_hungarian { "m" } else { "" }
    )
}

pub fn valid_ext(ext: &str) -> bool {
    !ext.is_empty() && ext.len() <= 16 && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn col_to_json(row: &PgRow, i: usize, col: &PgColumn) -> serde_json::Value {
    let null = serde_json::Value::Null;
    let ti = col.type_info().clone();
    if ti == <bool as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<bool>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <i16 as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<i16>, _>(i)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::from(v as i64))
            .unwrap_or(null)
    } else if ti == <i32 as Type<sqlx::Postgres>>::type_info()
        || ti == <i64 as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<i64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <f32 as Type<sqlx::Postgres>>::type_info()
        || ti == <f64 as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<f64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <NaiveDate as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<NaiveDate>, _>(i)
            .ok()
            .flatten()
            .map(|d| serde_json::Value::from(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(null)
    } else if ti == <NaiveDateTime as Type<sqlx::Postgres>>::type_info()
        || ti == <chrono::DateTime<Utc> as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<NaiveDateTime>, _>(i)
            .ok()
            .flatten()
            .map(|dt| serde_json::Value::from(dt.format("%Y-%m-%d %H:%M:%S").to_string()))
            .unwrap_or(null)
    } else {
        row.try_get::<Option<String>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    }
}
