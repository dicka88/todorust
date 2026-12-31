//! Natural-language dates, in English and Indonesian: "tomorrow at 4pm", "every 2 weeks",
//! "setiap senin", "3 hari lagi", "27 jan".
//!
//! What is recognized becomes a canonical English phrase for the API, so the server reads the
//! same date the app showed while typing.

use chrono::{Datelike, Duration, Months, NaiveDate, NaiveTime, Weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recurrence {
    /// The app cannot tell the next time; the server can.
    Hours(u32),
    Days(u32),
    /// Every so many days from Monday to Friday.
    Workdays(u32),
    Weekly { every: u32, days: Vec<Weekday> },
    Monthly { every: u32, day: Option<u32> },
    Yearly { month: Option<u32>, day: Option<u32> },
    /// Any of several days: "every 2, 15", "every last workday", "every 1st wed jan".
    Any(Vec<Pick>),
}

/// Days of a month, or of one month of the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub nth: Nth,
    pub kind: Kind,
    pub month: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nth {
    Number(u32),
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Day,
    Workday,
    On(Weekday),
}

impl Pick {
    fn holds(&self, date: NaiveDate) -> bool {
        if self.month.is_some_and(|m| m != date.month()) {
            return false;
        }
        let is_kind = |d: NaiveDate| match self.kind {
            Kind::Day => true,
            Kind::Workday => is_workday(d),
            Kind::On(day) => d.weekday() == day,
        };
        let last = last_day_of_month(date.year(), date.month());
        let mut days = (1..=last).filter_map(|d| date.with_day(d)).filter(|d| is_kind(*d));
        match self.nth {
            // A short month's last day stands in for the days it lacks.
            Nth::Number(n) if self.kind == Kind::Day => date.day() == n.min(last),
            Nth::Number(n) => days.nth(n as usize - 1) == Some(date),
            Nth::Last => days.next_back() == Some(date),
        }
    }

    fn phrase(&self) -> String {
        let nth = match self.nth {
            Nth::Number(n) if self.kind == Kind::Day => n.to_string(),
            Nth::Number(n) => format!("{n}{}", ordinal_suffix(n)),
            Nth::Last => "last".to_owned(),
        };
        let kind = match self.kind {
            Kind::Day if self.nth == Nth::Last => " day",
            Kind::Day => "",
            Kind::Workday => " workday",
            Kind::On(day) => &format!(" {}", &weekday_name(day)[..3]),
        };
        let month = self.month.map_or(String::new(), |m| format!(" {}", MONTH_NAMES[m as usize - 1]));
        format!("{nth}{kind}{month}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDue {
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub recurrence: Option<Recurrence>,
    /// It repeats from the day it is completed ("every!"), not from the day it was due.
    pub from_completion: bool,
    /// The phrase to send as `due_string`.
    pub phrase: String,
}

const DAY_NAMES: [&str; 7] = [
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
];
const MONTH_NAMES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

pub fn weekday_name(day: Weekday) -> &'static str {
    DAY_NAMES[day.num_days_from_monday() as usize]
}

pub fn parse_weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "mon" | "monday" | "mondays" | "senin" => Weekday::Mon,
        "tue" | "tues" | "tuesday" | "tuesdays" | "selasa" => Weekday::Tue,
        "wed" | "weds" | "wednesday" | "wednesdays" | "rabu" => Weekday::Wed,
        "thu" | "thur" | "thurs" | "thursday" | "thursdays" | "kamis" => Weekday::Thu,
        "fri" | "friday" | "fridays" | "jumat" | "jum'at" => Weekday::Fri,
        "sat" | "saturday" | "saturdays" | "sabtu" => Weekday::Sat,
        "sun" | "sunday" | "sundays" | "minggu" | "ahad" => Weekday::Sun,
        _ => return None,
    })
}

fn parse_month(s: &str) -> Option<u32> {
    Some(match s {
        "jan" | "january" | "januari" => 1,
        "feb" | "february" | "februari" => 2,
        "mar" | "march" | "maret" => 3,
        "apr" | "april" => 4,
        "may" | "mei" => 5,
        "jun" | "june" | "juni" => 6,
        "jul" | "july" | "juli" => 7,
        "aug" | "august" | "agu" | "agustus" => 8,
        "sep" | "sept" | "september" => 9,
        "oct" | "october" | "okt" | "oktober" => 10,
        "nov" | "november" => 11,
        "dec" | "december" | "des" | "desember" => 12,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Day,
    Week,
    Month,
    Year,
}

fn parse_unit(s: &str) -> Option<Unit> {
    Some(match s {
        "day" | "days" | "hari" => Unit::Day,
        "week" | "weeks" | "minggu" | "pekan" => Unit::Week,
        "month" | "months" | "bulan" => Unit::Month,
        "year" | "years" | "tahun" => Unit::Year,
        _ => return None,
    })
}

fn add(date: NaiveDate, n: u32, unit: Unit) -> Option<NaiveDate> {
    match unit {
        Unit::Day => date.checked_add_signed(Duration::days(n.into())),
        Unit::Week => date.checked_add_signed(Duration::days(i64::from(n) * 7)),
        Unit::Month => date.checked_add_months(Months::new(n)),
        Unit::Year => date.checked_add_months(Months::new(n.checked_mul(12)?)),
    }
}

/// A small count: `3`, `two`, `dua`.
fn parse_count(s: &str) -> Option<u32> {
    let word = match s {
        "a" | "an" | "one" | "satu" => 1,
        "two" | "dua" => 2,
        "three" | "tiga" => 3,
        "four" | "empat" => 4,
        "five" | "lima" => 5,
        "six" | "enam" => 6,
        "seven" | "tujuh" => 7,
        _ => 0,
    };
    if word > 0 {
        return Some(word);
    }
    s.parse().ok().filter(|n| (1..=999).contains(n))
}

fn parse_day_number(s: &str) -> Option<u32> {
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| s.strip_suffix(suffix))
        .unwrap_or(s);
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

fn parse_ordinal(s: &str) -> Option<u32> {
    (!s.ends_with(|c: char| c.is_ascii_digit()))
        .then(|| parse_day_number(s))
        .flatten()
}

fn parse_year(s: &str) -> Option<i32> {
    (s.len() == 4).then(|| s.parse().ok())?.filter(|y| (1970..=2200).contains(y))
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    (28..=31)
        .rev()
        .find(|d| NaiveDate::from_ymd_opt(year, month, *d).is_some())
        .unwrap_or(28)
}

/// `day` of that month, or the month's last day when it is shorter.
fn clamped(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day.min(last_day_of_month(year, month)))
        .expect("a day within its month")
}

/// The first `day` strictly after `today`.
pub fn next_weekday(today: NaiveDate, day: Weekday) -> NaiveDate {
    let ahead = (7 + i64::from(day.num_days_from_monday())
        - i64::from(today.weekday().num_days_from_monday()))
        % 7;
    today + Duration::days(if ahead == 0 { 7 } else { ahead })
}

fn next_month_day(today: NaiveDate, day: u32) -> NaiveDate {
    let this = clamped(today.year(), today.month(), day);
    if this >= today {
        return this;
    }
    let next = today + Months::new(1);
    clamped(next.year(), next.month(), day)
}

fn next_year_day(today: NaiveDate, month: u32, day: u32) -> NaiveDate {
    let this = clamped(today.year(), month, day);
    if this >= today {
        this
    } else {
        clamped(today.year() + 1, month, day)
    }
}

/// `4pm`, `9:30am`, `16:00`, and `16.30` when `dotted`.
pub fn parse_time(s: &str, dotted: bool) -> Option<NaiveTime> {
    let s = s.to_ascii_lowercase();
    match s.as_str() {
        "noon" => return NaiveTime::from_hms_opt(12, 0, 0),
        "midnight" => return NaiveTime::from_hms_opt(0, 0, 0),
        _ => {}
    }
    let (body, half) = match (s.strip_suffix("am"), s.strip_suffix("pm")) {
        (Some(b), _) => (b, Some(false)),
        (_, Some(b)) => (b, Some(true)),
        _ => (s.as_str(), None),
    };
    let split = body
        .split_once(':')
        .or_else(|| dotted.then(|| body.split_once('.')).flatten());
    let (hour, minute) = match split {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        Some(_) => return None,
        None if half.is_some() => (body.parse::<u32>().ok()?, 0),
        None => return None,
    };
    let hour = match half {
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None => hour,
    };
    NaiveTime::from_hms_opt(hour, minute, 0)
}

/// `4` `pm`
fn spaced_time(hour: &str, half: &str) -> Option<NaiveTime> {
    matches!(half, "am" | "pm").then(|| parse_time(&format!("{hour}{half}"), false))?
}

/// A time at `tokens[0]`, with how many tokens it takes.
fn match_time(tokens: &[String]) -> Option<(usize, NaiveTime)> {
    let first = tokens.first()?.as_str();
    if matches!(first, "at" | "jam" | "pukul") {
        let next = tokens.get(1)?;
        // After "jam", a bare hour is a time: "jam 9".
        let bare = || {
            (first != "at")
                .then(|| next.parse::<u32>().ok())
                .flatten()
                .and_then(|h| NaiveTime::from_hms_opt(h, 0, 0))
        };
        let two = || spaced_time(next, tokens.get(2)?).map(|t| (3, t));
        return two().or_else(|| parse_time(next, first != "at").or_else(bare).map(|t| (2, t)));
    }
    if let Some(time) = tokens.get(1).and_then(|half| spaced_time(first, half)) {
        return Some((2, time));
    }
    parse_time(first, false).map(|t| (1, t))
}

fn ymd(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn once(date: NaiveDate) -> ParsedDue {
    ParsedDue {
        phrase: ymd(date),
        date,
        time: None,
        recurrence: None,
        from_completion: false,
    }
}

fn named(date: NaiveDate, phrase: &str) -> ParsedDue {
    ParsedDue {
        phrase: phrase.to_owned(),
        ..once(date)
    }
}

fn recurring(today: NaiveDate, recurrence: Recurrence) -> ParsedDue {
    let first = first_occurrence(&recurrence, today);
    ParsedDue {
        date: match &recurrence {
            // "every other friday" skips the coming one.
            Recurrence::Weekly { every: 2, days } if !days.is_empty() => first + Duration::days(7),
            _ => first,
        },
        time: None,
        phrase: recurrence_phrase(&recurrence),
        recurrence: Some(recurrence),
        from_completion: false,
    }
}

fn recurrence_phrase(r: &Recurrence) -> String {
    let every = |n: u32, unit: &str| match n {
        1 => format!("every {unit}"),
        n => format!("every {n} {unit}s"),
    };
    match r {
        Recurrence::Days(n) => every(*n, "day"),
        Recurrence::Hours(n) => every(*n, "hour"),
        Recurrence::Workdays(1) => "every weekday".to_owned(),
        Recurrence::Workdays(n) => format!("every {n} workday"),
        Recurrence::Any(picks) => {
            let picks: Vec<String> = picks.iter().map(Pick::phrase).collect();
            format!("every {}", picks.join(", "))
        }
        Recurrence::Weekly { every: n, days } if days.is_empty() => every(*n, "week"),
        Recurrence::Weekly { every: n, days } => {
            let names: Vec<&str> = days.iter().map(|d| weekday_name(*d)).collect();
            let names = names.join(", ");
            match n {
                1 => format!("every {names}"),
                2 => format!("every other {names}"),
                n => format!("every {n} weeks on {names}"),
            }
        }
        Recurrence::Monthly { every: n, day: None } => every(*n, "month"),
        Recurrence::Monthly { day: Some(31), .. } => "every last day".to_owned(),
        Recurrence::Monthly { day: Some(d), .. } => format!("every {d}{}", ordinal_suffix(*d)),
        Recurrence::Yearly {
            month: Some(m),
            day: Some(d),
        } => format!("every {} {d}", MONTH_NAMES[*m as usize - 1]),
        Recurrence::Yearly { .. } => "every year".to_owned(),
    }
}

fn ordinal_suffix(n: u32) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    }
}

fn is_workday(date: NaiveDate) -> bool {
    date.weekday().num_days_from_monday() < 5
}

fn first_occurrence(r: &Recurrence, today: NaiveDate) -> NaiveDate {
    match r {
        Recurrence::Workdays(_) if is_workday(today) => today,
        Recurrence::Any(picks) => next_pick(picks, today),
        Recurrence::Weekly { days, .. } if !days.is_empty() => (0..7)
            .map(|n| today + Duration::days(n))
            .find(|d| days.contains(&d.weekday()))
            .unwrap_or(today),
        Recurrence::Monthly { day: Some(d), .. } => next_month_day(today, *d),
        Recurrence::Yearly {
            month: Some(m),
            day: Some(d),
        } => next_year_day(today, *m, *d),
        Recurrence::Workdays(_) => next_workday(today),
        _ => today,
    }
}

fn next_workday(date: NaiveDate) -> NaiveDate {
    let mut days = (1..=3).map(|n| date + Duration::days(n));
    days.find(|d| is_workday(*d)).unwrap_or(date)
}

/// The first of the picked days on or after `from`.
fn next_pick(picks: &[Pick], from: NaiveDate) -> NaiveDate {
    // A 23rd workday may take months to come round, a day of the year up to a year.
    let mut days = from.iter_days().take(800);
    days.find(|d| picks.iter().any(|p| p.holds(*d))).unwrap_or(from)
}

/// The occurrence after `from`, and never in the past: completing a late task moves it ahead.
pub fn next_occurrence(r: &Recurrence, from: NaiveDate, today: NaiveDate) -> NaiveDate {
    let step = |date: NaiveDate| -> NaiveDate {
        match r {
            Recurrence::Days(n) => date + Duration::days(i64::from(*n)),
            Recurrence::Hours(_) => date,
            Recurrence::Workdays(n) => (0..*n).fold(date, |d, _| next_workday(d)),
            Recurrence::Any(picks) => next_pick(picks, date + Duration::days(1)),
            Recurrence::Weekly { every, days } if days.is_empty() => {
                date + Duration::days(7 * i64::from(*every))
            }
            Recurrence::Weekly { every, days } => {
                let next = (1..=7)
                    .map(|n| date + Duration::days(n))
                    .find(|d| days.contains(&d.weekday()))
                    .unwrap_or(date);
                let wrapped = next.iso_week() != date.iso_week();
                let skipped = if wrapped { i64::from(*every) - 1 } else { 0 };
                next + Duration::days(7 * skipped)
            }
            Recurrence::Monthly { every, day } => {
                let next = date + Months::new(*every);
                day.map_or(next, |d| clamped(next.year(), next.month(), d))
            }
            Recurrence::Yearly { .. } => date + Months::new(12),
        }
    };
    let mut next = step(from);
    while next <= today && next > from {
        let again = step(next);
        if again <= next {
            break;
        }
        next = again;
    }
    next
}

/// What follows "every" / "setiap" in `tokens`, with how many tokens it takes.
fn match_recurrence(tokens: &[String], today: NaiveDate) -> Option<(usize, ParsedDue)> {
    let at = |i: usize| tokens.get(i).map(String::as_str);
    let done = |n: usize, r: Recurrence| Some((n, recurring(today, r)));
    let first = at(0)?;

    match (first, at(1)) {
        ("weekday" | "weekdays" | "workday" | "workdays", _) => return done(1, Recurrence::Workdays(1)),
        ("hari", Some("kerja")) => return done(2, Recurrence::Workdays(1)),
        ("quarter", _) => return done(1, Recurrence::Monthly { every: 3, day: None }),
        ("hour", _) => return done(1, Recurrence::Hours(1)),
        (n, Some("hour" | "hours" | "jam")) if parse_count(n).is_some() => {
            return done(2, Recurrence::Hours(parse_count(n)?));
        }
        (n, Some("workday" | "workdays" | "weekday" | "weekdays"))
            if n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            return done(2, Recurrence::Workdays(parse_count(n)?));
        }
        ("weekend" | "weekends", _) => {
            let days = vec![Weekday::Sat, Weekday::Sun];
            return done(1, Recurrence::Weekly { every: 1, days });
        }
        ("last", Some("day")) => return done(2, Recurrence::Monthly { every: 1, day: Some(31) }),
        ("tanggal" | "tgl", Some(d)) => {
            let day = Some(parse_day_number(d)?);
            return done(2, Recurrence::Monthly { every: 1, day });
        }
        _ => {}
    }

    // "every other week", "every 3 days"
    let (used, every) = match first {
        "other" => (1, 2),
        s => match parse_count(s) {
            Some(n) if at(1).and_then(parse_unit).is_some() => (1, n),
            _ => (0, 1),
        },
    };
    let head = at(used)?;
    // Bare "minggu" after "setiap" is the weekday; with a count it is the unit.
    let unit = parse_unit(head).filter(|_| !(head == "minggu" && used == 0));
    if let Some(unit) = unit {
        let r = match unit {
            Unit::Day => Recurrence::Days(every),
            Unit::Week => Recurrence::Weekly { every, days: Vec::new() },
            Unit::Month => Recurrence::Monthly { every, day: None },
            Unit::Year => Recurrence::Yearly { month: None, day: None },
        };
        return done(used + 1, r);
    }

    // "every mon, wed and fri"
    let mut days = Vec::new();
    let mut n = used;
    let mut end = used;
    while let Some(token) = at(n) {
        if matches!(token, "and" | "dan" | "&") && !days.is_empty() {
            n += 1;
            continue;
        }
        let Some(day) = parse_weekday(token) else { break };
        if !days.contains(&day) {
            days.push(day);
        }
        n += 1;
        end = n;
    }
    if !days.is_empty() {
        days.sort_by_key(Weekday::num_days_from_monday);
        return done(end, Recurrence::Weekly { every, days });
    }

    // "every jan 5", "every 5 jan", "every 15th"
    if let Some((n, month, day)) = match_month_day(tokens) {
        return done(n, Recurrence::Yearly { month: Some(month), day: Some(day) });
    }
    let day = Some(parse_ordinal(first)?);
    done(1, Recurrence::Monthly { every: 1, day })
}

/// The days of "every 2, 15", "every last workday", "every 1st wed jan, 3rd thu jul":
/// tokens taken after "every", and the days. `typed` still has the commas.
fn match_picks(typed: &[&str], tokens: &[String]) -> Option<(usize, Vec<Pick>)> {
    let at = |i: usize| tokens.get(i).map(String::as_str);
    let mut picks = Vec::new();
    let mut n = 0;
    let mut needs_list = false;
    loop {
        let first = at(n)?;
        let nth = match first {
            "last" => Some(Nth::Last),
            "first" => Some(Nth::Number(1)),
            "second" => Some(Nth::Number(2)),
            "third" => Some(Nth::Number(3)),
            s => parse_ordinal(s).map(Nth::Number),
        };
        let kind = at(n + 1).and_then(|s| match s {
            "workday" | "weekday" => Some(Kind::Workday),
            "day" if nth.is_some() => Some(Kind::Day),
            s => parse_weekday(s).map(Kind::On),
        });
        if let (Some(nth), Some(kind)) = (nth, kind) {
            let month = at(n + 2).and_then(parse_month);
            n += 2 + usize::from(month.is_some());
            picks.push(Pick { nth, kind, month });
        } else if let Some((used, month, day)) = match_month_day(&tokens[n..]) {
            picks.push(Pick { nth: Nth::Number(day), kind: Kind::Day, month: Some(month) });
            n += used;
        } else {
            // A lone number says nothing: "every 2 people".
            needs_list = true;
            picks.push(Pick { nth: Nth::Number(parse_day_number(first)?), kind: Kind::Day, month: None });
            n += 1;
        }
        let and = matches!(at(n), Some("and" | "dan" | "&"));
        if and || (typed[n - 1].ends_with(',') && at(n).is_some()) {
            let after = n + usize::from(and);
            // "every 1st friday, call Budi" ends at the comma.
            if match_picks(&typed[after..], &tokens[after..]).is_some()
                || match_month_day(&tokens[after..]).is_some()
                || (needs_list && at(after).and_then(parse_day_number).is_some())
            {
                n = after;
                continue;
            }
        }
        let single = picks.len() == 1;
        // What the simpler rules say in fewer words is left to them.
        let simple = single && matches!(picks[0].kind, Kind::Day);
        return (!simple && !(single && needs_list)).then_some((n, picks));
    }
}

/// `jan 5` or `5 jan`: tokens taken, month, day.
fn match_month_day(tokens: &[String]) -> Option<(usize, u32, u32)> {
    let (a, b) = (tokens.first()?, tokens.get(1)?);
    if let (Some(month), Some(day)) = (parse_month(a), parse_day_number(b)) {
        return Some((2, month, day));
    }
    let (day, month) = (parse_day_number(a)?, parse_month(b)?);
    Some((2, month, day))
}

fn match_date(tokens: &[String], today: NaiveDate) -> Option<(usize, ParsedDue)> {
    let at = |i: usize| tokens.get(i).map(String::as_str);
    let first = at(0)?;
    let in_days = |n: i64| today + Duration::days(n);
    let monday = next_weekday(today, Weekday::Mon);
    let month_start = |months: u32| {
        let d = today + Months::new(months);
        clamped(d.year(), d.month(), 1)
    };
    let month_end = || {
        clamped(today.year(), today.month(), 31)
    };

    if let Ok(date) = NaiveDate::parse_from_str(first, "%Y-%m-%d")
        && first.len() == 10 {
            return Some((1, once(date)));
        }

    let pair = match (first, at(1)) {
        ("hari", Some("ini")) => Some(named(today, "today")),
        ("next", Some("week")) | ("minggu" | "pekan", Some("depan")) => Some(once(monday)),
        ("next", Some("month")) | ("bulan", Some("depan")) => Some(once(month_start(1))),
        ("next", Some("year")) | ("tahun", Some("depan")) => {
            NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).map(once)
        }
        ("this", Some("weekend")) | ("akhir", Some("pekan")) => {
            let saturday = if today.weekday() == Weekday::Sat {
                today
            } else {
                next_weekday(today, Weekday::Sat)
            };
            Some(once(saturday))
        }
        ("akhir", Some("bulan")) => Some(once(month_end())),
        ("next", Some(day)) => parse_weekday(day)
            .map(|d| once(monday + Duration::days(d.num_days_from_monday().into()))),
        (day, Some("depan")) => parse_weekday(day)
            .map(|d| once(monday + Duration::days(d.num_days_from_monday().into()))),
        ("every" | "setiap" | "tiap" | "ev", _) => None,
        _ => None,
    };
    if let Some(due) = pair {
        return Some((2, due));
    }
    if first == "end" && at(1) == Some("of") && at(2) == Some("month") {
        return Some((3, once(month_end())));
    }

    if matches!(first, "every" | "setiap" | "tiap" | "ev") {
        let (n, due) = match_recurrence(&tokens[1..], today)?;
        return Some((n + 1, due));
    }
    if matches!(first, "every!" | "ev!" | "setiap!") {
        let (n, due) = match_recurrence(&tokens[1..], today)?;
        return Some((n + 1, from_completion(due)));
    }
    if first == "after" {
        let unit = parse_unit(at(2)?)?;
        let every = parse_count(at(1)?)?;
        let rule = match unit {
            Unit::Day => Recurrence::Days(every),
            Unit::Week => Recurrence::Weekly { every, days: Vec::new() },
            Unit::Month => Recurrence::Monthly { every, day: None },
            Unit::Year => return None,
        };
        return Some((3, from_completion(recurring(today, rule))));
    }
    if let Some(holiday) = match_holiday(tokens, today) {
        return Some(holiday);
    }

    // "in 3 days", "dalam 2 minggu", "3 hari lagi"
    if matches!(first, "in" | "dalam") {
        let date = add(today, parse_count(at(1)?)?, parse_unit(at(2)?)?)?;
        return Some((3, once(date)));
    }
    if at(2) == Some("lagi") {
        let date = add(today, parse_count(first)?, parse_unit(at(1)?)?)?;
        return Some((3, once(date)));
    }

    if let Some((n, month, day)) = match_month_day(tokens) {
        let year = at(n).and_then(parse_year);
        let date = match year {
            Some(y) => NaiveDate::from_ymd_opt(y, month, day)?,
            None => next_year_day(today, month, day),
        };
        return Some((n + usize::from(year.is_some()), once(date)));
    }
    if matches!(first, "tanggal" | "tgl") {
        return Some((2, once(next_month_day(today, parse_day_number(at(1)?)?))));
    }

    let due = match first {
        "today" | "tod" => named(today, "today"),
        "tomorrow" | "tom" | "tmr" | "besok" => named(in_days(1), "tomorrow"),
        "yesterday" | "kemarin" => once(in_days(-1)),
        "lusa" => once(in_days(2)),
        "quarterly" => recurring(today, Recurrence::Monthly { every: 3, day: None }),
        "daily" | "everyday" | "harian" => recurring(today, Recurrence::Days(1)),
        "weekly" | "mingguan" => recurring(today, Recurrence::Weekly { every: 1, days: vec![] }),
        "monthly" | "bulanan" => recurring(today, Recurrence::Monthly { every: 1, day: None }),
        "yearly" | "tahunan" => recurring(today, Recurrence::Yearly { month: None, day: None }),
        s => match (parse_weekday(s), parse_ordinal(s)) {
            (Some(day), _) => once(next_weekday(today, day)),
            (_, Some(day)) => once(next_month_day(today, day)),
            _ => return None,
        },
    };
    Some((1, due))
}

fn from_completion(due: ParsedDue) -> ParsedDue {
    ParsedDue {
        phrase: due.phrase.replacen("every", "every!", 1),
        from_completion: true,
        ..due
    }
}

fn match_holiday(tokens: &[String], today: NaiveDate) -> Option<(usize, ParsedDue)> {
    let days: [(&[&str], u32, u32); 8] = [
        (&["new", "year", "day"], 1, 1),
        (&["new", "year's", "day"], 1, 1),
        (&["new", "year", "eve"], 12, 31),
        (&["new", "year's", "eve"], 12, 31),
        (&["valentine's", "day"], 2, 14),
        (&["valentines", "day"], 2, 14),
        (&["valentine"], 2, 14),
        (&["halloween"], 10, 31),
    ];
    days.iter()
        .find(|(name, ..)| name.len() <= tokens.len() && name.iter().zip(tokens).all(|(a, b)| a == b))
        .map(|(name, month, day)| (name.len(), once(next_year_day(today, *month, *day))))
}

/// `27/1`, `1/27` or `10/5/2026`. Where both orders make a date, the day comes first.
fn parse_slashed(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<u32> = s.split('/').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let (a, b, year) = match parts[..] {
        [a, b] => (a, b, None),
        [a, b, year] => (a, b, Some(i32::try_from(if year < 100 { 2000 + year } else { year }).ok()?)),
        _ => return None,
    };
    let (day, month) = if b > 12 { (b, a) } else { (a, b) };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    match year {
        Some(year) => NaiveDate::from_ymd_opt(year, month, day),
        None => Some(next_year_day(today, month, day)),
    }
}

fn normalize(token: &str) -> String {
    token.trim_end_matches([',', ';', '.']).to_lowercase()
}

/// What limits a repetition: when it starts, when it ends, or for how long it goes on.
struct Tail {
    first: Option<NaiveDate>,
    time: Option<NaiveTime>,
    phrase: String,
}

fn match_tail(tokens: &[String], rule: &Recurrence, today: NaiveDate) -> Option<(usize, Tail)> {
    let first = tokens.first()?.as_str();
    let (starts, ends) = (
        matches!(first, "starting" | "from" | "mulai" | "dari"),
        matches!(first, "ending" | "until" | "sampai" | "hingga"),
    );
    if first == "for" {
        let (n, unit) = (parse_count(tokens.get(1)?)?, tokens.get(2)?);
        parse_unit(unit)?;
        let tail = Tail { first: None, time: None, phrase: format!("for {n} {unit}") };
        return Some((3, tail));
    }
    if !starts && !ends {
        return None;
    }
    let skip = 1 + usize::from(tokens.get(1).is_some_and(|t| t == "on"));
    let rest = &tokens[skip..];
    if starts && let Some((n, time)) = match_time(rest) {
        let phrase = format!("starting at {}", time.format("%H:%M"));
        return Some((skip + n, Tail { first: None, time: Some(time), phrase }));
    }
    let (n, day) = match_date(rest, today).filter(|(_, due)| due.recurrence.is_none())?;
    let phrase = format!("{} {}", if starts { "starting" } else { "until" }, ymd(day.date));
    let first = starts.then(|| first_occurrence(rule, day.date));
    Some((skip + n, Tail { first, time: None, phrase }))
}

/// A date, a time or both starting at `tokens[0]`, with how many tokens it takes.
pub fn match_due(tokens: &[&str], today: NaiveDate) -> Option<(usize, ParsedDue)> {
    let typed = &tokens[..tokens.len().min(16)];
    let tokens: Vec<String> = typed.iter().map(|t| normalize(t)).collect();
    let time_phrase = |due: &mut ParsedDue, words: &[String], time: NaiveTime| {
        let typed = words.last().expect("a time has a token");
        let typed = if parse_time(typed, false).is_some() {
            typed.clone()
        } else {
            time.format("%H:%M").to_string()
        };
        due.time = Some(time);
        due.phrase = format!("{} at {typed}", due.phrase);
    };
    let picks = tokens
        .first()
        .filter(|t| matches!(t.as_str(), "every" | "ev" | "setiap" | "tiap"))
        .and_then(|_| match_picks(&typed[1..], &tokens[1..]))
        .map(|(n, picks)| (n + 1, recurring(today, Recurrence::Any(picks))));
    if let Some((n, mut due)) = picks.or_else(|| match_date(&tokens, today)) {
        let mut used = n;
        if let Some((m, time)) = match_time(&tokens[n..]) {
            time_phrase(&mut due, &tokens[n..n + m], time);
            used += m;
        }
        // "every day at 9am starting jan 3 until jan 20"
        while let Some((n, tail)) = due.recurrence.as_ref().and_then(|r| match_tail(&tokens[used..], r, today)) {
            if let Some(first) = tail.first {
                due.date = first;
            }
            due.time = due.time.or(tail.time);
            due.phrase = format!("{} {}", due.phrase, tail.phrase);
            used += n;
        }
        return Some((used, due));
    }
    let (n, time) = match_time(&tokens)?;
    // "4pm tomorrow"
    let (m, mut due) = match_date(&tokens[n..], today).unwrap_or((0, named(today, "today")));
    time_phrase(&mut due, &tokens[..n], time);
    Some((n + m, due))
}

/// A day in words or digits, as `YYYY-MM-DD`: for a deadline, which has no time and no repetition.
pub fn read_day(text: &str) -> Option<String> {
    let due = parse_due(text.trim(), chrono::Local::now().date_naive())?;
    (due.time.is_none() && due.recurrence.is_none()).then(|| due.date.format("%Y-%m-%d").to_string())
}

/// The whole of `text` as a date.
pub fn parse_due(text: &str, today: NaiveDate) -> Option<ParsedDue> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    // Only here: in a task's name, "1/2" is more often a half than a date.
    if let Some(date) = tokens.first().and_then(|t| parse_slashed(t, today)) {
        let mut due = once(date);
        if tokens.len() > 1 {
            let rest: Vec<String> = tokens[1..].iter().map(|t| normalize(t)).collect();
            let (n, time) = match_time(&rest)?;
            due.phrase = format!("{} at {}", due.phrase, time.format("%H:%M"));
            due.time = Some(time);
            return (n == rest.len()).then_some(due);
        }
        return Some(due);
    }
    let (n, due) = match_due(&tokens, today)?;
    (n == tokens.len()).then_some(due)
}

/// `45min`, `1h`, `1h30m`, or a count and a unit in two tokens: tokens taken and minutes.
pub fn match_duration(tokens: &[&str]) -> Option<(usize, u32)> {
    fn unit(s: &str) -> Option<u32> {
        match s {
            "m" | "min" | "mins" | "minute" | "minutes" | "menit" => Some(1),
            "h" | "hr" | "hrs" | "hour" | "hours" | "jam" => Some(60),
            _ => None,
        }
    }
    let first = normalize(tokens.first()?);
    if let (Ok(n), Some(u)) = (
        first.parse::<u32>(),
        tokens.get(1).and_then(|t| unit(&normalize(t))),
    ) {
        return Some((2, n * u)).filter(|(_, m)| (1..=1440).contains(m));
    }
    let mut total = 0;
    let mut rest = first.as_str();
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let n: u32 = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let letters = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        total += n.checked_mul(unit(&rest[..letters])?)?;
        rest = &rest[letters..];
    }
    (1..=1440).contains(&total).then_some((1, total))
}

pub fn duration_label(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Tuesday.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()
    }

    fn date(text: &str) -> String {
        parse_due(text, today()).map_or_else(|| "none".to_owned(), |d| ymd(d.date))
    }

    fn phrase(text: &str) -> String {
        parse_due(text, today()).map_or_else(|| "none".to_owned(), |d| d.phrase)
    }

    #[test]
    fn reads_single_dates_in_both_languages() {
        for (text, expected) in [
            ("today", "2026-12-29"),
            ("hari ini", "2026-12-29"),
            ("besok", "2026-12-30"),
            ("lusa", "2026-12-31"),
            ("tuesday", "2027-01-05"),
            ("jumat", "2027-01-01"),
            ("minggu", "2027-01-03"),
            ("minggu depan", "2027-01-04"),
            ("next week", "2027-01-04"),
            ("next friday", "2027-01-08"),
            ("senin depan", "2027-01-04"),
            ("next month", "2027-01-01"),
            ("this weekend", "2027-01-02"),
            ("akhir bulan", "2026-12-31"),
            ("in 3 days", "2027-01-01"),
            ("3 hari lagi", "2027-01-01"),
            ("dalam 2 minggu", "2027-01-12"),
            ("in 2 months", "2027-02-28"),
            ("jan 5", "2027-01-05"),
            ("5 januari", "2027-01-05"),
            ("30 dec 2028", "2028-12-30"),
            ("27th", "2027-01-27"),
            ("tanggal 30", "2026-12-30"),
            ("2027-02-03", "2027-02-03"),
        ] {
            assert_eq!(date(text), expected, "{text}");
        }
    }

    #[test]
    fn leaves_ordinary_words_and_numbers_alone() {
        for text in ["buy milk", "2", "chapter 3", "in the", "every thing", "99th", "25:00", "feb 30 2027"] {
            assert_eq!(date(text), "none", "{text}");
        }
    }

    #[test]
    fn reads_times_with_and_without_a_date() {
        for (text, expected) in [
            ("tomorrow at 4pm", "tomorrow at 4pm"),
            ("4pm tomorrow", "tomorrow at 4pm"),
            ("16:30", "today at 16:30"),
            ("besok jam 9", "tomorrow at 09:00"),
            ("senin pukul 14.30", "2027-01-04 at 14:30"),
            ("12am", "today at 12am"),
        ] {
            assert_eq!(phrase(text), expected, "{text}");
        }
        let noon = parse_due("12pm", today()).unwrap();
        assert_eq!(noon.time, NaiveTime::from_hms_opt(12, 0, 0));
    }

    #[test]
    fn reads_recurring_dates() {
        for (text, expected, first) in [
            ("daily", "every day", "2026-12-29"),
            ("setiap hari", "every day", "2026-12-29"),
            ("setiap hari kerja", "every weekday", "2026-12-29"),
            ("every 3 days", "every 3 days", "2026-12-29"),
            ("setiap 2 minggu", "every 2 weeks", "2026-12-29"),
            ("setiap minggu", "every sunday", "2027-01-03"),
            ("every other week", "every 2 weeks", "2026-12-29"),
            ("every other friday", "every other friday", "2027-01-08"),
            ("every fri, mon and wed", "every monday, wednesday, friday", "2026-12-30"),
            ("setiap senin dan kamis", "every monday, thursday", "2026-12-31"),
            ("every 15th", "every 15th", "2027-01-15"),
            ("setiap tanggal 1", "every 1st", "2027-01-01"),
            ("every last day", "every last day", "2026-12-31"),
            ("every jan 5", "every jan 5", "2027-01-05"),
            ("every weekday at 9:30am", "every weekday at 9:30am", "2026-12-29"),
            ("setiap hari jam 9 mulai jan 3", "every day at 09:00 starting 2027-01-03", "2027-01-03"),
        ] {
            assert_eq!(phrase(text), expected, "{text}");
            assert_eq!(date(text), first, "{text}");
        }
    }

    #[test]
    fn canonical_phrases_read_back_the_same() {
        for text in [
            "every other friday", "setiap senin dan kamis", "every last day", "setiap tanggal 21",
            "every 3 months", "every year", "besok jam 9", "every 5 jan",
        ] {
            let due = parse_due(text, today()).unwrap();
            assert_eq!(parse_due(&due.phrase, today()).unwrap(), due, "{text}");
        }
    }

    #[test]
    fn next_occurrence_moves_past_today() {
        let next = |text: &str, from: &str| {
            let r = parse_due(text, today()).unwrap().recurrence.unwrap();
            ymd(next_occurrence(&r, from.parse().unwrap(), today()))
        };
        assert_eq!(next("every day", "2026-12-29"), "2026-12-30");
        assert_eq!(next("every day", "2026-12-01"), "2026-12-30");
        assert_eq!(next("every weekday", "2027-01-01"), "2027-01-04");
        assert_eq!(next("every mon, wed", "2026-12-30"), "2027-01-04");
        assert_eq!(next("every other friday", "2027-01-01"), "2027-01-15");
        assert_eq!(next("every last day", "2027-01-31"), "2027-02-28");
        assert_eq!(next("every year", "2026-12-29"), "2027-12-29");
    }

    #[test]
    fn reads_the_repetitions_todoist_documents() {
        for (typed, expected, first) in [
            ("every! 2 months", "every! 2 months", "2026-12-29"),
            ("after 10 days", "every! 10 days", "2026-12-29"),
            ("quarterly", "every 3 months", "2026-12-29"),
            ("everyday until aug 3", "every day until 2027-08-03", "2026-12-29"),
            ("everyday from 10 May until 20 May", "every day starting 2027-05-10 until 2027-05-20", "2027-05-10"),
            ("everyday for 3 weeks", "every day for 3 weeks", "2026-12-29"),
            ("every 12 hours starting at 9pm", "every 12 hours starting at 21:00", "2026-12-29"),
            ("ev 2, 15, 27", "every 2, 15, 27", "2027-01-02"),
            ("every 14 jan, 14 apr, 15 jun", "every 14 jan, 14 apr, 15 jun", "2027-01-14"),
            ("every last workday at 3pm", "every last workday at 3pm", "2026-12-31"),
            ("every 15th workday, first workday, last workday", "every 15th workday, 1st workday, last workday", "2026-12-31"),
            ("every 1st wed jan, 3rd thu jul", "every 1st wed jan, 3rd thu jul", "2027-01-06"),
            ("every 3rd friday", "every 3rd fri", "2027-01-15"),
            ("every 3 workday", "every 3 workday", "2026-12-29"),
            ("every other fri", "every other friday", "2027-01-08"),
        ] {
            let due = parse_due(typed, today()).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!((due.phrase.as_str(), ymd(due.date).as_str()), (expected, first), "{typed}");
            let again = parse_due(&due.phrase, today()).unwrap_or_else(|| panic!("{}", due.phrase));
            assert_eq!(again.recurrence, due.recurrence, "{typed}");
        }
        assert_eq!(parse_due("tomorrow at 4 PM", today()).unwrap().phrase, "tomorrow at 16:00");
        assert_eq!(date("27/1"), "2027-01-27");
        assert_eq!(date("10/5/2022"), "2022-05-10");
        let words = |s: &'static str| s.split(' ').collect::<Vec<_>>();
        assert_eq!(match_due(&words("1/2 cup of sugar"), today()), None);
        assert_eq!(match_due(&words("every 2 people"), today()), None);
        assert_eq!(match_due(&words("every 1st friday, 3 people meet"), today()).unwrap().0, 3);
    }

    #[test]
    fn reads_durations() {
        let minutes = |s: &str| match_duration(&s.split(' ').collect::<Vec<_>>());
        assert_eq!(minutes("45min"), Some((1, 45)));
        assert_eq!(minutes("1h30m"), Some((1, 90)));
        assert_eq!(minutes("2 hours"), Some((2, 120)));
        assert_eq!(minutes("30 menit"), Some((2, 30)));
        assert_eq!(minutes("45"), None);
        assert_eq!(minutes("lunch"), None);
        assert_eq!(duration_label(90), "1h 30m");
    }
}
