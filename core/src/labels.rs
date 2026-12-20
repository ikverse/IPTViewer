//! The lines the screens show about providers, accounts, dates and times, decided once for
//! every app (moved from the PC app on 2026-12-15). Times are Unix seconds; "local" means
//! already moved to local time by the device's offset from UTC.

use crate::xtream::Account;

// ---------------------------------------------------------------------------------------
// Dates and times
// ---------------------------------------------------------------------------------------

/// A local date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    /// 0 = Sunday
    pub weekday: u32,
    /// days since 1970-01-01
    pub days: i64,
}

/// `local` = Unix seconds already moved to local time.
pub fn when(local: i64) -> When {
    let days = local.div_euclid(86400);
    let rem = local.rem_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    When { year: y, month: m, day: d, hour: (rem / 3600) as u32, minute: (rem % 3600 / 60) as u32, weekday: (days + 4).rem_euclid(7) as u32, days }
}

/// Days since 1970-01-01 for a date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// The top bar's clock: "Sat 12 Dec · 21:04".
pub fn clock_label(local_now: i64) -> String {
    let w = when(local_now);
    format!("{} {} {} · {:02}:{:02}", DAYS[w.weekday as usize], w.day, &MONTHS[w.month as usize - 1][..3], w.hour, w.minute)
}

/// "14 June 2027"
pub fn long_date(local: i64) -> String {
    let w = when(local);
    format!("{} {} {}", w.day, MONTHS[w.month as usize - 1], w.year)
}

/// Settings › Last synced: "Today 20:58", "Yesterday 20:58", "12 December 20:58" or, in
/// another year, "12 December 2025 20:58".
pub fn synced_label(local_then: i64, local_now: i64) -> String {
    let (t, n) = (when(local_then), when(local_now));
    let day = match n.days - t.days {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ if t.year == n.year => format!("{} {}", t.day, MONTHS[t.month as usize - 1]),
        _ => format!("{} {} {}", t.day, MONTHS[t.month as usize - 1], t.year),
    };
    format!("{day} {:02}:{:02}", t.hour, t.minute)
}

/// The Providers screen: "Today 20:58" → "Last synced today at 20:58".
pub fn synced_line(label: &str) -> String {
    match label.rsplit_once(' ') {
        Some((day, time)) => {
            let day = if day == "Today" || day == "Yesterday" { day.to_lowercase() } else { day.to_string() };
            format!("Last synced {day} at {time}")
        }
        None => format!("Last synced {label}"),
    }
}

// ---------------------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------------------

/// Settings › Account.
pub fn account_line(expires: Option<i64>, offset: i64) -> String {
    match expires.filter(|x| *x > 0) {
        Some(x) => format!("Active until {}", long_date(x + offset)),
        None => "Active, with no end date".into(),
    }
}

/// The expired screen's sentence, as in the mockup, with the provider's date.
pub fn expired_sentence(expires: Option<i64>, offset: i64) -> String {
    match expires.filter(|x| *x > 0) {
        Some(x) => format!("The provider says this account ended on {}. Renew it with your provider, then try again.", long_date(x + offset)),
        None => "The provider says this account has ended. Renew it with your provider, then try again.".into(),
    }
}

/// What an account answer means for signing in and syncing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountOutcome {
    /// The login works (it can now be saved); when the account ends.
    Accepted { expires: Option<i64> },
    /// The provider refused the login; the text is for the Sign in screen.
    Refused(String),
    /// The account has ended (when the provider says).
    Expired(Option<i64>),
}

/// Reads an account answer at `now` (Unix seconds, UTC).
pub fn account_outcome(a: &Account, now: i64) -> AccountOutcome {
    if !a.auth {
        return AccountOutcome::Refused("The provider did not accept this username and password.".into());
    }
    let st = a.status.trim().to_lowercase();
    if st == "expired" || a.expires.is_some_and(|x| x > 0 && x < now) {
        return AccountOutcome::Expired(a.expires);
    }
    if st == "banned" || st == "disabled" {
        return AccountOutcome::Refused(format!("The provider says this account is {st}."));
    }
    AccountOutcome::Accepted { expires: a.expires }
}

/// A line's colour on the Providers screen.
pub const TONE_NEUTRAL: i32 = 0;
pub const TONE_FINE: i32 = 1;
pub const TONE_PROBLEM: i32 = 2;

/// The Providers screen's status line and tone for an account answer.
pub fn provider_status(a: &Account, now: i64, offset: i64) -> (String, i32) {
    if !a.auth {
        return ("Login not accepted".into(), TONE_PROBLEM);
    }
    let st = a.status.trim().to_lowercase();
    if st == "expired" || a.expires.is_some_and(|x| x > 0 && x < now) {
        return ("Expired".into(), TONE_PROBLEM);
    }
    match a.expires.filter(|x| *x > 0) {
        Some(x) => (format!("Active until {}", long_date(x + offset)), TONE_FINE),
        None => ("Active, no end date".into(), TONE_FINE),
    }
}

/// While the account is being asked about.
pub fn status_checking() -> (String, i32) {
    ("Checking…".into(), TONE_NEUTRAL)
}
/// No login saved for the provider.
pub fn status_signed_out() -> (String, i32) {
    ("Signed out".into(), TONE_NEUTRAL)
}
/// The provider could not be reached.
pub fn status_unreachable() -> (String, i32) {
    ("Can't be reached".into(), TONE_PROBLEM)
}

// ---------------------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------------------

/// The host of a server address, a new provider's default name:
/// "http://line.example.com:8080/" → "line.example.com".
pub fn host_of(server: &str) -> String {
    let s = server.trim();
    let s = s.split_once("://").map(|x| x.1).unwrap_or(s);
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    let s = s.rsplit_once('@').map(|x| x.1).unwrap_or(s);
    let host = if s.starts_with('[') { s.split(']').next().map(|h| format!("{h}]")).unwrap_or_default() } else { s.split(':').next().unwrap_or("").to_string() };
    host.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-12 21:04:00 UTC, a Saturday
    const SAT: i64 = 1_797_109_440;

    #[test]
    fn dates_and_clocks() {
        assert_eq!(days_from_civil(2026, 12, 12) * 86400 + 21 * 3600 + 4 * 60, SAT);
        assert_eq!(clock_label(SAT), "Sat 12 Dec · 21:04");
        assert_eq!(long_date(SAT), "12 December 2026");
        assert_eq!(synced_label(SAT - 360, SAT), "Today 20:58");
        assert_eq!(synced_label(SAT - 86400, SAT), "Yesterday 21:04");
        assert_eq!(synced_label(SAT - 5 * 86400, SAT), "7 December 21:04");
        assert_eq!(synced_label(SAT - 365 * 86400, SAT), "12 December 2025 21:04");
        assert_eq!(synced_line("Today 20:58"), "Last synced today at 20:58");
        assert_eq!(synced_line("7 December 21:04"), "Last synced 7 December at 21:04");
        assert_eq!(when(SAT + 7200).hour, 23);
    }

    #[test]
    fn account_lines() {
        assert_eq!(account_line(Some(SAT), 0), "Active until 12 December 2026");
        assert_eq!(account_line(None, 0), "Active, with no end date");
        assert!(expired_sentence(Some(SAT), 0).contains("ended on 12 December 2026"));
        let mut a = Account { auth: true, status: "Active".into(), ..Default::default() };
        assert_eq!(account_outcome(&a, SAT), AccountOutcome::Accepted { expires: None });
        assert_eq!(provider_status(&a, SAT, 0), ("Active, no end date".into(), TONE_FINE));
        a.expires = Some(SAT - 1);
        assert_eq!(account_outcome(&a, SAT), AccountOutcome::Expired(Some(SAT - 1)));
        assert_eq!(provider_status(&a, SAT, 0), ("Expired".into(), TONE_PROBLEM));
        a.expires = Some(SAT + 86400);
        assert_eq!(provider_status(&a, SAT, 0), ("Active until 13 December 2026".into(), TONE_FINE));
        a.status = "Banned".into();
        assert_eq!(account_outcome(&a, SAT), AccountOutcome::Refused("The provider says this account is banned.".into()));
        a.auth = false;
        assert!(matches!(account_outcome(&a, SAT), AccountOutcome::Refused(_)));
        assert_eq!(provider_status(&a, SAT, 0).0, "Login not accepted");
    }

    #[test]
    fn hosts() {
        assert_eq!(host_of("http://line.example.com:8080/"), "line.example.com");
        assert_eq!(host_of("https://user:pw@tv.example.org/path?x"), "tv.example.org");
        assert_eq!(host_of("[::1]:80"), "[::1]");
        assert_eq!(host_of(""), "");
    }
}
