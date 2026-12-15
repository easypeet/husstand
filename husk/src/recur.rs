//! Gjentakelser: et lite utvalg av RRULE, pluss «teller fra siste fullføring».

use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: u32,
    /// (ordinal, ukedag). Ordinal 0 = alle, 1 = første, -1 = siste.
    pub byday: Vec<(i8, Weekday)>,
    pub bymonthday: Vec<i32>,
    pub bymonth: Vec<u32>,
}

const CODES: [(&str, Weekday); 7] = [
    ("MO", Weekday::Mon),
    ("TU", Weekday::Tue),
    ("WE", Weekday::Wed),
    ("TH", Weekday::Thu),
    ("FR", Weekday::Fri),
    ("SA", Weekday::Sat),
    ("SU", Weekday::Sun),
];

pub const DAYS: [&str; 7] = [
    "mandag", "tirsdag", "onsdag", "torsdag", "fredag", "lørdag", "søndag",
];
pub const MONTHS: [&str; 12] = [
    "januar", "februar", "mars", "april", "mai", "juni", "juli", "august", "september", "oktober",
    "november", "desember",
];

pub fn last_day(y: i32, m: u32) -> NaiveDate {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1).unwrap() - Duration::days(1)
}

pub fn first_day(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap()
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

impl Rule {
    pub fn new(freq: Freq, interval: u32) -> Self {
        Rule { freq, interval: interval.max(1), byday: vec![], bymonthday: vec![], bymonth: vec![] }
    }

    pub fn parse(s: &str) -> Result<Rule, String> {
        let s = s.trim().trim_start_matches("RRULE:");
        let mut freq = None;
        let mut r = Rule::new(Freq::Daily, 1);
        for part in s.split(';').filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').ok_or("ugyldig gjentakelse")?;
            match k.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match v.to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        "YEARLY" => Freq::Yearly,
                        _ => return Err(format!("FREQ={v} støttes ikke")),
                    })
                }
                "INTERVAL" => {
                    r.interval = v.parse().map_err(|_| "ugyldig INTERVAL")?;
                    if r.interval == 0 || r.interval > 1000 {
                        return Err("INTERVAL må være mellom 1 og 1000".into());
                    }
                }
                "BYDAY" => {
                    for d in v.split(',') {
                        let d = d.trim().to_ascii_uppercase();
                        if !d.is_ascii() || d.len() < 2 {
                            return Err("ugyldig BYDAY".into());
                        }
                        let (n, code) = d.split_at(d.len() - 2);
                        let wd = CODES.iter().find(|c| c.0 == code).ok_or("ugyldig BYDAY")?.1;
                        let n: i8 = if n.is_empty() { 0 } else { n.parse().map_err(|_| "ugyldig BYDAY")? };
                        if !(-5..=5).contains(&n) {
                            return Err("ugyldig BYDAY".into());
                        }
                        r.byday.push((n, wd));
                    }
                }
                "BYMONTHDAY" => {
                    for d in v.split(',') {
                        let d: i32 = d.trim().parse().map_err(|_| "ugyldig BYMONTHDAY")?;
                        if d == 0 || !(-31..=31).contains(&d) {
                            return Err("ugyldig BYMONTHDAY".into());
                        }
                        r.bymonthday.push(d);
                    }
                }
                "BYMONTH" => {
                    for m in v.split(',') {
                        let m: u32 = m.trim().parse().map_err(|_| "ugyldig BYMONTH")?;
                        if !(1..=12).contains(&m) {
                            return Err("ugyldig BYMONTH".into());
                        }
                        r.bymonth.push(m);
                    }
                }
                "WKST" => {}
                other => return Err(format!("{other} støttes ikke")),
            }
        }
        r.freq = freq.ok_or("FREQ mangler")?;
        Ok(r)
    }

    pub fn to_rrule(&self) -> String {
        let mut s = format!(
            "FREQ={}",
            match self.freq {
                Freq::Daily => "DAILY",
                Freq::Weekly => "WEEKLY",
                Freq::Monthly => "MONTHLY",
                Freq::Yearly => "YEARLY",
            }
        );
        if self.interval > 1 {
            s += &format!(";INTERVAL={}", self.interval);
        }
        if !self.bymonth.is_empty() {
            s += &format!(";BYMONTH={}", join(&self.bymonth));
        }
        if !self.bymonthday.is_empty() {
            s += &format!(";BYMONTHDAY={}", join(&self.bymonthday));
        }
        if !self.byday.is_empty() {
            let v: Vec<String> = self
                .byday
                .iter()
                .map(|(n, d)| {
                    let c = CODES.iter().find(|c| c.1 == *d).unwrap().0;
                    if *n == 0 { c.to_string() } else { format!("{n}{c}") }
                })
                .collect();
            s += &format!(";BYDAY={}", v.join(","));
        }
        s
    }

    /// Låser dag og måned til fristen, så «den 31.» ikke glir til den 28. etter februar.
    pub fn anchored(mut self, due: NaiveDate) -> Self {
        match self.freq {
            Freq::Daily => {}
            Freq::Weekly => {
                if self.byday.is_empty() {
                    self.byday.push((0, due.weekday()));
                }
            }
            Freq::Monthly | Freq::Yearly => {
                if self.freq == Freq::Yearly && self.bymonth.is_empty() {
                    self.bymonth.push(due.month());
                }
                if self.bymonthday.is_empty() && self.byday.is_empty() {
                    self.bymonthday.push(due.day() as i32);
                }
            }
        }
        self
    }

    fn day_matches(&self, d: NaiveDate, anchor: NaiveDate) -> bool {
        let last = last_day(d.year(), d.month()).day() as i32;
        let day = d.day() as i32;
        if !self.byday.is_empty() {
            return self.byday.iter().any(|(n, wd)| {
                *wd == d.weekday()
                    && match *n {
                        0 => true,
                        n if n > 0 => (day - 1) / 7 + 1 == n as i32,
                        n => (last - day) / 7 + 1 == -(n as i32),
                    }
            });
        }
        let own = [anchor.day() as i32];
        let days: &[i32] = if self.bymonthday.is_empty() { &own } else { &self.bymonthday };
        days.iter().any(|&n| if n > 0 { day == n.min(last) } else { day == (last + n + 1).max(1) })
    }

    pub fn matches(&self, d: NaiveDate, anchor: NaiveDate) -> bool {
        let iv = self.interval as i64;
        if !self.bymonth.is_empty() && !self.bymonth.contains(&d.month()) {
            return false;
        }
        match self.freq {
            Freq::Daily => (d - anchor).num_days().rem_euclid(iv) == 0,
            Freq::Weekly => {
                let w = (monday(d) - monday(anchor)).num_days() / 7;
                w.rem_euclid(iv) == 0
                    && if self.byday.is_empty() {
                        d.weekday() == anchor.weekday()
                    } else {
                        self.byday.iter().any(|b| b.1 == d.weekday())
                    }
            }
            Freq::Monthly => {
                let m = (d.year() as i64 * 12 + d.month() as i64)
                    - (anchor.year() as i64 * 12 + anchor.month() as i64);
                m.rem_euclid(iv) == 0 && self.day_matches(d, anchor)
            }
            Freq::Yearly => {
                ((d.year() - anchor.year()) as i64).rem_euclid(iv) == 0
                    && (!self.bymonth.is_empty() || d.month() == anchor.month())
                    && self.day_matches(d, anchor)
            }
        }
    }

    /// Første treff strengt etter `after`.
    pub fn next_after(&self, anchor: NaiveDate, after: NaiveDate) -> Option<NaiveDate> {
        let max = 366 * (self.interval as i64 + 8).min(60);
        (1..=max).map(|i| after + Duration::days(i)).find(|d| self.matches(*d, anchor))
    }

    pub fn add_to(&self, d: NaiveDate) -> NaiveDate {
        match self.freq {
            Freq::Daily => d + Duration::days(self.interval as i64),
            Freq::Weekly => d + Duration::days(7 * self.interval as i64),
            Freq::Monthly => d.checked_add_months(Months::new(self.interval)).unwrap_or(d),
            Freq::Yearly => d.checked_add_months(Months::new(12 * self.interval)).unwrap_or(d),
        }
    }

    pub fn describe(&self, after_completion: bool, whole_month: bool) -> String {
        let n = self.interval;
        if after_completion {
            let (one, many) = match self.freq {
                Freq::Daily => ("dag", "dager"),
                Freq::Weekly => ("uke", "uker"),
                Freq::Monthly => ("måned", "måneder"),
                Freq::Yearly => ("år", "år"),
            };
            return format!("{n} {} etter sist", if n == 1 { one } else { many });
        }
        let days: Vec<&str> =
            self.byday.iter().map(|(_, d)| DAYS[d.num_days_from_monday() as usize]).collect();
        let month = || list(&self.bymonth.iter().map(|m| MONTHS[*m as usize - 1]).collect::<Vec<_>>());
        let day_part = || -> String {
            if let Some((o, d)) = self.byday.first().filter(|b| b.0 != 0) {
                let o = match o {
                    -1 => "siste",
                    1 => "første",
                    2 => "andre",
                    3 => "tredje",
                    4 => "fjerde",
                    _ => "femte",
                };
                return format!("{o} {}", DAYS[d.num_days_from_monday() as usize]);
            }
            match self.bymonthday.first() {
                Some(-1) => "siste dag".into(),
                Some(d) if *d > 0 => format!("den {d}."),
                _ => String::new(),
            }
        };
        match self.freq {
            Freq::Daily if n == 1 => "Hver dag".into(),
            Freq::Daily => format!("Hver {n}. dag"),
            Freq::Weekly => {
                let d = list(&days);
                match (n, d.is_empty()) {
                    (1, true) => "Hver uke".into(),
                    (1, false) => format!("Hver {d}"),
                    (2, true) => "Annenhver uke".into(),
                    (2, false) => format!("Annenhver {d}"),
                    (_, true) => format!("Hver {n}. uke"),
                    (_, false) => format!("Hver {n}. uke · {d}"),
                }
            }
            Freq::Monthly => {
                let base = match n {
                    1 => "Hver måned".into(),
                    2 => "Annenhver måned".into(),
                    _ => format!("Hver {n}. måned"),
                };
                let d = day_part();
                if whole_month || d.is_empty() { base } else { format!("{base} · {d}") }
            }
            Freq::Yearly => {
                let base = match n {
                    1 => "Hvert år".into(),
                    2 => "Annethvert år".into(),
                    _ => format!("Hvert {n}. år"),
                };
                if self.bymonth.is_empty() {
                    base
                } else if whole_month {
                    format!("{base} i {}", month())
                } else if self.byday.is_empty() {
                    match self.bymonthday.first() {
                        Some(d) if *d > 0 => format!("{base} · {d}. {}", month()),
                        _ => format!("{base} · siste dag i {}", month()),
                    }
                } else {
                    format!("{base} · {} i {}", day_part(), month())
                }
            }
        }
    }
}

fn join<T: ToString>(v: &[T]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

pub fn list(v: &[&str]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].into(),
        n => format!("{} og {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// Dekker vinduet hele kalendermåneder?
pub fn is_month_window(start: Option<NaiveDate>, due: NaiveDate) -> bool {
    matches!(start, Some(s) if s.day() == 1 && s < due && due == last_day(due.year(), due.month()))
}

/// Beskrivelse som også dekker vinduer over flere måneder: «Hvert år · april–mai».
pub fn describe_window(r: &Rule, after: bool, start: Option<NaiveDate>, due: Option<NaiveDate>) -> String {
    if let (Some(s), Some(d)) = (start, due) {
        if is_month_window(start, d) {
            let text = r.describe(after, true);
            if !after && r.freq == Freq::Yearly && s.month() != d.month() {
                let base = text.split(" i ").next().unwrap_or("");
                return format!("{base} · {}–{}", MONTHS[s.month0() as usize], MONTHS[d.month0() as usize]);
            }
            return text;
        }
    }
    r.describe(after, false)
}

/// Regner ut neste vindu (synlig fra, frist) når en oppgave er gjort `done`.
pub fn advance(
    rule: &Rule,
    after_completion: bool,
    start: Option<NaiveDate>,
    due: NaiveDate,
    done: NaiveDate,
) -> Option<(Option<NaiveDate>, NaiveDate)> {
    let next = if after_completion {
        rule.add_to(done)
    } else {
        // Gjort for sent: hopp til neste gang som ligger i framtiden.
        rule.next_after(due, due.max(done))?
    };
    let new_start = start.map(|s| {
        if is_month_window(start, due) && is_month_window(Some(first_day(next)), next) {
            let span = (due.year() * 12 + due.month() as i32) - (s.year() * 12 + s.month() as i32);
            first_day(next) - Months::new(span.max(0) as u32)
        } else {
            next - (due - s)
        }
    });
    Some((new_start, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn next(rule: &str, due: &str, done: &str) -> String {
        let due = d(due);
        let r = Rule::parse(rule).unwrap().anchored(due);
        advance(&r, false, None, due, d(done)).unwrap().1.to_string()
    }

    #[test]
    fn ukentlig() {
        assert_eq!(next("FREQ=WEEKLY", "2026-12-09", "2026-12-09"), "2026-12-16");
        assert_eq!(next("FREQ=WEEKLY", "2026-12-09", "2026-12-08"), "2026-12-16"); // gjort tidlig
        assert_eq!(next("FREQ=WEEKLY", "2026-12-09", "2026-12-25"), "2026-12-30"); // gjort sent
        assert_eq!(next("FREQ=WEEKLY;INTERVAL=2", "2026-12-11", "2026-12-12"), "2026-12-25");
        assert_eq!(next("FREQ=WEEKLY;BYDAY=MO,TH", "2026-12-14", "2026-12-14"), "2026-12-17");
    }

    #[test]
    fn manedsslutt_glir_ikke() {
        let r = Rule::parse("FREQ=MONTHLY").unwrap().anchored(d("2027-01-31"));
        let mut due = d("2027-01-31");
        let mut seen = vec![];
        for _ in 0..4 {
            due = advance(&r, false, None, due, due).unwrap().1;
            seen.push(due.to_string());
        }
        assert_eq!(seen, ["2027-02-28", "2027-03-31", "2027-04-30", "2027-05-31"]);
    }

    #[test]
    fn arlig_og_skuddar() {
        assert_eq!(next("FREQ=YEARLY", "2028-02-29", "2028-02-29"), "2029-02-28");
        assert_eq!(next("FREQ=YEARLY", "2026-12-01", "2027-01-15"), "2027-12-01");
        assert_eq!(next("FREQ=YEARLY;INTERVAL=2", "2026-06-01", "2026-06-01"), "2028-06-01");
    }

    #[test]
    fn siste_sondag() {
        assert_eq!(next("FREQ=MONTHLY;BYDAY=-1SU", "2026-12-27", "2026-12-27"), "2027-01-31");
        assert_eq!(next("FREQ=MONTHLY;BYDAY=1MO", "2026-12-07", "2026-12-07"), "2027-01-04");
    }

    #[test]
    fn manedsvindu_flyttes_som_hel_maned() {
        let r = Rule::parse("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=-1").unwrap();
        let (s, e) = advance(&r, false, Some(d("2027-02-01")), d("2027-02-28"), d("2027-02-10")).unwrap();
        assert_eq!((s.unwrap(), e), (d("2028-02-01"), d("2028-02-29")));
        // Vinter: desember til februar
        let (s, e) = advance(&r, false, Some(d("2026-12-01")), d("2027-02-28"), d("2027-01-10")).unwrap();
        assert_eq!((s.unwrap(), e), (d("2027-12-01"), d("2028-02-29")));
    }

    #[test]
    fn teller_fra_fullforing() {
        let r = Rule::parse("FREQ=DAILY;INTERVAL=7").unwrap();
        let (_, e) = advance(&r, true, None, d("2026-12-01"), d("2026-12-15")).unwrap();
        assert_eq!(e, d("2026-12-22"));
        let m = Rule::parse("FREQ=MONTHLY;INTERVAL=3").unwrap();
        assert_eq!(m.add_to(d("2026-11-30")), d("2027-02-28"));
    }

    #[test]
    fn avviser_ugyldig() {
        for s in ["", "FREQ=HOURLY", "FREQ=DAILY;INTERVAL=0", "FREQ=WEEKLY;BYDAY=XX", "FREQ=WEEKLY;BYDAY=ø", "COUNT=3", "tull"] {
            assert!(Rule::parse(s).is_err(), "{s}");
        }
    }
}
