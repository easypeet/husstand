//! Lagring og forretningsregler. Alt ligger i én SQLite-fil.

use crate::parse;
use crate::recur::{self, Freq, Rule, DAYS, MONTHS};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug)]
pub enum Error {
    Bad(String),
    NotFound(&'static str),
    Forbidden,
    Db(rusqlite::Error),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}
pub type Res<T> = Result<T, Error>;
fn bad<T>(s: impl Into<String>) -> Res<T> {
    Err(Error::Bad(s.into()))
}

pub struct Db {
    c: Connection,
    /// Øker for hver endring, så klientene vet når de må hente på nytt.
    pub rev: u64,
}

/// Den som spør. `user` mangler for rene systemkall, som bare ser felles lister.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub user: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub owner_id: Option<i64>,
    pub shared: bool,
    pub color: String,
    pub open: i64,
}

#[derive(Debug, Clone)]
struct Raw {
    id: i64,
    list_id: i64,
    title: String,
    notes: String,
    kind: String,
    start: Option<NaiveDate>,
    due: Option<NaiveDate>,
    time: Option<NaiveTime>,
    rrule: Option<String>,
    after: bool,
    status: String,
    changed_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: i64,
    pub list_id: i64,
    pub list: String,
    pub shared: bool,
    pub title: String,
    pub notes: String,
    pub kind: String,
    pub start: Option<String>,
    pub due: Option<String>,
    pub due_text: String,
    pub rrule: Option<String>,
    pub recurrence_mode: &'static str,
    pub repeat_text: String,
    pub status: String,
    /// forfalt | idag | uke | aktiv | senere | uten | ferdig
    pub bucket: &'static str,
    pub overdue: bool,
    pub days_late: i64,
    /// Siste fullføring
    pub last_done: Option<String>,
    pub last_done_by: Option<String>,
    /// Neste frist dersom den hukes av nå
    pub next_text: Option<String>,
    pub completion_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskIn {
    pub list_id: Option<i64>,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub kind: Option<String>,
    #[serde(deserialize_with = "some")]
    pub start: Option<Option<String>>,
    #[serde(deserialize_with = "some")]
    pub due: Option<Option<String>>,
    #[serde(deserialize_with = "some")]
    pub rrule: Option<Option<String>>,
    pub recurrence_mode: Option<String>,
}

/// Skiller mellom «feltet mangler» og «feltet er null».
fn some<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(|v| Some(v.filter(|s| !s.trim().is_empty())))
}

/// Tolking fra en språkmodell. Det som er gyldig, går foran den vanlige tolkingen.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Hint {
    pub title: Option<String>,
    pub date: Option<String>,
    pub time: Option<String>,
    pub start: Option<String>,
    pub repeat: Option<String>,
    pub after_done: Option<bool>,
    pub list: Option<String>,
    pub kind: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ListIn {
    pub name: Option<String>,
    pub shared: Option<bool>,
    pub color: Option<String>,
}

const COLORS: [&str; 6] = ["blue", "green", "orange", "purple", "pink", "gray"];

const SCHEMA: &str = "
CREATE TABLE users(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, ha_user_id TEXT NOT NULL UNIQUE);
CREATE TABLE lists(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, owner_id INTEGER REFERENCES users(id),
  color TEXT NOT NULL DEFAULT 'blue', created_at TEXT NOT NULL);
CREATE TABLE tasks(
  id INTEGER PRIMARY KEY, list_id INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
  title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT 'task',
  start_date TEXT, due TEXT, due_time TEXT, rrule TEXT,
  recurrence_mode TEXT NOT NULL DEFAULT 'fixed', status TEXT NOT NULL DEFAULT 'open',
  created_at TEXT NOT NULL, created_by INTEGER REFERENCES users(id), changed_at TEXT NOT NULL);
CREATE INDEX tasks_open ON tasks(status, list_id);
CREATE TABLE completions(
  id INTEGER PRIMARY KEY, task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  user_id INTEGER REFERENCES users(id), completed_at TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'done',
  prev_start TEXT, prev_due TEXT);
CREATE INDEX completions_task ON completions(task_id, id);
CREATE INDEX completions_time ON completions(completed_at);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA user_version=1;
";

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}
fn stamp(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn parse_due(s: &str) -> Res<(NaiveDate, Option<NaiveTime>)> {
    let s = s.trim();
    if let Ok(d) = s.parse::<NaiveDate>() {
        return Ok((d, None));
    }
    for f in ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(s, f) {
            return Ok((t.date(), Some(t.time())));
        }
    }
    bad("Ugyldig dato")
}

fn check_year(d: NaiveDate) -> Res<NaiveDate> {
    if (2000..2200).contains(&d.year()) { Ok(d) } else { bad("Datoen er utenfor det som støttes") }
}

/// «i dag», «i morgen», «fredag 18. des», «3. mars 2027»
pub fn nice_date(d: NaiveDate, today: NaiveDate) -> String {
    let diff = (d - today).num_days();
    let m = MONTHS[d.month0() as usize];
    match diff {
        0 => "i dag".into(),
        1 => "i morgen".into(),
        -1 => "i går".into(),
        2..=6 => format!("{} {}. {m}", DAYS[d.weekday().num_days_from_monday() as usize], d.day()),
        _ if d.year() == today.year() || (0..120).contains(&diff) => format!("{}. {m}", d.day()),
        _ => format!("{}. {m} {}", d.day(), d.year()),
    }
}

fn when_text(start: Option<NaiveDate>, due: NaiveDate, time: Option<NaiveTime>, today: NaiveDate) -> String {
    if recur::is_month_window(start, due) {
        let s = start.unwrap();
        let y = if due.year() != today.year() { format!(" {}", due.year()) } else { String::new() };
        return if (s.year(), s.month()) == (due.year(), due.month()) {
            format!("i {}{y}", MONTHS[due.month0() as usize])
        } else {
            format!("{}–{}{y}", MONTHS[s.month0() as usize], MONTHS[due.month0() as usize])
        };
    }
    let mut t = nice_date(due, today);
    if let Some(c) = time {
        t += &c.format(" kl. %H:%M").to_string();
    }
    t
}

fn raw(r: &Row) -> rusqlite::Result<Raw> {
    let date = |i| r.get::<_, Option<String>>(i).map(|s| s.and_then(|s| s.parse().ok()));
    Ok(Raw {
        id: r.get(0)?,
        list_id: r.get(1)?,
        title: r.get(2)?,
        notes: r.get(3)?,
        kind: r.get(4)?,
        start: date(5)?,
        due: date(6)?,
        time: r.get::<_, Option<String>>(7)?.and_then(|s| NaiveTime::parse_from_str(&s, "%H:%M").ok()),
        rrule: r.get(8)?,
        after: r.get::<_, String>(9)? == "after_completion",
        status: r.get(10)?,
        changed_at: r.get(11)?,
    })
}
const COLS: &str = "t.id,t.list_id,t.title,t.notes,t.kind,t.start_date,t.due,t.due_time,t.rrule,t.recurrence_mode,t.status,t.changed_at";

impl Raw {
    fn rule(&self) -> Option<Rule> {
        self.rrule.as_deref().and_then(|r| Rule::parse(r).ok())
    }
    fn overdue(&self, now: NaiveDateTime) -> bool {
        if self.status != "open" || self.kind == "event" {
            return false;
        }
        match (self.due, self.time) {
            (Some(d), Some(t)) => d.and_time(t) < now,
            (Some(d), None) => d < now.date(),
            _ => false,
        }
    }
    fn bucket(&self, now: NaiveDateTime) -> &'static str {
        let today = now.date();
        if self.status != "open" {
            return "ferdig";
        }
        if self.overdue(now) {
            return "forfalt";
        }
        let Some(due) = self.due else { return "uten" };
        let sunday = today + Duration::days(6 - today.weekday().num_days_from_monday() as i64);
        if due <= today {
            "idag"
        } else if due <= sunday {
            "uke"
        } else if self.start.is_some_and(|s| s <= today) {
            "aktiv"
        } else {
            "senere"
        }
    }
}

impl Db {
    pub fn open(path: &str) -> Res<Db> {
        let c = Connection::open(path)?;
        c.execute_batch(
            "PRAGMA busy_timeout=5000; PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON; PRAGMA cache_size=-512;",
        )?;
        // Byttet til WAL venter ikke på andre av seg selv, så vi prøver igjen.
        let mut tries = 0;
        while let Err(e) = c.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())) {
            tries += 1;
            if tries > 100 {
                return Err(e.into());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // IMMEDIATE: bare én prosess oppretter tabellene, og alt eller ingenting blir lagret.
        c.execute_batch("BEGIN IMMEDIATE")?;
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v == 0 {
            c.execute_batch(SCHEMA)?;
            c.execute("INSERT INTO lists(name,color,created_at) VALUES('Felles','blue',?)", [stamp(now())])?;
            c.execute("INSERT INTO lists(name,color,created_at) VALUES('Hage','green',?)", [stamp(now())])?;
        }
        c.execute_batch("COMMIT")?;
        Ok(Db { c, rev: 1 })
    }

    /// Lagrer verdien hvis den mangler, og returnerer den som gjelder.
    pub fn setting_or(&self, k: &str, v: &str) -> Res<String> {
        self.c.execute("INSERT OR IGNORE INTO settings VALUES(?,?)", [k, v])?;
        Ok(self.c.query_row("SELECT value FROM settings WHERE key=?", [k], |r| r.get(0))?)
    }

    // ---- Brukere ----

    pub fn user(&mut self, ha_id: &str, name: &str) -> Res<i64> {
        let name = name.trim();
        let found: Option<(i64, String)> = self
            .c
            .query_row("SELECT id,name FROM users WHERE ha_user_id=?", [ha_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((id, old)) = found {
            if !name.is_empty() && old != name {
                self.c.execute("UPDATE users SET name=? WHERE id=?", params![name, id])?;
                self.rev += 1;
            }
            return Ok(id);
        }
        let name = if name.is_empty() { "Ukjent" } else { name };
        self.c.execute("INSERT INTO users(name,ha_user_id) VALUES(?,?)", [name, ha_id])?;
        let id = self.c.last_insert_rowid();
        // Alle får én egen, privat liste fra start.
        self.c.execute(
            "INSERT INTO lists(name,owner_id,color,created_at) VALUES('Min liste',?,'purple',?)",
            params![id, stamp(now())],
        )?;
        self.rev += 1;
        Ok(id)
    }

    pub fn users(&self) -> Res<Vec<Value>> {
        let mut q = self.c.prepare("SELECT id,name,ha_user_id FROM users ORDER BY id")?;
        let v = q
            .query_map([], |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "ha_user_id": r.get::<_, String>(2)?}))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    // ---- Lister ----

    pub fn lists(&self, who: &Who) -> Res<Vec<List>> {
        let mut q = self.c.prepare(
            "SELECT id,name,owner_id,color,
                    (SELECT count(*) FROM tasks WHERE list_id=lists.id AND status='open')
             FROM lists WHERE owner_id IS NULL OR owner_id=? ORDER BY owner_id IS NOT NULL, id",
        )?;
        let v = q
            .query_map([who.user.unwrap_or(-1)], |r| {
                let owner: Option<i64> = r.get(2)?;
                Ok(List {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    owner_id: owner,
                    shared: owner.is_none(),
                    color: r.get(3)?,
                    open: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    fn my_list(&self, who: &Who, id: i64) -> Res<List> {
        self.lists(who)?.into_iter().find(|l| l.id == id).ok_or(Error::NotFound("Fant ikke listen"))
    }

    pub fn save_list(&mut self, who: &Who, id: Option<i64>, i: ListIn) -> Res<List> {
        let old = id.map(|id| self.my_list(who, id)).transpose()?;
        let name = match (&i.name, &old) {
            (Some(n), _) if n.trim().is_empty() || n.chars().count() > 60 => return bad("Listen må ha et navn på 1–60 tegn"),
            (Some(n), _) => n.trim().to_string(),
            (None, Some(o)) => o.name.clone(),
            _ => return bad("Listen må ha et navn"),
        };
        let color = i.color.or(old.as_ref().map(|o| o.color.clone())).unwrap_or("blue".into());
        if !COLORS.contains(&color.as_str()) {
            return bad("Ukjent farge");
        }
        let shared = i.shared.or(old.as_ref().map(|o| o.shared)).unwrap_or(true);
        let owner = match (shared, old.as_ref().and_then(|o| o.owner_id).or(who.user)) {
            (true, _) => None,
            (false, Some(u)) => Some(u),
            (false, None) => return Err(Error::Forbidden),
        };
        let id = match id {
            Some(id) => {
                self.c.execute("UPDATE lists SET name=?,color=?,owner_id=? WHERE id=?", params![name, color, owner, id])?;
                id
            }
            None => {
                self.c.execute(
                    "INSERT INTO lists(name,color,owner_id,created_at) VALUES(?,?,?,?)",
                    params![name, color, owner, stamp(now())],
                )?;
                self.c.last_insert_rowid()
            }
        };
        self.rev += 1;
        self.my_list(who, id)
    }

    pub fn delete_list(&mut self, who: &Who, id: i64) -> Res<()> {
        let l = self.my_list(who, id)?;
        if l.shared && self.lists(who)?.iter().filter(|x| x.shared).count() < 2 {
            return bad("Dere må ha minst én felles liste");
        }
        self.c.execute("DELETE FROM lists WHERE id=?", [id])?;
        self.rev += 1;
        Ok(())
    }

    // ---- Oppgaver ----

    fn view(&self, t: Raw, now: NaiveDateTime, lists: &[List]) -> Res<Task> {
        let today = now.date();
        let l = lists.iter().find(|l| l.id == t.list_id);
        let last: Option<(i64, String, Option<String>)> = self
            .c
            .prepare_cached(
                "SELECT c.id,c.completed_at,u.name FROM completions c LEFT JOIN users u ON u.id=c.user_id
                 WHERE c.task_id=? AND c.kind='done' ORDER BY c.id DESC LIMIT 1",
            )?
            .query_row([t.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let rule = t.rule();
        let next_text = match (&rule, t.due) {
            (Some(r), Some(d)) if t.status == "open" => recur::advance(r, t.after, t.start, d, today)
                .map(|(s, d)| when_text(s, d, t.time, today)),
            _ => None,
        };
        Ok(Task {
            list: l.map(|l| l.name.clone()).unwrap_or_default(),
            shared: l.is_some_and(|l| l.shared),
            bucket: t.bucket(now),
            overdue: t.overdue(now),
            days_late: t.due.filter(|_| t.overdue(now)).map(|d| (today - d).num_days()).unwrap_or(0),
            due_text: t.due.map(|d| when_text(t.start, d, t.time, today)).unwrap_or_default(),
            repeat_text: rule.map(|r| recur::describe_window(&r, t.after, t.start, t.due)).unwrap_or_default(),
            due: t.due.map(|d| match t.time {
                Some(c) => d.and_time(c).format("%Y-%m-%dT%H:%M").to_string(),
                None => d.to_string(),
            }),
            start: t.start.map(|d| d.to_string()),
            id: t.id,
            list_id: t.list_id,
            title: t.title,
            notes: t.notes,
            kind: t.kind,
            rrule: t.rrule,
            recurrence_mode: if t.after { "after_completion" } else { "fixed" },
            status: t.status,
            completion_id: last.as_ref().map(|l| l.0),
            last_done: last.as_ref().map(|l| l.1.clone()),
            last_done_by: last.and_then(|l| l.2),
            next_text,
        })
    }

    /// Avtaler som er over, forsvinner av seg selv eller flyttes til neste gang.
    pub fn roll_events(&mut self, now: NaiveDateTime) -> Res<()> {
        let old: Vec<Raw> = {
            let mut q = self.c.prepare_cached(&format!(
                "SELECT {COLS} FROM tasks t WHERE t.status='open' AND t.kind='event' AND t.due IS NOT NULL AND t.due<=?"
            ))?;
            let v = q.query_map([now.date().to_string()], raw)?.collect::<Result<_, _>>()?;
            v
        };
        for t in old {
            let due = t.due.unwrap();
            // En avtale med klokkeslett blir stående én time etter start.
            let over = match t.time {
                Some(c) => due.and_time(c) + Duration::hours(1) <= now,
                None => due < now.date(),
            };
            if !over {
                continue;
            }
            let yesterday = now.date() - Duration::days(1);
            let since = if due == now.date() { due } else { yesterday.max(due) };
            match t.rule().and_then(|r| recur::advance(&r, false, t.start, due, since)) {
                Some((s, d)) => self.c.execute(
                    "UPDATE tasks SET start_date=?,due=? WHERE id=?",
                    params![s.map(|s| s.to_string()), d.to_string(), t.id],
                )?,
                None => self.c.execute("UPDATE tasks SET status='past' WHERE id=?", [t.id])?,
            };
            self.rev += 1;
        }
        Ok(())
    }

    pub fn tasks(&self, who: &Who, now: NaiveDateTime) -> Res<Vec<Task>> {
        let lists = self.lists(who)?;
        let mut q = self.c.prepare_cached(&format!(
            "SELECT {COLS} FROM tasks t JOIN lists l ON l.id=t.list_id
             WHERE t.status='open' AND (l.owner_id IS NULL OR l.owner_id=?)
             ORDER BY t.due IS NULL, t.due, t.due_time IS NULL, t.due_time, t.id"
        ))?;
        let v: Vec<Raw> = q.query_map([who.user.unwrap_or(-1)], raw)?.collect::<Result<_, _>>()?;
        v.into_iter().map(|t| self.view(t, now, &lists)).collect()
    }

    /// Engangsoppgaver som er huket av nylig, så de kan angres.
    pub fn recently_done(&self, who: &Who, now: NaiveDateTime) -> Res<Vec<Task>> {
        let lists = self.lists(who)?;
        let mut q = self.c.prepare_cached(&format!(
            "SELECT {COLS} FROM tasks t JOIN lists l ON l.id=t.list_id
             WHERE t.status='done' AND t.changed_at>=? AND (l.owner_id IS NULL OR l.owner_id=?)
             ORDER BY t.changed_at DESC LIMIT 50"
        ))?;
        let since = stamp(now - Duration::days(7));
        let v: Vec<Raw> = q.query_map(params![since, who.user.unwrap_or(-1)], raw)?.collect::<Result<_, _>>()?;
        v.into_iter().map(|t| self.view(t, now, &lists)).collect()
    }

    fn my_task(&self, who: &Who, id: i64) -> Res<Raw> {
        self.c
            .query_row(
                &format!(
                    "SELECT {COLS} FROM tasks t JOIN lists l ON l.id=t.list_id
                     WHERE t.id=? AND (l.owner_id IS NULL OR l.owner_id=?)"
                ),
                params![id, who.user.unwrap_or(-1)],
                raw,
            )
            .optional()?
            .ok_or(Error::NotFound("Fant ikke oppgaven"))
    }

    pub fn task(&self, who: &Who, id: i64, now: NaiveDateTime) -> Res<Task> {
        let t = self.my_task(who, id)?;
        self.view(t, now, &self.lists(who)?)
    }

    pub fn save_task(&mut self, who: &Who, id: Option<i64>, i: TaskIn, now: NaiveDateTime) -> Res<Task> {
        let mut t = match id {
            Some(id) => self.my_task(who, id)?,
            None => Raw {
                id: 0,
                list_id: 0,
                title: String::new(),
                notes: String::new(),
                kind: "task".into(),
                start: None,
                due: None,
                time: None,
                rrule: None,
                after: false,
                status: "open".into(),
                changed_at: String::new(),
            },
        };
        if let Some(l) = i.list_id {
            t.list_id = self.my_list(who, l)?.id;
        } else if id.is_none() {
            t.list_id = self.default_list(who)?;
        }
        if let Some(x) = i.title {
            t.title = x.trim().to_string();
        }
        if t.title.is_empty() || t.title.chars().count() > 200 {
            return bad("Oppgaven må ha en tittel på 1–200 tegn");
        }
        if let Some(x) = i.notes {
            if x.chars().count() > 5000 {
                return bad("Notatet er for langt");
            }
            t.notes = x;
        }
        if let Some(k) = i.kind {
            if k != "task" && k != "event" {
                return bad("Ukjent type");
            }
            t.kind = k;
        }
        let due_changed = i.due.is_some();
        if let Some(d) = i.due {
            match d {
                Some(d) => {
                    let (d, c) = parse_due(&d)?;
                    t.due = Some(check_year(d)?);
                    t.time = c;
                }
                None => {
                    t.due = None;
                    t.time = None;
                }
            }
        }
        if let Some(s) = i.start {
            t.start = s.map(|s| parse_due(&s).and_then(|d| check_year(d.0))).transpose()?;
        }
        if let Some(m) = i.recurrence_mode {
            t.after = match m.as_str() {
                "fixed" => false,
                "after_completion" => true,
                _ => return bad("Ukjent gjentakelsestype"),
            };
        }
        let rule_changed = i.rrule.is_some();
        if let Some(r) = i.rrule {
            t.rrule = r.map(|r| Rule::parse(&r).map(|r| r.to_rrule())).transpose().map_err(Error::Bad)?;
        }
        if t.due.is_none() {
            if t.rrule.is_some() {
                if !due_changed {
                    t.due = Some(now.date());
                } else {
                    return bad("En oppgave som gjentas, må ha en frist");
                }
            } else if t.start.is_some() {
                return bad("«Synlig fra» krever at oppgaven også har en frist");
            }
        }
        if matches!((t.start, t.due), (Some(s), Some(d)) if s > d) {
            return bad("«Synlig fra» kan ikke være etter fristen");
        }
        if t.kind == "event" && t.due.is_none() {
            return bad("En avtale må ha en dato");
        }
        if let (Some(r), Some(d)) = (t.rule(), t.due) {
            if !t.after {
                let mut r = r;
                // Ny frist uten ny regel: la regelen følge etter, f.eks. fra onsdag til torsdag.
                if due_changed && !rule_changed && !r.matches(d, d) {
                    if r.freq == Freq::Weekly && r.byday.len() == 1 {
                        r.byday.clear();
                    } else if matches!(r.freq, Freq::Monthly | Freq::Yearly) {
                        r.byday.clear();
                        r.bymonthday.clear();
                        if r.freq == Freq::Yearly {
                            r.bymonth.clear();
                        }
                    }
                }
                // «Hele juni»: følg månedsslutten, også når måneden har 28 eller 31 dager.
                if recur::is_month_window(t.start, d)
                    && matches!(r.freq, Freq::Monthly | Freq::Yearly)
                    && r.byday.is_empty()
                {
                    r.bymonthday = vec![-1];
                }
                let r = r.anchored(d);
                if r.next_after(d, d).is_none() {
                    return bad("Denne gjentakelsen treffer aldri en dato");
                }
                t.rrule = Some(r.to_rrule());
            }
        }
        t.changed_at = stamp(now);
        let time = t.time.map(|c| c.format("%H:%M").to_string());
        let p = params![
            t.list_id,
            t.title,
            t.notes,
            t.kind,
            t.start.map(|d| d.to_string()),
            t.due.map(|d| d.to_string()),
            time,
            t.rrule,
            if t.after { "after_completion" } else { "fixed" },
            t.changed_at,
            if t.id == 0 { who.user } else { Some(t.id) },
        ];
        let id = if t.id == 0 {
            self.c.execute(
                "INSERT INTO tasks(list_id,title,notes,kind,start_date,due,due_time,rrule,recurrence_mode,changed_at,created_by,created_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?10)",
                p,
            )?;
            self.c.last_insert_rowid()
        } else {
            self.c.execute(
                "UPDATE tasks SET list_id=?1,title=?2,notes=?3,kind=?4,start_date=?5,due=?6,due_time=?7,rrule=?8,
                 recurrence_mode=?9,changed_at=?10 WHERE id=?11",
                p,
            )?;
            t.id
        };
        self.rev += 1;
        self.task(who, id, now)
    }

    fn default_list(&self, who: &Who) -> Res<i64> {
        self.lists(who)?.iter().find(|l| l.shared).map(|l| l.id).ok_or(Error::NotFound("Fant ingen felles liste"))
    }

    pub fn delete_task(&mut self, who: &Who, id: i64) -> Res<()> {
        self.my_task(who, id)?;
        self.c.execute("DELETE FROM tasks WHERE id=?", [id])?;
        self.rev += 1;
        Ok(())
    }

    /// Huker av (`done`) eller hopper over (`skip`). `expect` hindrer dobbelt avhuking når to trykker samtidig.
    pub fn complete(&mut self, who: &Who, id: i64, kind: &str, expect: Option<&str>, now: NaiveDateTime) -> Res<Task> {
        let t = self.my_task(who, id)?;
        if t.status != "open" {
            return self.task(who, id, now);
        }
        if let Some(e) = expect {
            if parse_due(e).ok().map(|d| d.0) != t.due {
                return self.task(who, id, now);
            }
        }
        let rule = t.rule();
        if kind == "skip" && rule.is_none() {
            return bad("Bare oppgaver som gjentas, kan hoppes over");
        }
        let next = match (&rule, t.due) {
            (Some(r), Some(d)) => recur::advance(r, t.after, t.start, d, now.date()),
            _ => None,
        };
        let tx = self.c.transaction()?;
        tx.execute(
            "INSERT INTO completions(task_id,user_id,completed_at,kind,prev_start,prev_due) VALUES(?,?,?,?,?,?)",
            params![id, who.user, stamp(now), kind, t.start.map(|d| d.to_string()), t.due.map(|d| d.to_string())],
        )?;
        match next {
            Some((s, d)) => tx.execute(
                "UPDATE tasks SET start_date=?,due=?,changed_at=? WHERE id=?",
                params![s.map(|s| s.to_string()), d.to_string(), stamp(now), id],
            )?,
            None => tx.execute("UPDATE tasks SET status='done',changed_at=? WHERE id=?", params![stamp(now), id])?,
        };
        tx.commit()?;
        self.rev += 1;
        self.task(who, id, now)
    }

    /// Angrer siste avhuking og setter fristen tilbake.
    pub fn undo(&mut self, who: &Who, id: i64, now: NaiveDateTime) -> Res<Task> {
        self.my_task(who, id)?;
        let last: Option<(i64, Option<String>, Option<String>)> = self
            .c
            .query_row(
                "SELECT id,prev_start,prev_due FROM completions WHERE task_id=? ORDER BY id DESC LIMIT 1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let tx = self.c.transaction()?;
        if let Some((cid, s, d)) = last {
            tx.execute("DELETE FROM completions WHERE id=?", [cid])?;
            tx.execute("UPDATE tasks SET status='open',start_date=?,due=?,changed_at=? WHERE id=?", params![s, d, stamp(now), id])?;
        } else {
            tx.execute("UPDATE tasks SET status='open',changed_at=? WHERE id=?", params![stamp(now), id])?;
        }
        tx.commit()?;
        self.rev += 1;
        self.task(who, id, now)
    }

    pub fn history(&self, who: &Who, limit: i64) -> Res<Vec<Value>> {
        let mut q = self.c.prepare_cached(
            "SELECT c.id,t.id,t.title,u.name,c.completed_at,c.kind,c.prev_due,l.name
             FROM completions c JOIN tasks t ON t.id=c.task_id JOIN lists l ON l.id=t.list_id
             LEFT JOIN users u ON u.id=c.user_id
             WHERE l.owner_id IS NULL OR l.owner_id=? ORDER BY c.completed_at DESC, c.id DESC LIMIT ?",
        )?;
        let v = q
            .query_map(params![who.user.unwrap_or(-1), limit.clamp(1, 500)], |r| {
                let at: String = r.get(4)?;
                let due: Option<String> = r.get(6)?;
                let late = match (at.get(..10).and_then(|d| d.parse::<NaiveDate>().ok()), due.as_ref().and_then(|d| d.parse::<NaiveDate>().ok())) {
                    (Some(a), Some(d)) => (a - d).num_days().max(0),
                    _ => 0,
                };
                Ok(json!({"id": r.get::<_, i64>(0)?, "task_id": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?,
                    "user": r.get::<_, Option<String>>(3)?, "at": at, "kind": r.get::<_, String>(5)?,
                    "due": due, "days_late": late, "list": r.get::<_, String>(7)?}))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Årshjulet: oppgaver som kommer igjen hvert år, per måned.
    pub fn year(&self, who: &Who, now: NaiveDateTime) -> Res<Vec<Vec<Value>>> {
        let mut out = vec![vec![]; 12];
        for t in self.tasks(who, now)? {
            let Some(r) = t.rrule.as_deref().and_then(|r| Rule::parse(r).ok()) else { continue };
            if r.freq != Freq::Yearly {
                continue;
            }
            let start = t.start.as_ref().and_then(|s| s.parse::<NaiveDate>().ok());
            let due = t.due.as_ref().and_then(|d| parse_due(d).ok()).map(|d| d.0);
            let m = start.or(due).map(|d| d.month0() as usize).unwrap_or(0);
            out[m].push(json!({"id": t.id, "title": t.title, "day": due.filter(|_| start.is_none()).map(|d| d.day())}));
        }
        Ok(out)
    }

    /// Forekomster i et tidsrom, til kalenderen i Home Assistant.
    pub fn calendar(&self, who: &Who, from: NaiveDate, to: NaiveDate, now: NaiveDateTime) -> Res<Vec<Value>> {
        let mut out = vec![];
        if to <= from || (to - from).num_days() > 800 {
            return bad("Ugyldig tidsrom");
        }
        for t in self.tasks(who, now)? {
            let Some((mut due, time)) = t.due.as_ref().and_then(|d| parse_due(d).ok()) else { continue };
            let mut start: Option<NaiveDate> = t.start.as_ref().and_then(|s| s.parse().ok());
            let rule = t.rrule.as_deref().and_then(|r| Rule::parse(r).ok());
            let after = t.recurrence_mode == "after_completion";
            for _ in 0..400 {
                let s = start.unwrap_or(due);
                if s >= to {
                    break;
                }
                if due >= from {
                    out.push(json!({"id": t.id, "title": t.title, "notes": t.notes, "list": t.list, "kind": t.kind,
                        "start": s.to_string(), "end": due.to_string(),
                        "time": time.map(|c| c.format("%H:%M").to_string())}));
                }
                // «Etter sist» vet vi ikke neste dato for før oppgaven er gjort.
                match rule.as_ref().filter(|_| !after).and_then(|r| recur::advance(r, false, start, due, due)) {
                    Some((s, d)) => (start, due) = (s, d),
                    None => break,
                }
            }
        }
        out.sort_by(|a, b| a["start"].as_str().cmp(&b["start"].as_str()));
        Ok(out)
    }

    // ---- Tale og hurtigtekst ----

    pub fn quick(&mut self, who: &Who, text: &str, list_id: Option<i64>, dry: bool, hint: Option<Hint>, now: NaiveDateTime) -> Res<Value> {
        if text.chars().count() > 300 {
            return bad("Teksten er for lang");
        }
        let mut lists = self.lists(who)?;
        let seen = lists.len();
        // Hver persons egen liste kan nevnes ved navn, «på Julies liste», også av de andre i huset.
        let mut owners: Vec<i64> = Vec::new();
        {
            let mut q = self.c.prepare(
                "SELECT l.id,l.name,l.color,u.id,u.name FROM lists l JOIN users u ON u.id=l.owner_id
                 WHERE l.id=(SELECT min(id) FROM lists WHERE owner_id=u.id) ORDER BY u.id",
            )?;
            let rows = q.query_map([], |r| {
                Ok((
                    List { id: r.get(0)?, name: format!("{} sin liste", r.get::<_, String>(4)?), owner_id: Some(r.get(3)?), shared: false, color: r.get(2)?, open: 0 },
                    r.get::<_, i64>(3)?,
                ))
            })?;
            for row in rows {
                let (l, u) = row?;
                owners.push(u);
                lists.push(l);
            }
        }
        let names: Vec<String> = lists.iter().map(|l| l.name.clone()).collect();
        let mut p = parse::parse(text, now.date(), &names);
        if let Some(h) = hint {
            apply_hint(&mut p, h, now.date(), &names);
        }
        // En annens liste: lagres som om eieren la den inn, men med deg som forfatter.
        if who.user.is_none() && p.list.is_some_and(|i| i >= seen) {
            p.list = None;
        }
        let owner = p.list.filter(|&i| i >= seen).map(|i| owners[i - seen]);
        let other = owner.filter(|&u| Some(u) != who.user);
        if owner.is_some() && other.is_none() {
            // «min liste» sagt med navnet ditt
            p.list = lists[..seen].iter().position(|l| l.owner_id == who.user && who.user.is_some());
        }
        let lists = lists;
        // Ingen liste nevnt: vedlikehold går til «Huset» og hagearbeid til «Hage», om de listene finnes.
        if p.list.is_none() && list_id.is_none() {
            if let Some(name) = topic(&p.title) {
                p.list = lists[..seen].iter().position(|l| l.shared && l.name.eq_ignore_ascii_case(name));
            }
        }
        let list = p
            .list
            .map(|i| &lists[i])
            .or_else(|| lists.iter().find(|l| Some(l.id) == list_id))
            .or_else(|| lists.iter().find(|l| l.shared))
            .ok_or(Error::NotFound("Fant ingen liste"))?;
        if let Some(d) = p.due {
            check_year(d)?;
        }
        let when = p.due.map(|d| when_text(p.start, d, p.time, now.date())).unwrap_or_default();
        let repeat = p
            .rrule
            .as_deref()
            .and_then(|r| Rule::parse(r).ok())
            .map(|r| recur::describe_window(&r, p.after_completion, p.start, p.due))
            .unwrap_or_default();
        if dry {
            return Ok(json!({"title": p.title, "when": when, "repeat": repeat, "list": list.name, "kind": if p.event {"event"} else {"task"}, "unsure": p.unsure, "lists": names}));
        }
        if p.title.is_empty() {
            return bad("Jeg fikk ikke med meg hva som skal gjøres. Si det gjerne på nytt");
        }
        let due = p.due.map(|d| match p.time {
            Some(c) => d.and_time(c).format("%Y-%m-%dT%H:%M").to_string(),
            None => d.to_string(),
        });
        let as_owner = Who { user: other };
        let t = self.save_task(
            if other.is_some() { &as_owner } else { who },
            None,
            TaskIn {
                list_id: Some(list.id),
                title: Some(p.title),
                kind: Some(if p.event { "event" } else { "task" }.into()),
                start: Some(p.start.map(|d| d.to_string())),
                due: Some(due),
                rrule: Some(p.rrule),
                recurrence_mode: Some(if p.after_completion { "after_completion" } else { "fixed" }.into()),
                notes: None,
            },
            now,
        )?;
        if other.is_some() {
            self.c.execute("UPDATE tasks SET created_by=? WHERE id=?", params![who.user, t.id])?;
        }
        let mut say = format!("Lagt til {}", t.title);
        if !when.is_empty() {
            say += &format!(", {}", speak_date(&when));
        }
        if !repeat.is_empty() {
            say += &format!(", {}", speak_date(&repeat.to_lowercase()));
        }
        if let Some(n) = list.name.strip_suffix(" sin liste").filter(|_| other.is_some()) {
            say += &format!(", på lista til {n}");
        } else if list.name != "Felles" {
            say += &format!(", på lista {}", list.name);
        }
        Ok(json!({"speech": say + ".", "task": t}))
    }

    pub fn done_by_text(&mut self, who: &Who, text: &str, now: NaiveDateTime) -> Res<Value> {
        let mut v: Vec<(f64, Task)> = self
            .tasks(who, now)?
            .into_iter()
            .filter(|t| t.kind == "task")
            .map(|t| {
                // Det som haster, vinner når to oppgaver ligner.
                let near = match t.bucket {
                    "forfalt" | "idag" => 0.04,
                    "uke" | "aktiv" => 0.02,
                    _ => 0.0,
                };
                let s = parse::score(text, &t.title);
                (if s > 0.0 { s + near } else { 0.0 }, t)
            })
            .filter(|x| x.0 >= 0.5)
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        if v.is_empty() {
            return Ok(json!({"ok": false, "speech": format!("Jeg fant ingen oppgave som ligner på «{}».", text.trim())}));
        }
        if v.len() > 1 && v[0].0 - v[1].0 < 0.03 {
            let names: Vec<&str> = v.iter().take(3).map(|x| x.1.title.as_str()).collect();
            let q = names.join(", eller ");
            return Ok(json!({"ok": false, "speech": format!("Mente du {q}? Si hele navnet, så krysser jeg av."), "candidates": names}));
        }
        let id = v[0].1.id;
        let t = self.complete(who, id, "done", None, now)?;
        let mut say = format!("Fint, {} er gjort", t.title);
        if t.status == "open" {
            say += &format!(". Neste gang er {}", speak_date(&t.due_text));
        }
        Ok(json!({"ok": true, "speech": say + ".", "task": t}))
    }

    /// «Hva må vi gjøre i dag?»
    pub fn agenda(&self, who: &Who, period: &str, now: NaiveDateTime) -> Res<Value> {
        let all = self.tasks(who, now)?;
        let pick = |b: &str| all.iter().filter(|t| t.bucket == b).collect::<Vec<_>>();
        let names = |v: &[&Task]| {
            let mut n: Vec<String> = v
                .iter()
                .take(6)
                .map(|t| match t.due.as_ref().and_then(|d| d.get(11..16)) {
                    Some(c) if t.kind == "event" => format!("{} klokka {}", t.title, c.trim_start_matches('0')),
                    _ => t.title.clone(),
                })
                .collect();
            if v.len() > 6 {
                n.push(format!("{} til", v.len() - 6));
            }
            recur::list(&n.iter().map(|s| s.as_str()).collect::<Vec<_>>())
        };
        let (late, today, week) = (pick("forfalt"), pick("idag"), pick("uke"));
        let mut s = vec![];
        if !late.is_empty() {
            s.push(format!("{} over fristen: {}.", if late.len() == 1 { "Én oppgave er".into() } else { format!("{} oppgaver er", late.len()) }, names(&late)));
        }
        if period != "forfalt" {
            s.push(if today.is_empty() { "Ingenting står på planen i dag.".into() } else { format!("I dag: {}.", names(&today)) });
        }
        if period == "uke" && !week.is_empty() {
            s.push(format!("Resten av uka: {}.", names(&week)));
        }
        if s.is_empty() {
            s.push("Ingenting er over fristen. Bra jobba!".into());
        }
        Ok(json!({"speech": s.join(" ")}))
    }

    pub fn state(&mut self, who: &Who, now: NaiveDateTime) -> Res<Value> {
        self.roll_events(now)?;
        let tasks = self.tasks(who, now)?;
        let count = |b: &str| tasks.iter().filter(|t| t.bucket == b).count();
        Ok(json!({
            "rev": self.rev,
            "today": now.date().to_string(),
            "now": stamp(now),
            "counts": {"overdue": count("forfalt"), "today": count("idag"), "week": count("uke")},
            "lists": self.lists(who)?,
            "done": self.recently_done(who, now)?,
            "tasks": tasks,
        }))
    }
}

/// Hvilken felles liste en oppgave hører hjemme på, ut fra ordene i tittelen.
fn topic(title: &str) -> Option<&'static str> {
    const HAGE: &[&str] = &[
        "hage", "plen", "gress", "beskjær", "gjødsl", "rose", "hekk", "bed", "løv", "ugress", "frukttre", "epletre",
        "pæretre", "plomme", "morell", "kirsebær", "rips", "bjørnebær", "solbær", "busk", "kompost", "frø",
        "drivhus", "plenklipper", "robotklipper", "tulipan", "løk i bedet",
    ];
    const HUSET: &[&str] = &[
        "filter", "takrenne", "nedløp", "røykvarsler", "brannslukk", "varmepumpe", "avfukter", "sluk", "ventilasjon",
        "pipe", "piper", "feier", "taket", "takstein", "kjeller", "loft", "jordfeil", "sikringsskap", "varmtvann",
        "bereder", "vannlås", "utekran", "kran", "fuge", "silikon", "male", "maling", "beis", "vegg", "kledning",
        "vindu", "dør", "panel", "radon", "fukt", "lekkasje", "vannmåler", "elbilladder", "huset", "hus ",
    ];
    let t = format!("{} ", title.to_lowercase());
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(HAGE) {
        Some("Hage")
    } else if has(HUSET) {
        Some("Huset")
    } else {
        None
    }
}

fn apply_hint(p: &mut parse::Parsed, h: Hint, today: NaiveDate, lists: &[String]) {
    let ok_date = |s: &Option<String>| {
        s.as_deref()
            .and_then(|d| d.trim().get(..10)?.parse::<NaiveDate>().ok())
            .filter(|d| *d >= today - Duration::days(1) && *d <= today + Duration::days(5 * 366))
    };
    if let Some(t) = h.title.as_deref().map(str::trim).filter(|t| !t.is_empty() && t.chars().count() <= 200) {
        let mut c = t.chars();
        p.title = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    }
    if let Some(d) = ok_date(&h.date) {
        p.due = Some(d);
        p.time = h.time.as_deref().and_then(|t| NaiveTime::parse_from_str(t.trim(), "%H:%M").ok());
        p.start = ok_date(&h.start).filter(|s| *s < d && p.time.is_none());
    }
    if let Some(r) = h.repeat.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        if let (Ok(rule), Some(due)) = (Rule::parse(r), p.due.or(Some(today))) {
            let after = h.after_done.unwrap_or(false);
            let rule = if after { rule } else { rule.anchored(due) };
            if after || rule.next_after(due, due).is_some() {
                p.rrule = Some(rule.to_rrule());
                p.after_completion = after;
                p.due = Some(due);
            }
        }
    } else if h.date.is_some() {
        p.rrule = None;
        p.after_completion = false;
    }
    if let Some(l) = h.list.as_deref().map(|l| l.trim().to_lowercase()) {
        if let Some(i) = lists.iter().position(|x| x.to_lowercase() == l) {
            p.list = Some(i);
        }
    }
    if let Some(k) = h.kind.as_deref() {
        p.event = k == "event" && p.due.is_some();
    }
}

fn speak_date(s: &str) -> String {
    s.replace("kl.", "klokka").replace('–', " til ").replace(" · ", " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    fn setup() -> (Db, Who, Who, Who) {
        let mut d = Db::open(":memory:").unwrap();
        let a = d.user("a", "Petter").unwrap();
        let b = d.user("b", "Julie").unwrap();
        (d, Who { user: Some(a) }, Who { user: Some(b) }, Who::default())
    }
    const T: &str = "2026-12-15 12:00";

    #[test]
    fn avhuking_historikk_og_angring() {
        let (mut d, p, j, _) = setup();
        let t = d.quick(&p, "vanne plantene hver onsdag", None, false, None, at(T)).unwrap();
        let id = t["task"]["id"].as_i64().unwrap();
        let x = d.complete(&j, id, "done", None, at("2026-12-16 09:00")).unwrap();
        assert_eq!((x.due.as_deref(), x.last_done_by.as_deref(), x.status.as_str()), (Some("2026-12-23"), Some("Julie"), "open"));
        // To som trykker samtidig på samme frist, teller én gang
        let y = d.complete(&p, id, "done", Some("2026-12-16"), at("2026-12-16 09:00")).unwrap();
        assert_eq!(y.due.as_deref(), Some("2026-12-23"));
        assert_eq!(d.history(&p, 10).unwrap().len(), 1);
        let z = d.undo(&p, id, at("2026-12-16 09:01")).unwrap();
        assert_eq!(z.due.as_deref(), Some("2026-12-16"));
        assert!(d.history(&p, 10).unwrap().is_empty());
    }

    #[test]
    fn huset_og_hagen_faar_sine_lister() {
        let (mut d, p, _, _) = setup();
        for n in ["Hage", "Huset"] {
            d.save_list(&p, None, ListIn { name: Some(n.into()), shared: Some(true), ..Default::default() }).unwrap();
        }
        for (s, l) in [
            ("rense takrennene i oktober", "Huset"),
            ("bytte filter i ventilasjonen", "Huset"),
            ("male vinduene i juni", "Huset"),
            ("beskjære rosene i mars", "Hage"),
            ("bestille Norgespris i januar", "Felles"),
            ("rense sluk på lista felles", "Felles"),
        ] {
            let r = d.quick(&p, s, None, false, None, at(T)).unwrap();
            assert_eq!(r["task"]["list"].as_str(), Some(l), "{s}");
        }
    }

    #[test]
    fn legge_paa_en_annens_liste() {
        let (mut d, p, j, sys) = setup();
        let r = d.quick(&p, "legg til fylle bsu konto i januar i julie sin liste", None, false, None, at(T)).unwrap();
        assert_eq!(r["speech"].as_str().unwrap(), "Lagt til Fylle bsu konto, i januar 2027, på lista til Julie.");
        let id = r["task"]["id"].as_i64().unwrap();
        assert!(d.task(&j, id, at(T)).is_ok());
        assert!(d.task(&p, id, at(T)).is_err());
        let r = d.quick(&p, "kjøpe gave på lista mi", None, false, None, at(T)).unwrap();
        assert!(d.task(&p, r["task"]["id"].as_i64().unwrap(), at(T)).is_ok());
        let r = d.quick(&p, "kjøpe blomster på Petters liste", None, false, None, at(T)).unwrap();
        assert_eq!(r["task"]["list"].as_str(), Some("Min liste"));
        // Uten innlogget bruker kan ingen legge på private lister.
        assert!(d.quick(&sys, "noe på Julies liste", None, false, None, at(T)).is_ok_and(|r| r["task"]["list"] != "Min liste"));
    }

    #[test]
    fn private_lister_er_private() {
        let (mut d, p, j, sys) = setup();
        let mine = d.lists(&p).unwrap().into_iter().find(|l| !l.shared).unwrap();
        let t = d.save_task(&p, None, TaskIn { list_id: Some(mine.id), title: Some("Gave til Julie".into()), ..Default::default() }, at(T)).unwrap();
        d.complete(&p, t.id, "done", None, at(T)).unwrap();
        for who in [&j, &sys] {
            assert!(matches!(d.task(who, t.id, at(T)), Err(Error::NotFound(_))));
            assert!(matches!(d.delete_task(who, t.id), Err(Error::NotFound(_))));
            assert!(matches!(d.undo(who, t.id, at(T)), Err(Error::NotFound(_))));
            assert!(matches!(d.delete_list(who, mine.id), Err(Error::NotFound(_))));
            assert!(d.history(who, 10).unwrap().is_empty());
            assert!(d.recently_done(who, at(T)).unwrap().is_empty());
            assert!(d.save_task(who, None, TaskIn { list_id: Some(mine.id), title: Some("x".into()), ..Default::default() }, at(T)).is_err());
            assert!(!d.done_by_text(who, "gave til julie", at(T)).unwrap()["ok"].as_bool().unwrap());
        }
        assert_eq!(d.history(&p, 10).unwrap().len(), 1);
    }

    #[test]
    fn forfalt_og_grupper() {
        let (mut d, p, _, _) = setup();
        let add = |d: &mut Db, s: &str| d.quick(&p, s, None, false, None, at("2026-12-07 12:00")).unwrap();
        for s in ["a den 14.", "b den 15.", "c den 18.", "d i desember", "e i juni", "f", "g 15.12. kl 11", "h 15.12. kl 13"] {
            add(&mut d, s);
        }
        let v = d.tasks(&p, at(T)).unwrap();
        let b: Vec<String> = v.iter().map(|t| format!("{}:{}", t.title, t.bucket)).collect();
        assert_eq!(b, ["A:forfalt", "G:forfalt", "H:idag", "B:idag", "C:uke", "D:aktiv", "E:senere", "F:uten"]);
        assert_eq!(v[0].days_late, 1);
    }

    #[test]
    fn avtaler_passerer_uten_a_mase() {
        let (mut d, p, _, _) = setup();
        d.quick(&p, "tannlegen i dag kl 10", None, false, None, at("2026-12-15 08:00")).unwrap();
        d.quick(&p, "trening hver tirsdag kl 10", None, false, None, at("2026-12-14 08:00")).unwrap();
        let s = d.state(&p, at("2026-12-15 10:30")).unwrap();
        assert_eq!(s["tasks"].as_array().unwrap().len(), 2);
        let s = d.state(&p, at("2026-12-15 11:05")).unwrap();
        let t = s["tasks"].as_array().unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0]["due"], "2026-12-22T10:00");
        assert_eq!(s["counts"]["overdue"], 0);
        // Ikke hoppe over dagens avtale etter lang tid uten bruk
        let s = d.state(&p, at("2027-01-05 08:00")).unwrap();
        assert_eq!(s["tasks"][0]["due"], "2027-01-05T10:00");
    }

    #[test]
    fn tale() {
        let (mut d, p, _, _) = setup();
        let r = d.quick(&p, "tannlegen 3. mars klokka 14", None, false, None, at(T)).unwrap();
        assert_eq!(r["speech"], "Lagt til Tannlegen, 3. mars klokka 14:00.");
        d.quick(&p, "vanne plantene 7 dager etter forrige vanning", None, false, None, at(T)).unwrap();
        let r = d.done_by_text(&p, "jeg har vannet plantene", at("2026-12-20 12:00")).unwrap();
        assert_eq!(r["speech"], "Fint, Vanne plantene er gjort. Neste gang er 27. desember.");
        d.quick(&p, "vaske bilen", None, false, None, at(T)).unwrap();
        d.quick(&p, "vaske badet", None, false, None, at(T)).unwrap();
        let r = d.done_by_text(&p, "vasket", at(T)).unwrap();
        assert_eq!(r["ok"], false);
        assert!(r["speech"].as_str().unwrap().contains("eller"));
        assert_eq!(d.done_by_text(&p, "spist middag", at(T)).unwrap()["ok"], false);
        assert!(d.agenda(&p, "idag", at(T)).unwrap()["speech"].as_str().unwrap().contains("Ingenting"));
        // Språkmodellen retter det vanlige tolkingen bommet på, men ugyldige verdier ignoreres.
        let h = Hint { title: Some("rydde garasjen".into()), date: Some("2027-01-12".into()), start: Some("2027-01-05".into()), list: Some("hage".into()), ..Default::default() };
        let r = d.quick(&p, "rydde garasjen tre uker før påske", None, false, Some(h), at(T)).unwrap();
        assert_eq!((r["task"]["title"].as_str(), r["task"]["due"].as_str(), r["task"]["start"].as_str(), r["task"]["list"].as_str()), (Some("Rydde garasjen"), Some("2027-01-12"), Some("2027-01-05"), Some("Hage")));
        let h = Hint { date: Some("1999-01-01".into()), repeat: Some("FREQ=HOURLY".into()), ..Default::default() };
        let r = d.quick(&p, "kjøpe melk i morgen", None, false, Some(h), at(T)).unwrap();
        assert_eq!((r["task"]["due"].as_str(), r["task"]["rrule"].as_str()), (Some("2026-12-16"), None));
        assert!(d.quick(&p, "at hver mandag", None, false, None, at(T)).is_err());
    }

    #[test]
    fn ny_frist_flytter_regelen() {
        let (mut d, p, _, _) = setup();
        let t = d.quick(&p, "støvsuge hver onsdag", None, false, None, at(T)).unwrap();
        let id = t["task"]["id"].as_i64().unwrap();
        let t = d.save_task(&p, Some(id), TaskIn { due: Some(Some("2026-12-17".into())), ..Default::default() }, at(T)).unwrap();
        assert_eq!(t.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=TH"));
        // Fjerne fristen på en gjentakende oppgave er ikke lov
        assert!(d.save_task(&p, Some(id), TaskIn { due: Some(None), ..Default::default() }, at(T)).is_err());
        let t = d.save_task(&p, Some(id), TaskIn { due: Some(None), rrule: Some(None), ..Default::default() }, at(T)).unwrap();
        assert_eq!((t.due, t.rrule), (None, None));
    }

    #[test]
    fn kalender_folder_ut() {
        let (mut d, p, _, _) = setup();
        d.quick(&p, "vanne hver onsdag", None, false, None, at(T)).unwrap();
        d.quick(&p, "male huset i juni", None, false, None, at(T)).unwrap();
        let v = d.calendar(&p, "2026-12-01".parse().unwrap(), "2027-01-01".parse().unwrap(), at(T)).unwrap();
        assert_eq!(v.len(), 3);
        let v = d.calendar(&p, "2027-06-10".parse().unwrap(), "2027-06-11".parse().unwrap(), at(T)).unwrap();
        assert_eq!((v.len(), v[0]["start"].as_str()), (1, Some("2027-06-01")));
    }
}
