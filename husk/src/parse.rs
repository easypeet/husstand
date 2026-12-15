//! Tolker korte norske setninger: «tannlegen 3. mars kl 14», «vanne plantene hver onsdag».

use crate::recur::{first_day, last_day, Freq, Rule, DAYS, MONTHS};
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveTime, Weekday};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub start: Option<NaiveDate>,
    pub due: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub rrule: Option<String>,
    pub after_completion: bool,
    pub event: bool,
    /// Indeks i listenavnene som ble sendt inn.
    pub list: Option<usize>,
}

struct Tok<'a> {
    orig: &'a str,
    low: String,
    used: bool,
}

struct P<'a> {
    t: Vec<Tok<'a>>,
    today: NaiveDate,
}

const EVENT_WORDS: [&str; 22] = [
    "tannlege", "lege", "frisør", "møte", "avtale", "bursdag", "besøk", "konsert", "time hos", "fysio",
    "kino", "middag hos", "middag med", "foreldremøte", "trening", "kamp", "fest", "bryllup", "konfirmasjon",
    "eu-kontroll", "veterinær", "flyet",
];

fn small(w: &str) -> Option<u32> {
    let w = w.trim_end_matches('.');
    if let Ok(n) = w.parse::<u32>() {
        return Some(n);
    }
    const N: [&str; 13] = [
        "null", "en", "to", "tre", "fire", "fem", "seks", "sju", "åtte", "ni", "ti", "elleve", "tolv",
    ];
    match w {
        "ei" | "et" | "ett" | "én" | "éi" => Some(1),
        "syv" => Some(7),
        "fjorten" => Some(14),
        "tretti" => Some(30),
        _ => N.iter().position(|x| *x == w).map(|i| i as u32),
    }
}

fn ordinal(w: &str) -> Option<u32> {
    const A: [&str; 20] = [
        "", "første", "andre", "tredje", "fjerde", "femte", "sjette", "sjuende", "åttende", "niende",
        "tiende", "ellevte", "tolvte", "trettende", "fjortende", "femtende", "sekstende", "syttende",
        "attende", "nittende",
    ];
    match w {
        "" => None,
        "annen" | "annet" | "annan" | "anna" => Some(2),
        "syvende" => Some(7),
        "tjuende" | "tyvende" => Some(20),
        "trettiende" => Some(30),
        "trettiførste" | "enogtredevte" => Some(31),
        _ => {
            if let Some(n) = w.strip_suffix('.').and_then(|x| x.parse().ok()) {
                return Some(n);
            }
            if let Some(i) = A.iter().position(|x| *x == w) {
                return Some(i as u32);
            }
            let rest = w.strip_prefix("tjue").or_else(|| w.strip_prefix("tyve"))?;
            A.iter().position(|x| !x.is_empty() && *x == rest).filter(|i| *i < 10).map(|i| 20 + i as u32)
        }
    }
}

fn month(w: &str) -> Option<u32> {
    let w = w.trim_end_matches('.');
    MONTHS
        .iter()
        .position(|m| *m == w || (w.len() == 3 && m.len() > 4 && m.starts_with(w) && w != "jul" && w != "jun"))
        .map(|i| i as u32 + 1)
}

fn weekday(w: &str) -> Option<Weekday> {
    let w = w.strip_suffix("er").filter(|x| x.ends_with("dag")).unwrap_or(w);
    let i = DAYS.iter().position(|d| *d == w)?;
    Weekday::try_from(i as u8).ok()
}

fn unit(w: &str) -> Option<Freq> {
    Some(match w {
        "dag" | "dager" | "dagers" | "døgn" => Freq::Daily,
        "uke" | "uker" | "ukers" | "veke" | "veker" => Freq::Weekly,
        "måned" | "måneder" | "måneders" | "månad" => Freq::Monthly,
        "år" | "års" => Freq::Yearly,
        _ => return None,
    })
}

/// (startmåned, sluttmåned)
fn season(w: &str) -> Option<(u32, u32)> {
    Some(match w {
        "vår" | "våren" => (4, 5),
        "sommer" | "sommeren" => (6, 8),
        "høst" | "høsten" => (9, 11),
        "vinter" | "vinteren" => (12, 2),
        _ => return None,
    })
}

impl<'a> P<'a> {
    fn w(&self, i: usize) -> &str {
        match self.t.get(i) {
            Some(t) if !t.used => &t.low,
            _ => "",
        }
    }
    fn eat(&mut self, from: usize, to: usize) {
        for t in &mut self.t[from..to] {
            t.used = true;
        }
    }
    /// Tar med et foregående småord («på», «den», «til» …).
    fn eat_prep(&mut self, mut from: usize, to: usize, words: &[&str]) {
        while from > 0 && words.contains(&self.w(from - 1)) {
            from -= 1;
        }
        self.eat(from, to);
    }
    fn next_weekday(&self, wd: Weekday, include_today: bool) -> NaiveDate {
        let ahead = (7 + wd.num_days_from_monday() as i64 - self.today.weekday().num_days_from_monday() as i64) % 7;
        self.today + Duration::days(if ahead == 0 && !include_today { 7 } else { ahead })
    }
    fn month_window(&self, m: u32, year: Option<i32>) -> (NaiveDate, NaiveDate) {
        let y = year.unwrap_or(if m < self.today.month() { self.today.year() + 1 } else { self.today.year() });
        let last = last_day(y, m);
        (first_day(last), last)
    }
    fn season_window(&self, s: (u32, u32)) -> (NaiveDate, NaiveDate) {
        let mut y = self.today.year();
        let wraps = s.1 < s.0;
        if !wraps && s.1 < self.today.month() {
            y += 1;
        }
        let end = last_day(if wraps { y + 1 } else { y }, s.1);
        (NaiveDate::from_ymd_opt(y, s.0, 1).unwrap(), end)
    }
}

pub struct Recur {
    rule: Rule,
    after: bool,
}

const AFTER: [&str; 12] = [
    "forrige", "siste", "sist", "fullføring", "fullført", "gjort", "gang", "at", "utført", "sista", "førre", "utføring",
];

fn recurrence(p: &mut P) -> Option<Recur> {
    let mut found: Option<Recur> = None;
    for i in 0..p.t.len() {
        let w = p.w(i).to_string();
        let simple = match w.as_str() {
            "daglig" => Some(Freq::Daily),
            "ukentlig" => Some(Freq::Weekly),
            "månedlig" => Some(Freq::Monthly),
            "årlig" => Some(Freq::Yearly),
            _ => None,
        };
        if let Some(f) = simple {
            p.eat(i, i + 1);
            found = Some(Recur { rule: Rule::new(f, 1), after: false });
            break;
        }
        // «7 dager etter forrige vanning»
        if let (Some(n), Some(u)) = (small(&w), unit(p.w(i + 1))) {
            if p.w(i + 2) == "etter" && AFTER.contains(&p.w(i + 3)) {
                let end = p.t.len();
                p.eat(i, end);
                return Some(Recur { rule: Rule::new(u, n.clamp(1, 1000)), after: true });
            }
        }
        let every_other = matches!(w.as_str(), "annenhver" | "annethvert" | "annahver" | "annankvar");
        if !every_other && !matches!(w.as_str(), "hver" | "hvert" | "kvar" | "kvart") {
            continue;
        }
        let mut j = i + 1;
        let mut n = if every_other { 2 } else { 1 };
        let mut ord: Option<i8> = None;
        if !every_other {
            let a = p.w(j).to_string();
            let next_ok = unit(p.w(j + 1)).is_some() || weekday(p.w(j + 1)).is_some();
            if a == "siste" && weekday(p.w(j + 1)).is_some() {
                ord = Some(-1);
                j += 1;
            } else if let Some(k) = ordinal(&a).or_else(|| small(&a)).filter(|_| next_ok) {
                let monthly = weekday(p.w(j + 1)).is_some()
                    && p.w(j + 2) == "i"
                    && matches!(p.w(j + 3), "måneden" | "måned" | "månaden");
                if monthly {
                    ord = Some(k.min(5) as i8);
                } else {
                    n = k.clamp(1, 1000);
                }
                j += 1;
            }
        }
        let u = p.w(j).to_string();
        let mut rule;
        if let Some(wd) = weekday(&u) {
            j += 1;
            if let Some(o) = ord {
                rule = Rule::new(Freq::Monthly, 1);
                rule.byday.push((o, wd));
                if p.w(j) == "i" && matches!(p.w(j + 1), "måneden" | "måned" | "månaden") {
                    j += 2;
                }
            } else {
                rule = Rule::new(Freq::Weekly, n);
                rule.byday.push((0, wd));
                loop {
                    let k = if p.w(j) == "og" { j + 1 } else { j };
                    match weekday(p.w(k)) {
                        Some(d) => {
                            rule.byday.push((0, d));
                            j = k + 1;
                        }
                        None => break,
                    }
                }
                rule.byday.sort_by_key(|b| b.1.num_days_from_monday());
                rule.byday.dedup();
            }
        } else if let Some(f) = unit(&u) {
            rule = Rule::new(f, n);
            j += 1;
            if f == Freq::Monthly && p.w(j) == "den" {
                if let Some(d) = ordinal(p.w(j + 1)).filter(|d| (1..=31).contains(d)) {
                    rule.bymonthday.push(d as i32);
                    j += 2;
                }
            }
        } else if matches!(u.as_str(), "helg" | "helga") {
            rule = Rule::new(Freq::Weekly, n);
            rule.byday.push((0, Weekday::Sat));
            j += 1;
        } else if matches!(u.as_str(), "kveld" | "morgen" | "natt" | "ettermiddag") {
            rule = Rule::new(Freq::Daily, n);
            // «kveld» blir stående, slik at betydningen ikke forsvinner fra tittelen
        } else if let Some(m) = month(&u) {
            rule = Rule::new(Freq::Yearly, n);
            rule.bymonth.push(m);
            rule.bymonthday.push(-1);
            j += 1;
        } else if let Some(s) = season(&u) {
            rule = Rule::new(Freq::Yearly, n);
            rule.bymonth.push(s.1);
            rule.bymonthday.push(-1);
            j += 1;
        } else {
            continue;
        }
        let mut after = false;
        if p.w(j) == "etter" && AFTER.contains(&p.w(j + 1)) {
            after = true;
            j = p.t.len();
        }
        p.eat(i, j);
        found = Some(Recur { rule, after });
        break;
    }
    found
}

/// Tolker 3.3., 3/3 og 3.3.2027.
fn numeric_date(w: &str, today: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<&str> = w.trim_end_matches('.').split(['.', '/']).collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|x| x.is_empty() || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (d, m) = (parts[0].parse().ok()?, parts[1].parse().ok()?);
    match parts.get(2) {
        Some(y) => {
            let y: i32 = y.parse().ok()?;
            NaiveDate::from_ymd_opt(if y < 100 { 2000 + y } else { y }, m, d)
        }
        None => upcoming(d, m, today),
    }
}

fn upcoming(d: u32, m: u32, today: NaiveDate) -> Option<NaiveDate> {
    (0..9).filter_map(|k| NaiveDate::from_ymd_opt(today.year() + k, m, d)).find(|x| *x >= today)
}

const PREP: [&str; 9] = ["på", "til", "innen", "den", "før", "fra", "nå", "førstkommende", "i"];

type When = (Option<NaiveDate>, NaiveDate);

fn date(p: &mut P) -> Option<(When, bool)> {
    let today = p.today;
    for i in 0..p.t.len() {
        let w = p.w(i).to_string();
        let a = p.w(i + 1).to_string();
        let b = p.w(i + 2).to_string();
        if w.is_empty() {
            continue;
        }
        if w == "i" {
            let hit = match a.as_str() {
                "dag" | "kveld" | "ettermiddag" | "formiddag" => Some(0),
                "morgen" | "morgon" => Some(1),
                "overmorgen" => Some(2),
                _ => None,
            };
            if let Some(n) = hit {
                let tail = matches!(b.as_str(), "tidlig" | "kveld" | "formiddag" | "ettermiddag" | "morgen") as usize;
                p.eat_prep(i, i + 2 + tail, &["til", "innen"]);
                return Some(((None, today + Duration::days(n)), false));
            }
            if let Some(m) = month(&a) {
                let y = b.parse::<i32>().ok().filter(|y| (2000..2200).contains(y));
                let (s, e) = p.month_window(m, y);
                p.eat(i, i + 2 + y.is_some() as usize);
                return Some(((Some(s), e), true));
            }
            if matches!(a.as_str(), "helga" | "helgen") {
                let e = p.next_weekday(Weekday::Sun, true);
                p.eat(i, i + 2);
                return Some(((Some((e - Duration::days(1)).max(today)), e), false));
            }
            if let Some(s) = season(&a) {
                let (s, e) = p.season_window(s);
                p.eat(i, i + 2);
                return Some(((Some(s), e), true));
            }
        }
        if matches!(w.as_str(), "til" | "på" | "om") {
            if let Some(s) = season(&a) {
                let (s, e) = p.season_window(s);
                p.eat(i, i + 2);
                return Some(((Some(s), e), true));
            }
            if matches!(a.as_str(), "helga" | "helgen") {
                let e = p.next_weekday(Weekday::Sun, true);
                p.eat(i, i + 2);
                return Some(((Some((e - Duration::days(1)).max(today)), e), false));
            }
        }
        if w == "om" {
            if let (Some(n), Some(u)) = (small(&a), unit(&b)) {
                p.eat(i, i + 3);
                return Some(((None, Rule::new(u, n.clamp(1, 1000)).add_to(today)), false));
            }
        }
        let this = matches!(w.as_str(), "denne" | "hele");
        if this || w == "neste" {
            let k = !this as i64;
            let hit = match a.as_str() {
                "uke" | "uka" | "uken" => {
                    let sun = p.next_weekday(Weekday::Sun, true) + Duration::days(7 * k);
                    Some(((Some((sun - Duration::days(6)).max(today)), sun), false))
                }
                "måned" | "måneden" => {
                    let f = first_day(today) + Months::new(k as u32);
                    Some(((Some(f), last_day(f.year(), f.month())), true))
                }
                "helg" | "helga" | "helgen" => {
                    let e = p.next_weekday(Weekday::Sun, true) + Duration::days(7 * k);
                    Some(((Some((e - Duration::days(1)).max(today)), e), false))
                }
                x => weekday(x).map(|wd| {
                    let d = if this {
                        p.next_weekday(wd, true)
                    } else {
                        // «neste fredag» = fredag i neste kalenderuke
                        p.next_weekday(Weekday::Sun, true)
                            + Duration::days(1 + wd.num_days_from_monday() as i64)
                    };
                    ((None, d), false)
                }),
            };
            if let Some(h) = hit {
                p.eat_prep(i, i + 2, &["i", "på", "til", "innen"]);
                return Some(h);
            }
        }
        // «3. mars», «tredje mars 2027»
        if let Some(m) = month(&a) {
            if let Some(d) = ordinal(&w).or_else(|| small(&w)) {
                let y = b.parse::<i32>().ok().filter(|y| (2000..2200).contains(y));
                let date = match y {
                    Some(y) => NaiveDate::from_ymd_opt(y, m, d),
                    None => upcoming(d, m, today),
                };
                if let Some(date) = date {
                    let mut from = i;
                    // «onsdag 3. mars», «onsdag den 3. mars»
                    if from > 0 && p.w(from - 1) == "den" {
                        from -= 1;
                    }
                    if from > 0 && weekday(p.w(from - 1)).is_some() {
                        from -= 1;
                    }
                    p.eat_prep(from, i + 2 + y.is_some() as usize, &PREP);
                    return Some(((None, date), false));
                }
            }
        }
        if w.contains(['.', '/']) {
            if let Some(d) = numeric_date(&w, today) {
                p.eat_prep(i, i + 1, &PREP);
                return Some(((None, d), false));
            }
        }
        if w == "den" && month(&b).is_none() {
            if let Some(d) = ordinal(&a).filter(|d| (1..=31).contains(d)) {
                let hit = (0..12)
                    .map(|k| first_day(today) + Months::new(k))
                    .filter_map(|f| f.with_day(d))
                    .find(|x| *x >= today);
                if let Some(x) = hit {
                    p.eat_prep(i, i + 2, &PREP);
                    return Some(((None, x), false));
                }
            }
        }
        if let Some(wd) = weekday(&w) {
            // «onsdag 3. mars» håndteres når vi kommer til datoen
            let k = if a == "den" { i + 2 } else { i + 1 };
            if month(p.w(k + 1)).is_some() && (ordinal(p.w(k)).is_some() || small(p.w(k)).is_some()) {
                continue;
            }
            let d = p.next_weekday(wd, false);
            let tail = matches!(a.as_str(), "kveld" | "morgen" | "ettermiddag" | "formiddag") as usize;
            p.eat_prep(i, i + 1 + tail, &PREP);
            return Some(((None, d), false));
        }
    }
    None
}

fn clock(w: &str) -> Option<NaiveTime> {
    let w = w.trim_end_matches('.');
    if let Some((h, m)) = w.split_once([':', '.']) {
        if m.len() == 2 {
            return NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0);
        }
        return None;
    }
    if w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()) {
        return NaiveTime::from_hms_opt(w[..2].parse().ok()?, w[2..].parse().ok()?, 0);
    }
    let h = small(w)?;
    // «klokka tre» betyr nesten alltid 15
    NaiveTime::from_hms_opt(if (1..=6).contains(&h) && !w.starts_with('0') { h + 12 } else { h }, 0, 0)
}

fn time(p: &mut P) -> Option<NaiveTime> {
    for i in 0..p.t.len() {
        let w = p.w(i).to_string();
        if matches!(w.as_str(), "kl" | "kl." | "klokka" | "klokken") {
            if p.w(i + 1) == "halv" {
                if let Some(t) = clock(p.w(i + 2)) {
                    p.eat(i, i + 3);
                    return Some(t - Duration::minutes(30));
                }
            }
            if let Some(t) = clock(p.w(i + 1)) {
                // Talegjenkjenning gir av og til «klokka 14 30»
                let extra = p.w(i + 2).to_string();
                if extra.len() == 2 && !p.w(i + 1).contains([':', '.']) {
                    if let Some(t2) = extra.parse().ok().and_then(|m| {
                        chrono::Timelike::with_minute(&t, m)
                    }) {
                        p.eat(i, i + 3);
                        return Some(t2);
                    }
                }
                p.eat(i, i + 2);
                return Some(t);
            }
        }
        if w.contains(':') {
            if let Some(t) = clock(&w) {
                p.eat(i, i + 1);
                return Some(t);
            }
        }
    }
    None
}

fn find_list(p: &mut P, lists: &[String]) -> Option<usize> {
    let mut best: Option<(usize, usize, usize, usize)> = None; // lengde, fra, til, indeks
    for i in 0..p.t.len() {
        if !matches!(p.w(i), "på" | "i" | "til") {
            continue;
        }
        for (li, name) in lists.iter().enumerate() {
            let n = name.to_lowercase();
            let mut forms = vec![
                format!("lista {n}"),
                format!("listen {n}"),
                format!("{n} lista"),
                format!("{n} listen"),
                format!("{n} liste"),
                format!("{n}lista"),
                format!("{n}listen"),
                format!("{n}slista"),
                format!("{n}slisten"),
                format!("{n}-lista"),
                format!("{n}-listen"),
            ];
            if n.contains("list") {
                forms.push(n.clone());
                forms.push(n.replace("liste", "lista"));
                forms.push(format!("{n}n"));
            }
            for f in forms {
                let len = f.split(' ').count();
                if i + 1 + len > p.t.len() {
                    continue;
                }
                let got: Vec<&str> = (i + 1..i + 1 + len).map(|k| p.w(k)).collect();
                if got.join(" ") == f && best.is_none_or(|b| len > b.0) {
                    best = Some((len, i, i + 1 + len, li));
                }
            }
        }
    }
    let (_, from, to, li) = best?;
    p.eat(from, to);
    Some(li)
}

pub fn parse(text: &str, today: NaiveDate, lists: &[String]) -> Parsed {
    let mut p = P {
        t: text
            .split_whitespace()
            .map(|o| {
                let o = o.trim_end_matches([',', '!', '?', ';']);
                let mut low = o.to_lowercase();
                // Punktum beholdes bare etter tall («3.») og i «kl.»
                if low.ends_with('.') && !low.starts_with(|c: char| c.is_ascii_digit()) && low != "kl." {
                    low.truncate(low.trim_end_matches('.').len());
                }
                Tok { orig: o, low, used: false }
            })
            .filter(|t| !t.low.is_empty())
            .collect(),
        today,
    };
    let mut out = Parsed { list: find_list(&mut p, lists), ..Default::default() };
    let rec = recurrence(&mut p);
    out.time = time(&mut p);
    let when = date(&mut p);
    let late_rec = if rec.is_none() { recurrence(&mut p) } else { None };
    let rec = rec.or(late_rec);

    if let Some((w, _)) = when {
        out.start = w.0.filter(|s| *s != w.1);
        out.due = Some(w.1);
    }
    if let Some(Recur { mut rule, after }) = rec {
        let window = matches!(when, Some((_, true)));
        if window && !after {
            // «hvert år i april» / «om våren hvert år»
            let due = out.due.unwrap();
            rule = Rule::new(Freq::Yearly, if rule.freq == Freq::Yearly { rule.interval } else { 1 });
            rule.bymonth.push(due.month());
            rule.bymonthday.push(-1);
        }
        if out.due.is_none() {
            let first = |r: &Rule| if r.matches(today, today) { Some(today) } else { r.next_after(today, today) };
            let due = if after {
                rule.add_to(today)
            } else if rule.freq == Freq::Monthly && rule.byday.is_empty() && rule.bymonthday.is_empty() {
                rule.bymonthday.push(-1);
                out.start = Some(first_day(today));
                last_day(today.year(), today.month())
            } else if rule.freq == Freq::Yearly && rule.bymonthday == [-1] {
                let m = rule.bymonth[0];
                let (s, e) = [(4, 5), (6, 8), (9, 11), (12, 2)]
                    .into_iter()
                    .find(|s| s.1 == m && SEASON_WORDS.iter().any(|w| text.to_lowercase().contains(w) && season(w) == Some(*s)))
                    .map(|s| p.season_window(s))
                    .unwrap_or_else(|| p.month_window(m, None));
                out.start = Some(s);
                e
            } else {
                first(&rule).unwrap_or(today)
            };
            out.due = Some(due);
        }
        let due = out.due.unwrap();
        // Datoen brukeren sa, bestemmer ukedagen når regelen ikke gjør det.
        if !after {
            rule = rule.anchored(due);
            if !rule.matches(due, due) {
                if let Some(d) = rule.next_after(due, due) {
                    out.due = Some(d);
                }
            }
        }
        out.after_completion = after;
        out.rrule = Some(rule.to_rrule());
    }
    if out.time.is_some() && out.due.is_none() {
        out.due = Some(today);
    }
    if out.time.is_some() {
        out.start = None;
    }

    let mut words: Vec<&str> = p.t.iter().filter(|t| !t.used).map(|t| t.orig).collect();
    while let Some(w) = words.first() {
        if words.len() > 1 && matches!(w.to_lowercase().as_str(), "å" | "at" | "og" | "om" | "vi" | "jeg" | "må" | "skal") {
            words.remove(0);
        } else {
            break;
        }
    }
    while let Some(w) = words.last() {
        if words.len() > 1 && matches!(w.to_lowercase().as_str(), "på" | "og" | "til" | "den" | "innen" | "i") {
            words.pop();
        } else {
            break;
        }
    }
    let t = words.join(" ");
    let t = t.trim_end_matches('.');
    let mut c = t.chars();
    out.title = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    let low = out.title.to_lowercase();
    let is_order = low.starts_with("bestill") || low.starts_with("ring") || low.starts_with("kjøp");
    out.event = out.due.is_some() && !is_order && EVENT_WORDS.iter().any(|w| {
        if w.contains(' ') { low.contains(w) } else {
            low.split([' ', ',', '-']).any(|x| x.starts_with(w)) || (w.contains('-') && low.contains(w))
        }
    });
    out
}

const SEASON_WORDS: [&str; 4] = ["vår", "sommer", "høst", "vinter"];

// ---- Kjenne igjen en oppgave fra tale: «jeg har vannet plantene» ----

const STOP: [&str; 34] = [
    "jeg", "vi", "har", "er", "og", "å", "en", "et", "ei", "den", "det", "de", "på", "i", "til", "av", "som",
    "gjort", "ferdig", "med", "nå", "har", "ble", "blitt", "oppgaven", "marker", "kryss", "huk", "hun", "han",
    "fikk", "var", "julie", "akkurat",
];

fn stem(w: &str) -> String {
    let n = w.chars().count();
    for (s, keep) in [
        ("ingene", 3), ("erne", 3), ("ene", 3), ("ane", 3), ("ede", 3), ("et", 3), ("en", 3), ("er", 3), ("te", 3),
        ("de", 3), ("dd", 3), ("a", 3), ("e", 3), ("t", 3), ("r", 4),
    ] {
        if let Some(b) = w.strip_suffix(s) {
            if n - s.chars().count() >= keep {
                return b.to_string();
            }
        }
    }
    w.to_string()
}

/// Sterke verb som ikke lar seg finne med endelser.
const VERBS: [(&str, &str); 22] = [
    ("tatt", "ta"), ("tok", "ta"), ("tar", "ta"), ("satt", "sett"), ("sette", "sett"), ("setter", "sett"),
    ("kjøpt", "kjøp"), ("kjøpte", "kjøp"), ("byttet", "bytt"), ("bytta", "bytt"), ("sådd", "så"), ("lagt", "legg"),
    ("gått", "gå"), ("bedt", "be"), ("skrevet", "skriv"), ("båret", "bær"), ("brent", "brenn"), ("hentet", "hent"),
    ("fylt", "fyll"), ("betalt", "betal"), ("bestilt", "bestill"), ("klipt", "klipp"),
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(|w| VERBS.iter().find(|v| v.0 == w).map(|v| v.1.to_string()).unwrap_or_else(|| stem(w)))
        .collect()
}

fn similar(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    let pre = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    if pre >= 3 && pre as f64 >= 0.7 * la.min(lb) as f64 {
        // «plant» i «potteplant» fanges ikke her, men «vann»/«vanning» gjør
        return 0.6 + 0.4 * pre as f64 / la.max(lb) as f64;
    }
    if la.min(lb) >= 5 && (a.ends_with(b) || b.ends_with(a)) {
        return 0.7;
    }
    0.0
}

/// 0..1 for hvor godt det som ble sagt passer med tittelen.
pub fn score(said: &str, title: &str) -> f64 {
    let (q, t) = (words(said), words(title));
    if q.is_empty() || t.is_empty() {
        return 0.0;
    }
    let best = |x: &String, v: &Vec<String>| v.iter().map(|y| similar(x, y)).fold(0.0, f64::max);
    let a: f64 = q.iter().map(|x| best(x, &t)).sum::<f64>() / q.len() as f64;
    let b: f64 = t.iter().map(|x| best(x, &q)).sum::<f64>() / t.len() as f64;
    0.6 * a.max(b) + 0.4 * a.min(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tirsdag 15. desember 2026.
    fn run(s: &str) -> (String, String, String, String) {
        let lists = vec!["Felles".to_string(), "Hage".into(), "Petters liste".into()];
        let r = parse(s, "2026-12-15".parse().unwrap(), &lists);
        let mut due = r.due.map(|d| d.to_string()).unwrap_or_default();
        if let Some(t) = r.time {
            due += &t.format("T%H:%M").to_string();
        }
        let rule = r.rrule.clone().unwrap_or_default() + if r.after_completion { " etter" } else { "" };
        (r.title, r.start.map(|d| d.to_string()).unwrap_or_default(), due, rule)
    }
    fn chk(s: &str, title: &str, start: &str, due: &str, rule: &str) {
        let r = run(s);
        assert_eq!((r.0.as_str(), r.1.as_str(), r.2.as_str(), r.3.as_str()), (title, start, due, rule), "«{s}»");
    }

    #[test]
    fn enkle_datoer() {
        chk("tannlegen 3. mars", "Tannlegen", "", "2027-03-03", "");
        chk("tannlegen den tredje mars klokka halv ti", "Tannlegen", "", "2027-03-03T09:30", "");
        chk("Tannlegen onsdag 3. mars 2027 kl. 14.30", "Tannlegen", "", "2027-03-03T14:30", "");
        chk("kjøpe juletre i morgen", "Kjøpe juletre", "", "2026-12-16", "");
        chk("å hente pakke på fredag", "Hente pakke", "", "2026-12-18", "");
        chk("hente pakke neste fredag", "Hente pakke", "", "2026-12-25", "");
        chk("møte med banken på tirsdag klokka tre", "Møte med banken", "", "2026-12-22T15:00", "");
        chk("levere bil 20.12.", "Levere bil", "", "2026-12-20", "");
        chk("levere bil 4/1", "Levere bil", "", "2027-01-04", "");
        chk("betale regning den 20.", "Betale regning", "", "2026-12-20", "");
        chk("ringe mamma om tre dager", "Ringe mamma", "", "2026-12-18", "");
        chk("ringe mamma", "Ringe mamma", "", "", "");
        chk("kjøpe melk kl 18", "Kjøpe melk", "", "2026-12-15T18:00", "");
        chk("bestille bord til tjuefjerde desember", "Bestille bord", "", "2026-12-24", "");
    }

    #[test]
    fn vinduer() {
        chk("male huset i juni", "Male huset", "2027-06-01", "2027-06-30", "");
        chk("rydde boden i helga", "Rydde boden", "2026-12-19", "2026-12-20", "");
        chk("rydde boden neste uke", "Rydde boden", "2026-12-21", "2026-12-27", "");
        chk("så plenen til våren", "Så plenen", "2027-04-01", "2027-05-31", "");
        chk("rydde loftet i desember", "Rydde loftet", "2026-12-01", "2026-12-31", "");
    }

    #[test]
    fn gjentakelser() {
        chk("vanne plantene hver onsdag", "Vanne plantene", "", "2026-12-16", "FREQ=WEEKLY;BYDAY=WE");
        chk("ta ut søpla hver mandag og torsdag", "Ta ut søpla", "", "2026-12-17", "FREQ=WEEKLY;BYDAY=MO,TH");
        chk("støvsuge hver uke", "Støvsuge", "", "2026-12-15", "FREQ=WEEKLY;BYDAY=TU");
        chk("vaske badet annenhver fredag", "Vaske badet", "", "2026-12-18", "FREQ=WEEKLY;INTERVAL=2;BYDAY=FR");
        chk("rense filter hver tredje måned", "Rense filter", "2026-12-01", "2026-12-31", "FREQ=MONTHLY;INTERVAL=3;BYMONTHDAY=-1");
        chk("betale husleie hver måned den 20.", "Betale husleie", "", "2026-12-20", "FREQ=MONTHLY;BYMONTHDAY=20");
        chk("sjekke knoller hver siste søndag i måneden", "Sjekke knoller", "", "2026-12-27", "FREQ=MONTHLY;BYDAY=-1SU");
        chk("kalke plenen hvert år i april", "Kalke plenen", "2027-04-01", "2027-04-30", "FREQ=YEARLY;BYMONTH=4;BYMONTHDAY=-1");
        chk("så plenen hver vår", "Så plenen", "2027-04-01", "2027-05-31", "FREQ=YEARLY;BYMONTH=5;BYMONTHDAY=-1");
        chk("bytte batteri hvert år 1. desember", "Bytte batteri", "", "2027-12-01", "FREQ=YEARLY;BYMONTH=12;BYMONTHDAY=1");
        chk("vanne plantene 7 dager etter forrige vanning", "Vanne plantene", "", "2026-12-22", "FREQ=DAILY;INTERVAL=7 etter");
        chk("vanne kaktus hver 14. dag etter sist", "Vanne kaktus", "", "2026-12-29", "FREQ=DAILY;INTERVAL=14 etter");
        chk("medisin hver dag kl 8", "Medisin", "", "2026-12-15T08:00", "FREQ=DAILY");
    }

    #[test]
    fn lister_og_avtaler() {
        let lists = vec!["Felles".to_string(), "Hage".into(), "Petters liste".into()];
        let t = "2026-12-15".parse().unwrap();
        let r = parse("rake løv på lista hage i oktober", t, &lists);
        assert_eq!((r.title.as_str(), r.list), ("Rake løv", Some(1)));
        let r = parse("kjøpe gave på Petters liste", t, &lists);
        assert_eq!((r.title.as_str(), r.list), ("Kjøpe gave", Some(2)));
        assert!(parse("tannlegen 3. mars", t, &lists).event);
        assert!(!parse("ringe tannlegen 3. mars", t, &lists).event);
        assert!(!parse("kjøpe tannlegen", t, &lists).event);
        assert_eq!(parse("plante i hagen", t, &lists).title, "Plante i hagen");
        assert_eq!(parse("kjøpe gave til mai", t, &lists).title, "Kjøpe gave til mai");
    }

    #[test]
    fn taler_ikke_krasjer() {
        for s in ["", " ", "i", "hver", "den", "om", "kl", "klokka halv", "3.", "32. mars", "hver 0. dag", "31.2.2027", "på i til", "é ø 🎄 i dag", "neste", "99999999999 dager etter sist", "kl 25:99", "kl ø1.23", "1234 ørå"] {
            let _ = run(s);
        }
    }

    #[test]
    fn kjenner_igjen_oppgaver() {
        let t = ["Vanne innendørsplantene", "Fylle fuglebrettet", "Ta inn utemøbler og puter", "Bytt batteri i røykvarslerne", "Ta ut søpla", "Rense filteret i kjøkkenviften"];
        let best = |s: &str| {
            let mut v: Vec<(f64, &str)> = t.iter().map(|x| (score(s, x), *x)).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            v[0]
        };
        for (s, want) in [
            ("jeg har vannet plantene", t[0]), ("vannet innendørsplantene", t[0]), ("fylt fuglebrettet", t[1]),
            ("tatt inn utemøblene", t[2]), ("byttet batteri i røykvarsleren", t[3]), ("tatt ut søpla", t[4]),
            ("renset filteret", t[5]), ("søpla", t[4]),
        ] {
            let b = best(s);
            assert_eq!(b.1, want, "{s}");
            assert!(b.0 >= 0.5, "{s}: {}", b.0);
        }
        assert!(best("vasket bilen").0 < 0.5);
        assert!(best("spist middag").0 < 0.5);
    }
}
