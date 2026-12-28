//! The Time and Date plugin.
use super::{Action, Item, matcher, plugins::Host};
use crate::app::tr;

/// An instant, as local wall-clock parts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub ms: u32,
    /// Milliseconds since 1970, UTC.
    pub unix_ms: i64,
    /// Local minus UTC.
    pub offset_min: i32,
}

/// Days since 1970 of a date (Howard Hinnant's algorithm).
pub fn days(year: i64, month: u32, day: u32) -> i64 {
    let y = year - (month <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The parts of an instant moved by `offset_min`.
pub fn moment(unix_ms: i64, offset_min: i32) -> Moment {
    let t = unix_ms + offset_min as i64 * 60_000;
    let z = t.div_euclid(86_400_000) + 719_468;
    let rest = t.rem_euclid(86_400_000) as u32;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Moment {
        year: yoe + era * 400 + (month <= 2) as i64,
        month,
        day: (doy - (153 * mp + 2) / 5 + 1) as u32,
        hour: rest / 3_600_000,
        minute: rest / 60_000 % 60,
        second: rest / 1000 % 60,
        ms: rest % 1000,
        unix_ms,
        offset_min,
    }
}

/// `u…` Unix seconds, `ums…` milliseconds, `ft…` Windows file time, or `yyyy-mm-dd[ hh:mm[:ss]]` or
/// `hh:mm[:ss]` in local time. Returns (milliseconds since 1970 UTC).
pub fn parse(text: &str, now: &Moment) -> Option<i64> {
    let text = text.trim().to_ascii_lowercase();
    let number = |s: &str| s.trim().parse::<i64>().ok().filter(|n| n.unsigned_abs() < 1 << 60);
    let ms = if let Some(n) = text.strip_prefix("ums") {
        number(n)?
    } else if let Some(n) = text.strip_prefix("ft") {
        number(n)? / 10_000 - 11_644_473_600_000
    } else if let Some(n) = text.strip_prefix('u') {
        number(n)?.checked_mul(1000)?
    } else {
        let (date, time) = match text.split_once([' ', 't']) {
            Some((d, t)) => (Some(d), Some(t)),
            None if text.contains(':') => (None, Some(text.as_str())),
            None => (Some(text.as_str()), None),
        };
        let parts = |s: &str, sep: char| s.split(sep).map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
        let (year, month, day) = match date {
            Some(d) => match parts(d, '-')?[..] {
                [y, m, d] if y > 1600 && y < 10_000 && (1..=12).contains(&m) && (1..=31).contains(&d) => (y as i64, m, d),
                _ => return None,
            },
            None => (now.year, now.month, now.day),
        };
        let (h, m, s) = match time.map(|t| parts(t, ':')) {
            None => (0, 0, 0),
            Some(Some(p)) => match p[..] {
                [h, m] if h < 24 && m < 60 => (h, m, 0),
                [h, m, s] if h < 24 && m < 60 && s < 60 => (h, m, s),
                _ => return None,
            },
            Some(None) => return None,
        };
        (days(year, month, day) * 86_400 + (h * 3600 + m * 60 + s) as i64 - now.offset_min as i64 * 60) * 1000
    };
    // Years 1601 to 9999.
    (-11_644_473_600_000..=253_402_300_799_000).contains(&ms).then_some(ms)
}

/// Sunday is 0.
fn weekday(m: &Moment) -> u32 {
    (days(m.year, m.month, m.day) + 4).rem_euclid(7) as u32
}

struct Format {
    label: &'static str,
    value: String,
    /// Shown in global searches when only "now" results are wanted.
    main: bool,
    words: &'static str,
    calendar: bool,
}

fn formats(m: &Moment, host: &dyn Host, seconds: bool, weekday_in_date: bool) -> Vec<Format> {
    let time = host.time_text(m, seconds);
    let date = host.date_text(m, weekday_in_date);
    let utc = moment(m.unix_ms, 0);
    let ymd = |m: &Moment| format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", m.year, m.month, m.day, m.hour, m.minute, m.second);
    let offset = format!("{}{:02}:{:02}", if m.offset_min < 0 { '-' } else { '+' }, m.offset_min.abs() / 60, m.offset_min.abs() % 60);
    let start = days(m.year, 1, 1);
    let day_of_year = days(m.year, m.month, m.day) - start + 1;
    let first = host.first_day_of_week();
    // The week that has the first day is the first one.
    let week = |day_of_period: i64, first_weekday: u32| (day_of_period - 1 + ((first_weekday + 7 - first) % 7) as i64) / 7 + 1;
    let in_month = |y: i64, mo: u32| days(if mo == 12 { y + 1 } else { y }, mo % 12 + 1, 1) - days(y, mo, 1);
    let start_weekday = |mo: u32| (days(m.year, mo, 1) + 4).rem_euclid(7) as u32;
    let f = |label, value: String, words, calendar| Format { label, value, main: false, words, calendar };
    let main = |x: Format| Format { main: true, ..x };
    let leap = in_month(m.year, 2) == 29;
    vec![
        main(f(tr("Time", "Hora"), time.clone(), "time now", false)),
        main(f(tr("Date", "Fecha"), date.clone(), "date now today", true)),
        main(f(tr("Date and time", "Fecha y hora"), format!("{date} {time}"), "date time now", true)),
        f(tr("Hour", "Hora del día"), m.hour.to_string(), "time", false),
        f(tr("Minute", "Minuto"), m.minute.to_string(), "time", false),
        f(tr("Second", "Segundo"), m.second.to_string(), "time", false),
        f(tr("Millisecond", "Milisegundo"), m.ms.to_string(), "time", false),
        f(tr("Day (week day)", "Día (de la semana)"), host.day_name(weekday(m)), "date", true),
        f(tr("Day of the week (week day)", "Día de la semana"), ((weekday(m) + 7 - first) % 7 + 1).to_string(), "date", true),
        f(tr("Day of the month", "Día del mes"), m.day.to_string(), "date", true),
        f(tr("Day of the year", "Día del año"), day_of_year.to_string(), "date", true),
        f(tr("Week of the month", "Semana del mes"), week(m.day as i64, start_weekday(m.month)).to_string(), "date", true),
        f(tr("Week of the year (calendar week, week number)", "Semana del año (número de semana)"), week(day_of_year, start_weekday(1)).to_string(), "date week", true),
        f(tr("Month", "Mes"), host.month_name(m.month), "date", true),
        f(tr("Month of the year", "Mes del año"), m.month.to_string(), "date", true),
        f(tr("Days in month", "Días del mes"), in_month(m.year, m.month).to_string(), "date", true),
        f(tr("Year", "Año"), m.year.to_string(), "date", true),
        f(tr("Leap year", "Año bisiesto"), if leap { tr("This is a leap year.", "Es un año bisiesto.") } else { tr("This is not a leap year.", "No es un año bisiesto.") }.into(), "date", true),
        f(tr("Unix epoch time", "Tiempo Unix"), m.unix_ms.div_euclid(1000).to_string(), "unix time now", false),
        f(tr("Unix epoch time in milliseconds", "Tiempo Unix en milisegundos"), m.unix_ms.to_string(), "unix time now", false),
        f(tr("Windows file time (Int64 number)", "Hora de archivo de Windows (Int64)"), ((m.unix_ms + 11_644_473_600_000) as i128 * 10_000).to_string(), "time now", false),
        f(tr("Universal time: YYYY-MM-DDThh:mm:ss", "Hora universal: AAAA-MM-DDThh:mm:ss"), ymd(&utc), "utc date time now", true),
        f(tr("ISO 8601", "ISO 8601"), ymd(m), "iso date time now", true),
        f(tr("ISO 8601 UTC", "ISO 8601 UTC"), format!("{}Z", ymd(&utc)), "iso utc date time", true),
        f(tr("ISO 8601 with time zone", "ISO 8601 con zona horaria"), format!("{}{offset}", ymd(m)), "iso date time", true),
        f(tr("RFC1123", "RFC1123"), rfc1123(&utc), "rfc date time now", true),
    ]
}

fn rfc1123(m: &Moment) -> String {
    const D: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT", D[weekday(m) as usize], m.day, M[m.month as usize - 1], m.year, m.hour, m.minute, m.second)
}

/// `what::when` asks about another instant.
pub fn query(keyword: bool, search: &str, host: &dyn Host, only_now_global: bool, seconds: bool, weekday_in_date: bool) -> Vec<Item> {
    let now = host.now();
    let (what, when) = search.split_once("::").map_or((search, None), |(a, b)| (a.trim(), Some(b)));
    let m = match when {
        Some(text) => match parse(text, &now) {
            Some(ms) => moment(ms, host.offset_at(ms)),
            None => return vec![],
        },
        // A date or number alone, with the keyword, is the instant itself.
        None => match parse(what, &now).filter(|_| keyword) {
            Some(ms) => return all(&moment(ms, host.offset_at(ms)), "", keyword, host, false, seconds, weekday_in_date),
            None => now,
        },
    };
    all(&m, what, keyword, host, only_now_global && when.is_none(), seconds, weekday_in_date)
}

fn all(m: &Moment, what: &str, keyword: bool, host: &dyn Host, only_main: bool, seconds: bool, weekday_in_date: bool) -> Vec<Item> {
    let words: Vec<String> = what.to_lowercase().split_whitespace().map(String::from).collect();
    formats(m, host, seconds, weekday_in_date)
        .into_iter()
        .filter_map(|f| {
            let label = f.label.to_lowercase();
            let starts = |text: &str, w: &str| text.split([' ', '(', ':']).any(|t| t.starts_with(w));
            let matched = words.iter().all(|w| starts(&label, w) || starts(f.words, w));
            let score = if words.is_empty() { 0 } else { matcher::score(what, f.label).max(matcher::score(what, f.words)) };
            let shown = if keyword { words.is_empty() || matched || score > 50 } else { !words.is_empty() && matched && (!only_main || f.main) };
            let icon = if f.calendar { "calendar" } else { "time" };
            let sub = format!("{} - {}", f.label, tr("Select or press Ctrl+C to copy", "Elija o pulse Ctrl+C para copiar"));
            let mut item = Item::new(f.value.clone(), sub, icon, if keyword { score } else { score.max(1) }, Action::Copy(f.value));
            item.text = if what.is_empty() { item.title.clone() } else { f.label.to_string() };
            shown.then_some(item)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_arithmetic() {
        assert_eq!(days(1970, 1, 1), 0);
        let m = moment(1_646_408_119_250, 60);
        assert_eq!((m.year, m.month, m.day, m.hour, m.minute, m.second, m.ms), (2022, 3, 4, 16, 35, 19, 250));
        assert_eq!(rfc1123(&moment(0, 0)), "Thu, 01 Jan 1970 00:00:00 GMT");
        let now = moment(0, 120);
        assert_eq!(parse("u1646408119", &now), Some(1_646_408_119_000));
        assert_eq!(parse("ums1646408119250", &now), Some(1_646_408_119_250));
        assert_eq!(parse("2022-03-04 17:35:19", &now), Some(1_646_408_119_000));
        assert_eq!(parse("ft132908817190000000", &now), Some(1_646_408_119_000));
        for bad in ["2022-13-01", "25:00", "hello", "u", "u99999999999999999999"] {
            assert_eq!(parse(bad, &now), None, "{bad}");
        }
    }
}
