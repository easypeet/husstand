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
    /// Noe i tittelen ser ut som tid eller gjentakelse som ikke ble forstått.
    pub unsure: bool,
}

struct Tok<'a> {
    orig: &'a str,
    low: String,
    used: bool,
}

struct P<'a> {
    t: Vec<Tok<'a>>,
    today: NaiveDate,
    /// «fra mai til september»: gjentakelsen gjelder bare disse månedene.
    months: Option<Vec<u32>>,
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
        "dag" | "dager" | "dagers" | "døgn" | "dagen" | "døgnet" => Freq::Daily,
        "uke" | "uker" | "ukers" | "veke" | "veker" | "uka" | "uken" => Freq::Weekly,
        "måned" | "måneder" | "måneders" | "månad" | "måneden" | "månaden" => Freq::Monthly,
        "år" | "års" | "året" => Freq::Yearly,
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
    /// «en gang i uka»: når som helst i løpet av uka, mandag til søndag.
    week_window: bool,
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
            found = Some(Recur { rule: Rule::new(f, 1), after: false, week_window: false });
            break;
        }
        if let Some(r) = times_per(p, i) {
            return Some(r);
        }
        // «7 dager etter forrige vanning»
        if let (Some(n), Some(u)) = (small(&w), unit(p.w(i + 1))) {
            if p.w(i + 2) == "etter" && AFTER.contains(&p.w(i + 3)) {
                let end = p.t.len();
                p.eat(i, end);
                return Some(Recur { rule: Rule::new(u, n.clamp(1, 1000)), after: true, week_window: false });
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
        // «hver tirsdag kveld»: tiden på døgnet hører til gjentakelsen
        if !rule.byday.is_empty() && matches!(p.w(j), "kveld" | "kvelden" | "morgen" | "morgenen" | "formiddag" | "ettermiddag") {
            j += 1;
        }
        p.eat(i, j);
        found = Some(Recur { rule, after, week_window: false });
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
                if let Some(mut date) = date {
                    let mut from = i;
                    if (1..=2).any(|b| i >= b && p.w(i - b) == "før") {
                        date -= Duration::days(1);
                    }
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
            if let Some(who) = n.strip_suffix(" sin liste") {
                // Personlister kommer inn som «Julie sin liste».
                for f in ["{p} sin liste", "{p} sin lista", "{p} sin listen", "{p} sitt", "{p} sin", "{p}s liste", "{p}s lista",
                    "{p}s listen", "{p}'s liste", "{p}'s lista", "{p}s", "lista til {p}", "listen til {p}", "lista for {p}",
                    "listen for {p}", "lista hennes {p}", "{p} liste", "{p} lista", "{p} listen"]
                {
                    forms.push(f.replace("{p}", who));
                }
            } else if n == "min liste" {
                forms.extend(["min liste", "mi liste", "min lista", "lista mi", "listen min", "min egen liste", "min private liste", "privatlista", "privatlisten", "den private lista", "den private listen"].map(String::from));
            } else if n.contains("list") {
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


// ---- Utvidelser: høytider, deler av måneder, uker, tidsrom og «to ganger i uka» ----

/// «to ganger i uka», «en gang i måneden», «fire ganger i året», «hvert kvartal».
fn times_per(p: &mut P, i: usize) -> Option<Recur> {
    let w = p.w(i).to_string();
    if matches!(w.as_str(), "kvartalsvis") || (matches!(w.as_str(), "hvert" | "hver") && matches!(p.w(i + 1), "kvartal" | "kvartall")) {
        p.eat(i, i + if w == "kvartalsvis" { 1 } else { 2 });
        return Some(Recur { rule: Rule::new(Freq::Monthly, 3), after: false, week_window: false });
    }
    let n = small(&w)?;
    if !matches!(p.w(i + 1), "gang" | "ganger" | "gong" | "gonger") {
        return None;
    }
    let mut j = i + 2;
    if matches!(p.w(j), "i" | "per" | "pr" | "pr." | "hver" | "hvert" | "om" | "ila" | "annenhver") {
        j += 1;
    }
    let u = unit(p.w(j))?;
    j += 1;
    let n = n.clamp(1, 12);
    let (rule, week_window) = match (u, n) {
        (Freq::Daily, _) => (Rule::new(Freq::Daily, 1), false),
        (Freq::Weekly, 1) => (Rule::new(Freq::Weekly, 1), true),
        (Freq::Weekly, n) => {
            let mut r = Rule::new(Freq::Weekly, 1);
            let days: &[Weekday] = match n {
                2 => &[Weekday::Mon, Weekday::Thu],
                3 => &[Weekday::Mon, Weekday::Wed, Weekday::Fri],
                4 => &[Weekday::Mon, Weekday::Tue, Weekday::Thu, Weekday::Sat],
                5 => &[Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri],
                _ => return Some(eaten(p, i, j, Recur { rule: Rule::new(Freq::Daily, 1), after: false, week_window: false })),
            };
            r.byday = days.iter().map(|d| (0, *d)).collect();
            (r, false)
        }
        (Freq::Monthly, 1) => (Rule::new(Freq::Monthly, 1), false),
        (Freq::Monthly, 2) => {
            let mut r = Rule::new(Freq::Monthly, 1);
            r.bymonthday = vec![15, -1];
            (r, false)
        }
        (Freq::Monthly, _) => (Rule::new(Freq::Weekly, 1), true),
        (Freq::Yearly, 1) => (Rule::new(Freq::Yearly, 1), false),
        (Freq::Yearly, n) => (Rule::new(Freq::Monthly, (12 / n).max(1)), false),
    };
    Some(eaten(p, i, j, Recur { rule, after: false, week_window }))
}

fn eaten(p: &mut P, i: usize, j: usize, r: Recur) -> Recur {
    p.eat(i, j);
    r
}

fn easter(y: i32) -> NaiveDate {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let (d, e) = (b / 4, b % 4);
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(y, month as u32, day as u32).unwrap()
}

fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn iso_week(y: i32, n: u32) -> Option<(NaiveDate, NaiveDate)> {
    let mon = NaiveDate::from_isoywd_opt(y, n, Weekday::Mon)?;
    Some((mon, mon + Duration::days(6)))
}

/// Høytider og ferier: antall ord og tidsrommet de dekker et gitt år.
fn holiday(p: &P, i: usize) -> Option<(usize, fn(i32) -> (NaiveDate, NaiveDate))> {
    let (a, b) = (p.w(i), p.w(i + 1));
    let two = |x: &str| format!("{a} {b}") == x;
    let r: (usize, fn(i32) -> (NaiveDate, NaiveDate)) = if two("første juledag") {
        (2, |y| (ymd(y, 12, 25), ymd(y, 12, 25)))
    } else if two("andre juledag") {
        (2, |y| (ymd(y, 12, 26), ymd(y, 12, 26)))
    } else if two("første påskedag") {
        (2, |y| (easter(y), easter(y)))
    } else if two("andre påskedag") {
        (2, |y| (easter(y) + Duration::days(1), easter(y) + Duration::days(1)))
    } else if two("st hans") || two("st. hans") || two("sankt hans") {
        (2, |y| (ymd(y, 6, 23), ymd(y, 6, 23)))
    } else if two("kristi himmelfartsdag") || two("kristi himmelfart") {
        (2, |y| (easter(y) + Duration::days(39), easter(y) + Duration::days(39)))
    } else {
        (1, match a {
            "jul" | "julen" | "jula" | "juletida" | "juletiden" | "juledagene" => |y| (ymd(y, 12, 24), ymd(y, 12, 26)),
            "julaften" | "julaftan" | "julekvelden" => |y| (ymd(y, 12, 24), ymd(y, 12, 24)),
            "romjul" | "romjula" | "romjulen" => |y| (ymd(y, 12, 27), ymd(y, 12, 30)),
            "nyttår" | "nyttåret" | "årsskiftet" => |y| (ymd(y, 12, 31), ymd(y + 1, 1, 1)),
            "nyttårsaften" | "nyttårsaftan" => |y| (ymd(y, 12, 31), ymd(y, 12, 31)),
            "nyttårsdag" => |y| (ymd(y + 1, 1, 1), ymd(y + 1, 1, 1)),
            "påske" | "påsken" | "påska" | "påskeferien" | "påskeferie" => {
                |y| (easter(y) - Duration::days(3), easter(y) + Duration::days(1))
            }
            "skjærtorsdag" => |y| (easter(y) - Duration::days(3), easter(y) - Duration::days(3)),
            "langfredag" => |y| (easter(y) - Duration::days(2), easter(y) - Duration::days(2)),
            "pinse" | "pinsen" | "pinsa" => |y| (easter(y) + Duration::days(49), easter(y) + Duration::days(50)),
            "sankthans" | "sankthansaften" | "jonsok" => |y| (ymd(y, 6, 23), ymd(y, 6, 23)),
            "sommerferien" | "sommerferie" | "fellesferien" => |y| (ymd(y, 7, 1), ymd(y, 7, 31)),
            "høstferien" | "høstferie" => |y| iso_week(y, 40).unwrap(),
            "vinterferien" | "vinterferie" => |y| iso_week(y, 8).unwrap(),
            _ => return None,
        })
    };
    Some(r)
}

/// Neste gang tidsrommet slutter i dag eller senere.
fn next_window(today: NaiveDate, f: fn(i32) -> (NaiveDate, NaiveDate)) -> (NaiveDate, NaiveDate) {
    (today.year() - 1..today.year() + 3).map(f).find(|w| w.1 >= today).unwrap_or_else(|| f(today.year() + 1))
}

/// Dag og eventuelt måned/år fra posisjon k: «5.», «5. januar», «femte januar 2027», «5.1.».
fn day_month(p: &P, k: usize) -> Option<(u32, Option<u32>, Option<i32>, usize)> {
    let w = p.w(k);
    if w.contains(['.', '/']) && w.trim_end_matches('.').contains(['.', '/']) {
        let d = numeric_date(w, p.today)?;
        return Some((d.day(), Some(d.month()), Some(d.year()), k + 1));
    }
    let d = ordinal(w).or_else(|| small(w)).filter(|d| (1..=31).contains(d))?;
    if let Some(m) = month(p.w(k + 1)) {
        let y = p.w(k + 2).parse::<i32>().ok().filter(|y| (2000..2200).contains(y));
        return Some((d, Some(m), y, k + 2 + y.is_some() as usize));
    }
    Some((d, None, None, k + 1))
}

fn make_date(d: u32, m: u32, y: Option<i32>, today: NaiveDate) -> Option<NaiveDate> {
    match y {
        Some(y) => NaiveDate::from_ymd_opt(y, m, d),
        None => upcoming(d, m, today),
    }
}

/// Uttrykk den vanlige datotolkingen ikke dekker. Kjøres først.
fn more_dates(p: &mut P) -> Option<(When, bool)> {
    let today = p.today;
    // En konkret dato («før 1. mars») vinner over en høytid som bare er en del av oppgaven.
    let explicit = (0..p.t.len()).any(|k| {
        let w = p.w(k);
        (month(p.w(k + 1)).is_some() && (ordinal(w).is_some() || small(w).is_some()))
            || (w.trim_end_matches('.').contains(['.', '/']) && numeric_date(w, today).is_some())
    });
    for i in 0..p.t.len() {
        let w = p.w(i).to_string();
        if w.is_empty() {
            continue;
        }
        // «i begynnelsen av januar», «midt i mai», «sent i april»
        let part = match w.as_str() {
            "begynnelsen" | "starten" | "tidlig" | "først" => Some(0),
            "midten" | "midt" => Some(1),
            "slutten" | "enden" | "utgangen" | "sent" | "sist" => Some(2),
            _ => None,
        };
        if let Some(part) = part {
            let k = if matches!(p.w(i + 1), "av" | "i" | "på") { i + 2 } else { i + 1 };
            let (m, y, end) = if let Some(m) = month(p.w(k)) {
                let y = p.w(k + 1).parse::<i32>().ok().filter(|y| (2000..2200).contains(y));
                (Some(m), y, k + 1 + y.is_some() as usize)
            } else if matches!(p.w(k), "måneden" | "måneda") {
                (Some(today.month()), Some(today.year()), k + 1)
            } else if p.w(k) == "neste" && matches!(p.w(k + 1), "måned" | "måneden") {
                let n = first_day(today) + Months::new(1);
                (Some(n.month()), Some(n.year()), k + 2)
            } else {
                (None, None, 0)
            };
            if let Some(m) = m {
                if k > i + 1 || part != 0 || p.w(k - 1) == "i" {
                    let (s, e) = p.month_window(m, y);
                    let (s, e) = match part {
                        0 => (s, s + Duration::days(9)),
                        1 => (s + Duration::days(10), s + Duration::days(19)),
                        _ => (s + Duration::days(20), e),
                    };
                    p.eat_prep(i, end, &["i", "på", "fra", "innen", "til"]);
                    return Some(((Some(s.max(today)), e.max(today)), false));
                }
            }
        }
        // «i løpet av uka / neste uke / måneden / sommeren / mai»
        if w == "i" && p.w(i + 1) == "løpet" && p.w(i + 2) == "av" {
            let k = i + 3;
            let sunday = p.next_weekday(Weekday::Sun, true);
            let hit: Option<(usize, When, bool)> = match p.w(k) {
                "uka" | "uken" | "veka" => Some((1, (Some(today), sunday), false)),
                "dagen" => Some((1, (None, today), false)),
                "helga" | "helgen" => Some((1, (Some((sunday - Duration::days(1)).max(today)), sunday), false)),
                "måneden" | "måneda" => Some((1, (Some(today), last_day(today.year(), today.month())), true)),
                "året" => Some((1, (Some(today), ymd(today.year(), 12, 31)), false)),
                "neste" if matches!(p.w(k + 1), "uke" | "uka" | "veke") => {
                    Some((2, (Some(sunday + Duration::days(1)), sunday + Duration::days(7)), false))
                }
                "neste" if matches!(p.w(k + 1), "måned" | "måneden") => {
                    let f = first_day(today) + Months::new(1);
                    Some((2, (Some(f), last_day(f.year(), f.month())), true))
                }
                x => season(x)
                    .map(|s| {
                        let (a, b) = p.season_window(s);
                        (1, (Some(a.max(today)), b), true)
                    })
                    .or_else(|| month(x).map(|m| {
                        let (a, b) = p.month_window(m, None);
                        (1, (Some(a.max(today)), b), true)
                    })),
            };
            if let Some((n, when, whole)) = hit {
                p.eat(i, k + n);
                return Some((when, whole));
            }
        }
        // «uke 3», «i uke 12»
        if matches!(w.as_str(), "uke" | "veke") {
            if let Some(n) = p.w(i + 1).trim_end_matches('.').parse::<u32>().ok().filter(|n| (1..=53).contains(n)) {
                let this = iso_week(today.year(), n).filter(|w| w.1 >= today);
                if let Some((s, e)) = this.or_else(|| iso_week(today.year() + 1, n)) {
                    p.eat_prep(i, i + 2, &["i", "innen", "til"]);
                    return Some(((Some(s.max(today)), e), false));
                }
            }
        }
        // «mellom 5. og 14. januar», «fra 5. til 14. januar», «fra mai til september»
        if matches!(w.as_str(), "mellom" | "fra" | "f.o.m." | "fom") {
            if let (Some(m1), true) = (month(p.w(i + 1)), true) {
                let k = i + 2;
                if matches!(p.w(k), "til" | "og" | "-" | "t.o.m.") {
                    if let Some(m2) = month(p.w(k + 1)) {
                        let (s, _) = p.month_window(m1, None);
                        let y2 = if m2 < m1 { s.year() + 1 } else { s.year() };
                        let e = last_day(y2, m2);
                        let mut ms = vec![];
                        let mut m = m1;
                        loop {
                            ms.push(m);
                            if m == m2 || ms.len() > 12 {
                                break;
                            }
                            m = m % 12 + 1;
                        }
                        p.months = Some(ms);
                        p.eat(i, k + 2);
                        return Some(((Some(s), e), true));
                    }
                }
            }
            if let Some((d1, m1, y1, k)) = day_month(p, i + 1) {
                if matches!(p.w(k), "til" | "og" | "-" | "t.o.m.") {
                    if let Some((d2, Some(m2), y2, end)) = day_month(p, k + 1) {
                        let to = make_date(d2, m2, y2, today);
                        let from = to.and_then(|t| {
                            let m1 = m1.unwrap_or(if d1 > d2 { (t - Months::new(1)).month() } else { m2 });
                            let mut f = NaiveDate::from_ymd_opt(t.year(), m1, d1)?;
                            if f > t {
                                f = f.with_year(f.year() - 1)?;
                            }
                            Some(f)
                        });
                        if let (Some(f), Some(t)) = (from, to) {
                            p.eat(i, end);
                            return Some(((Some(f.max(today)), t), false));
                        }
                    }
                }
                // «fra 1. januar»: kan gjøres fra da, med en ukes frist
                if w != "mellom" {
                    if let Some(m) = m1 {
                        if let Some(f) = make_date(d1, m, y1, today) {
                            p.eat(i, k);
                            return Some(((Some(f), f + Duration::days(6)), false));
                        }
                    }
                }
            }
        }
        // Høytider og ferier, med eller uten «før», «til», «etter», «i»
        if let Some((n, f)) = holiday(p, i).filter(|_| !explicit) {
            let (s, e) = next_window(today, f);
            let prev = if i > 0 { p.t[i - 1].low.as_str() } else { "" };
            if prev == "for" {
                continue;
            }
            let prev_free = i > 0 && !p.t[i - 1].used;
            let (when, from) = match prev {
                "før" | "til" | "innen" | "inntil" if prev_free => ((None, (s - Duration::days(1)).max(today)), i - 1),
                "etter" | "over" if prev_free => {
                    let a = e + Duration::days(1);
                    ((Some(a), a + Duration::days(13)), i - 1)
                }
                "i" | "på" | "rundt" | "i løpet av" | "julaften" if prev_free => ((Some(s.max(today)), e), i - 1),
                _ => ((Some(s.max(today)), e), i),
            };
            p.eat(from, i + n);
            let when = (when.0.filter(|a| *a != when.1), when.1);
            return Some((when, false));
        }
    }
    None
}

/// «halv sju», «kvart over åtte», «ti på ni», «fem på halv åtte», med eller uten «klokka».
fn spoken_time(p: &mut P, text_low: &str) -> Option<NaiveTime> {
    let hour = |w: &str| -> Option<u32> {
        let w = w.trim_end_matches('.');
        if w.contains(':') {
            return None;
        }
        small(w).filter(|h| (1..=24).contains(h))
    };
    for i in 0..p.t.len() {
        let from = if i > 0 && matches!(p.t[i - 1].low.as_str(), "kl" | "kl." | "klokka" | "klokken") && !p.t[i - 1].used { i - 1 } else { i };
        let w = p.w(i).to_string();
        // (minutter fra hel time, antall ord, timetall)
        let hit: Option<(i64, usize, u32)> = match w.as_str() {
            "halv" => hour(p.w(i + 1)).map(|h| (-30, 2, h)),
            "kvart" => match p.w(i + 1) {
                "over" => hour(p.w(i + 2)).map(|h| (15, 3, h)),
                "på" => hour(p.w(i + 2)).map(|h| (-15, 3, h)),
                _ => None,
            },
            x => match small(x).filter(|m| (1..=29).contains(m) && !x.contains(':')) {
                Some(m) => match (p.w(i + 1), p.w(i + 2)) {
                    ("over", "halv") => hour(p.w(i + 3)).map(|h| (-30 + m as i64, 4, h)),
                    ("på", "halv") => hour(p.w(i + 3)).map(|h| (-30 - m as i64, 4, h)),
                    ("over", h) => hour(h).map(|h| (m as i64, 3, h)),
                    ("på", h) => hour(h).map(|h| (-(m as i64), 3, h)),
                    _ => None,
                },
                None => None,
            },
        };
        let Some((mins, n, h)) = hit else { continue };
        let total = (h as i64 * 60 + mins).rem_euclid(24 * 60);
        let (mut hh, mm) = ((total / 60) as u32, (total % 60) as u32);
        if hh < 12 && h <= 12 {
            let evening = ["kveld", "ettermiddag", "natt"].iter().any(|x| text_low.contains(x));
            let morning = ["om morgenen", "tidlig", "formiddag", "i morgen tidlig"].iter().any(|x| text_low.contains(x));
            if evening || (!morning && (1..=6).contains(&hh)) {
                hh += 12;
            }
        }
        p.eat(from, i + n);
        return NaiveTime::from_hms_opt(hh, mm, 0);
    }
    None
}

/// Det folk sier foran selve oppgaven: «legg til at», «husk å», «vi må».
fn strip_lead(p: &mut P) {
    const LEAD: [&[&str]; 26] = [
        &["kan", "du"], &["kunne", "du"], &["vær", "så", "snill", "og"], &["vær", "så", "snill", "å"], &["legg", "til"],
        &["legg", "inn"], &["lag", "en", "påminnelse", "om"], &["husk", "å"], &["husk", "at"], &["husk", "på"],
        &["husk"], &["minn", "meg", "på"], &["minn", "oss", "på"], &["minn", "meg", "om"], &["noter", "at"],
        &["noter"], &["ny", "oppgave"], &["en", "oppgave"], &["at"], &["å"], &["vi", "må"], &["vi", "skal"],
        &["vi", "bør"], &["jeg", "må"], &["jeg", "skal"], &["må", "vi"],
    ];
    loop {
        let Some(i) = (0..p.t.len()).find(|k| !p.t[*k].used) else { return };
        let left = p.t.len() - i;
        let hit = LEAD.iter().find(|l| l.len() < left && l.iter().enumerate().all(|(k, x)| p.w(i + k) == *x));
        match hit {
            Some(l) => p.eat(i, i + l.len()),
            None => return,
        }
    }
}

const TASK_VERBS: [&str; 34] = [
    "handle", "kjøpe", "bestille", "ringe", "sende", "hente", "levere", "rydde", "vaske", "betale", "booke", "fikse",
    "lage", "skrive", "sjekke", "finne", "pakke", "ordne", "planlegge", "forberede", "ta", "gi", "kjøre", "melde",
    "avbestille", "endre", "flytte", "huske", "søke", "fornye", "avlyse", "si", "spørre", "svare",
];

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
        months: None,
    };
    let low_text = text.to_lowercase();
    strip_lead(&mut p);
    let mut out = Parsed { list: find_list(&mut p, lists), ..Default::default() };
    let rec = recurrence(&mut p);
    out.time = spoken_time(&mut p, &low_text).or_else(|| time(&mut p));
    // «klokka sju i kveld» er 19, ikke 7
    if let Some(t) = out.time {
        use chrono::Timelike;
        let evening = ["kveld", "ettermiddag", "natt"].iter().any(|x| low_text.contains(x));
        if evening && t.hour() < 12 && t.hour() >= 1 {
            out.time = t.with_hour(t.hour() + 12);
        }
    }
    let when = more_dates(&mut p).or_else(|| date(&mut p));
    let late_rec = if rec.is_none() { recurrence(&mut p) } else { None };
    let rec = rec.or(late_rec);

    if let Some((w, _)) = when {
        out.start = w.0.filter(|s| *s != w.1);
        out.due = Some(w.1);
    }
    if let Some(Recur { mut rule, after, week_window }) = rec {
        let window = matches!(when, Some((_, true)));
        if let Some(ms) = p.months.take().filter(|_| !after && rule.freq != Freq::Yearly) {
            // «hver uke fra mai til september»
            rule.bymonth = ms;
            let from = out.start.unwrap_or(today).max(today);
            out.start = None;
            let r = rule.clone().anchored(from);
            out.due = if r.matches(from, from) { Some(from) } else { r.next_after(from, from) };
            if out.due.is_none() {
                out.due = Some(from);
            }
        } else if week_window && out.due.is_none() {
            // «en gang i uka»: mandag til søndag, hver uke
            let sunday = p.next_weekday(Weekday::Sun, true);
            rule.byday = vec![(0, Weekday::Sun)];
            out.start = Some((sunday - Duration::days(6)).max(today)).filter(|s| *s < sunday);
            out.due = Some(sunday);
        } else if window && !after {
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
        if words.len() > 1 && matches!(w.to_lowercase().as_str(), "på" | "og" | "til" | "den" | "innen" | "i" | "før" | "etter" | "fra" | "om" | "ila" | "rundt" | "ca" | "cirka" | "omtrent" | "senest" | "seinest") {
            words.pop();
        } else {
            break;
        }
    }
    // «en dag i mai», «en gang i løpet av»
    loop {
        let n = words.len();
        let tail2 = if n >= 3 { format!("{} {}", words[n - 2], words[n - 1]).to_lowercase() } else { String::new() };
        if matches!(tail2.as_str(), "en dag" | "en gang" | "ei helg" | "en helg") {
            words.truncate(n - 2);
        } else {
            break;
        }
    }
    let t = words.join(" ");
    let t = t.trim_end_matches('.');
    let mut c = t.chars();
    out.title = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    let low = out.title.to_lowercase();
    out.unsure = out.title.is_empty() || low.split([' ', ',']).any(|w| {
        let w = w.trim_end_matches('.');
        month(w).is_some()
            || weekday(w).is_some()
            || season(w).is_some()
            || w.bytes().any(|b| b.is_ascii_digit())
            || matches!(
                w,
                "uke" | "uka" | "uken" | "måned" | "måneden" | "år" | "året" | "dager" | "uker" | "kveld" | "morgen"
                    | "natt" | "klokka" | "klokken" | "kl" | "innen" | "neste" | "forrige" | "begynnelsen" | "midten"
                    | "slutten" | "løpet" | "ganger" | "gang" | "hver" | "hvert" | "annenhver" | "helg" | "helga"
                    | "helgen" | "jul" | "julen" | "påske" | "påsken" | "nyttår" | "halv" | "kvart" | "daglig"
                    | "ukentlig" | "månedlig" | "årlig" | "i dag" | "dag" | "snart"
            )
    });
    let first = low.split(' ').next().unwrap_or("");
    let is_order = TASK_VERBS.contains(&first) || low.starts_with("bestill") || low.starts_with("ring") || low.starts_with("kjøp");
    let deadline = ["før ", "innen ", "etter "].iter().any(|x| low_text.contains(x));
    out.event = out.due.is_some() && !is_order && !deadline && EVENT_WORDS.iter().any(|w| {
        if w.contains(' ') { low.contains(w) } else {
            low.split([' ', ',']).any(|x| x.starts_with(w) || (x.len() > w.len() + 2 && x.ends_with(w)))
                || (w.contains('-') && low.contains(w))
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
        let lists = vec!["Felles".to_string(), "Hage".into(), "Min liste".into(), "Petter sin liste".into(), "Julie sin liste".into()];
        for (s, l) in [
            ("legg til fylle bsu konto i januar i julie sin liste", 4),
            ("fylle BSU-konto i januar på Julies liste", 4),
            ("fylle bsu konto i januar på lista til Julie", 4),
            ("fylle bsu konto i januar i Julie sin", 4),
            ("fylle bsu konto i januar på lista mi", 2),
            ("fylle bsu konto i januar i min liste", 2),
            ("fylle bsu konto i januar på hagelista", 1),
        ] {
            let r = parse(s, t, &lists);
            assert_eq!(r.list, Some(l), "{s}");
            assert!(r.title.to_lowercase().starts_with("fylle bsu"), "{s}: {}", r.title);
            assert_eq!(r.due.map(|d| d.to_string()), Some("2027-01-31".into()), "{s}");
        }
        assert!(parse("tannlegen 3. mars", t, &lists).event);
        assert!(!parse("ringe tannlegen 3. mars", t, &lists).event);
        assert!(!parse("kjøpe tannlegen", t, &lists).event);
        assert_eq!(parse("plante i hagen", t, &lists).title, "Plante i hagen");
        assert_eq!(parse("kjøpe gave til mai", t, &lists).title, "Kjøpe gave til mai");
    }

    #[test]
    fn dagligtale() {
        chk("at vi må rydde garasjen i januar", "Rydde garasjen", "2027-01-01", "2027-01-31", "");
        chk("ringe rørleggeren i begynnelsen av januar", "Ringe rørleggeren", "2027-01-01", "2027-01-10", "");
        chk("betale forsikringen i midten av januar", "Betale forsikringen", "2027-01-11", "2027-01-20", "");
        chk("levere skattemeldingen i slutten av april", "Levere skattemeldingen", "2027-04-21", "2027-04-30", "");
        chk("kjøpe nye vinterdekk før jul", "Kjøpe nye vinterdekk", "", "2026-12-23", "");
        chk("legg til at vi skal vaske vinduene i påsken", "Vaske vinduene", "2027-03-25", "2027-03-29", "");
        chk("pusse vinduer til påske", "Pusse vinduer", "", "2027-03-24", "");
        chk("rydde loftet etter nyttår", "Rydde loftet", "2027-01-02", "2027-01-15", "");
        chk("bestille Norgespris fra 1. januar", "Bestille Norgespris", "2027-01-01", "2027-01-07", "");
        chk("bestille Norgespris mellom 5. og 14. januar", "Bestille Norgespris", "2027-01-05", "2027-01-14", "");
        chk("husk at vi må bestille hotell for sommerferien før 1. mars", "Bestille hotell for sommerferien", "", "2027-02-28", "");
        chk("male gjerdet i løpet av sommeren", "Male gjerdet", "2027-06-01", "2027-08-31", "");
        chk("vaske bilen i løpet av uka", "Vaske bilen", "2026-12-15", "2026-12-20", "");
        chk("møte i uke 3", "Møte", "2027-01-18", "2027-01-24", "");
        chk("vaske terrassen en dag i mai", "Vaske terrassen", "2027-05-01", "2027-05-31", "");
        chk("middag hos mamma på søndag klokka halv sju", "Middag hos mamma", "", "2026-12-20T18:30", "");
        chk("ringe Per kvart over åtte i morgen", "Ringe Per", "", "2026-12-16T08:15", "");
        chk("ringe Per klokka kvart på ni", "Ringe Per", "", "2026-12-15T08:45", "");
        chk("hente pakke klokka sju i kveld", "Hente pakke", "", "2026-12-15T19:00", "");
        chk("vaske badet en gang i uka", "Vaske badet", "2026-12-15", "2026-12-20", "FREQ=WEEKLY;BYDAY=SU");
        chk("vanne plantene to ganger i uka", "Vanne plantene", "", "2026-12-17", "FREQ=WEEKLY;BYDAY=MO,TH");
        chk("bytte filter to ganger i året", "Bytte filter", "2026-12-01", "2026-12-31", "FREQ=MONTHLY;INTERVAL=6;BYMONTHDAY=-1");
        chk("rense sluk hvert kvartal", "Rense sluk", "2026-12-01", "2026-12-31", "FREQ=MONTHLY;INTERVAL=3;BYMONTHDAY=-1");
        chk("ta ut søpla hver tirsdag kveld", "Ta ut søpla", "", "2026-12-15", "FREQ=WEEKLY;BYDAY=TU");
        chk("klippe plenen hver uke fra mai til september", "Klippe plenen", "", "2027-05-01", "FREQ=WEEKLY;BYMONTH=5,6,7,8,9;BYDAY=SA");
        let t = "2026-12-15".parse().unwrap();
        assert!(parse("at hver mandag", t, &[]).title.is_empty());
        assert!(parse("at hver mandag", t, &[]).unsure);
        assert!(!parse("rydde garasjen i januar", t, &[]).unsure);
        assert!(parse("rydde garasjen tre uker før påske", t, &[]).unsure);
        assert_eq!(parse("rydde garasjen rundt den tolvte", t, &[]).title, "Rydde garasjen");
        assert!(parse("fotballtrening på lørdag kl 10", t, &[]).event);
        assert!(!parse("handle til bursdag innen 1. februar", t, &[]).event);
    }

    #[test]
    fn paske_regnes_riktig() {
        for (y, d) in [(2026, "2026-04-05"), (2027, "2027-03-28"), (2028, "2028-04-16"), (2030, "2030-04-21")] {
            assert_eq!(easter(y).to_string(), d);
        }
    }

    #[test]
    fn taler_ikke_krasjer() {
        for s in ["", " ", "i", "hver", "den", "om", "kl", "klokka halv", "i løpet av", "mellom", "fra", "uke", "uke 99", "fem på halv", "kvart over", "to ganger i", "før jul før påske", "mellom 31. og 1. februar", "fra 30. til 2. mars", "i begynnelsen av", "etter nyttår 2027", "3.", "32. mars", "hver 0. dag", "31.2.2027", "på i til", "é ø 🎄 i dag", "neste", "99999999999 dager etter sist", "kl 25:99", "kl ø1.23", "1234 ørå"] {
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

