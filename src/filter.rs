//! Filter queries: `(today | overdue) & #Work & !@waiting`.
//!
//! `&` and, `|` or, `!` not, parentheses, and `,` for several lists in one filter.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};

use crate::api::{Project, Section, Task};
use crate::dates;

#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    And(Box<Query>, Box<Query>),
    Or(Box<Query>, Box<Query>),
    Not(Box<Query>),
    Term(Term),
}

/// A day, or a moment of one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub day: NaiveDate,
    pub time: Option<NaiveTime>,
}

impl Moment {
    fn day(day: NaiveDate) -> Self {
        Self { day, time: None }
    }

    fn at(moment: NaiveDateTime) -> Self {
        Self { day: moment.date(), time: Some(moment.time()) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    On(Moment),
    Before(Moment),
    After(Moment),
}

impl When {
    fn holds(self, date: Option<Moment>) -> bool {
        let Some(date) = date else { return false };
        // A task for the whole day is neither before nor after a moment of that day.
        let same_day = |m: Moment, test: fn(&NaiveTime, &NaiveTime) -> bool| {
            date.day == m.day
                && matches!((date.time, m.time), (Some(a), Some(b)) if test(&a, &b))
        };
        match self {
            Self::On(m) => date.day == m.day && (m.time.is_none() || date.time == m.time),
            Self::Before(m) => date.day < m.day || same_day(m, NaiveTime::lt),
            Self::After(m) => date.day > m.day || same_day(m, NaiveTime::gt),
        }
    }
}

/// Whose tasks: `me` and `others` are known; other people's names are not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Who {
    Me,
    Others,
    Anyone,
}

impl Who {
    fn is(self, user: Option<&str>, me: Option<&str>) -> bool {
        match self {
            Self::Me => user.is_some() && user == me,
            Self::Others => user.is_some() && user != me,
            Self::Anyone => user.is_some(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    All,
    Overdue,
    NoDate,
    NoTime,
    Recurring,
    Subtask,
    /// Due within the next days, today included, or within the past ones when negative.
    NextDays(i64),
    /// By date only.
    Date(When),
    /// By date, and by deadline for a task without a date.
    Due(When),
    Deadline(When),
    NoDeadline,
    Added(When),
    /// API priority: 4 is P1.
    Priority(u8),
    Label(String),
    NoLabels,
    Project { name: String, nested: bool },
    Section(String),
    NoSection,
    AssignedTo(Who),
    AddedBy(Who),
    Shared,
    /// Its name starts with `* `: a note among the tasks.
    Uncompletable,
    Search(String),
}

/// What a query is matched against.
pub struct Context<'a> {
    pub projects: &'a [Project],
    pub sections: &'a [Section],
    pub today: NaiveDate,
    /// The id of the user signed in.
    pub user: Option<&'a str>,
}

/// Splits a filter into its comma-separated lists, each parsed.
pub fn parse_lists(text: &str, today: NaiveDate) -> Result<Vec<(String, Query)>, String> {
    let mut lists = Vec::new();
    for part in split_unescaped(text, ',') {
        let part = part.trim();
        if part.is_empty() {
            return Err("Empty query between commas".to_owned());
        }
        lists.push((part.to_owned(), parse(part, today)?));
    }
    Ok(lists)
}

fn split_unescaped(text: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in text.chars() {
        if c == separator && !escaped {
            parts.push(String::new());
            continue;
        }
        escaped = c == '\\' && !escaped;
        parts.last_mut().expect("never empty").push(c);
    }
    parts
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    And,
    Or,
    Not,
    Open,
    Close,
    Word(String),
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, tokens: &mut Vec<Token>| {
        let trimmed = word.split_whitespace().collect::<Vec<_>>().join(" ");
        if !trimmed.is_empty() {
            tokens.push(Token::Word(trimmed));
        }
        word.clear();
    };
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let token = match c {
            '&' => Token::And,
            '|' => Token::Or,
            '!' => Token::Not,
            '(' => Token::Open,
            ')' => Token::Close,
            '\\' => {
                word.extend(chars.next());
                continue;
            }
            c => {
                word.push(c);
                continue;
            }
        };
        flush(&mut word, &mut tokens);
        tokens.push(token);
    }
    flush(&mut word, &mut tokens);
    tokens
}

pub fn parse(text: &str, today: NaiveDate) -> Result<Query, String> {
    let tokens = tokenize(text);
    if tokens.is_empty() {
        return Err("Enter a query".to_owned());
    }
    let mut parser = Parser { tokens, at: 0, today };
    let query = parser.or()?;
    match parser.peek() {
        None => Ok(query),
        Some(Token::Close) => Err("Unexpected )".to_owned()),
        Some(_) => Err("Join conditions with & or |".to_owned()),
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    today: NaiveDate,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn take(&mut self, token: &Token) -> bool {
        let found = self.peek() == Some(token);
        self.at += usize::from(found);
        found
    }

    fn or(&mut self) -> Result<Query, String> {
        let mut left = self.and()?;
        while self.take(&Token::Or) {
            left = Query::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Query, String> {
        let mut left = self.not()?;
        while self.take(&Token::And) {
            left = Query::And(Box::new(left), Box::new(self.not()?));
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Query, String> {
        if self.take(&Token::Not) {
            return Ok(Query::Not(Box::new(self.not()?)));
        }
        if self.take(&Token::Open) {
            let inner = self.or()?;
            return if self.take(&Token::Close) {
                Ok(inner)
            } else {
                Err("Missing )".to_owned())
            };
        }
        match self.tokens.get(self.at).cloned() {
            Some(Token::Word(word)) => {
                self.at += 1;
                term(&word, self.today).map(Query::Term)
            }
            _ => Err("A condition is missing".to_owned()),
        }
    }
}

fn term(word: &str, today: NaiveDate) -> Result<Term, String> {
    let lower = word.to_lowercase();
    if let Some(label) = word.strip_prefix('@') {
        return Ok(Term::Label(label.to_owned()));
    }
    if let Some(name) = word.strip_prefix("##") {
        return Ok(Term::Project { name: name.trim().to_owned(), nested: true });
    }
    if let Some(name) = word.strip_prefix('#') {
        return Ok(Term::Project { name: name.trim().to_owned(), nested: false });
    }
    if let Some(name) = word.strip_prefix('/') {
        return Ok(Term::Section(name.trim().to_owned()));
    }
    if let Some((key, value)) = lower.split_once(':') {
        let value = value.trim();
        if key.trim() == "search" {
            return Ok(Term::Search(value.to_owned()));
        }
        return dated(key.trim(), value, today);
    }
    let days = lower
        .strip_prefix("next ")
        .unwrap_or(&lower)
        .strip_suffix(" days")
        .and_then(|n| n.parse().ok())
        .or((lower == "1 day" || lower == "next 1 day").then_some(1));
    if let Some(n) = days {
        return Ok(Term::NextDays(n));
    }
    Ok(match lower.as_str() {
        "all" | "view all" => Term::All,
        "overdue" | "over due" | "od" => Term::Overdue,
        "no date" | "no due date" => Term::NoDate,
        "no time" => Term::NoTime,
        "recurring" => Term::Recurring,
        "subtask" => Term::Subtask,
        "no deadline" => Term::NoDeadline,
        "no labels" | "no label" => Term::NoLabels,
        "no section" => Term::NoSection,
        "assigned" => Term::AssignedTo(Who::Anyone),
        "shared" => Term::Shared,
        "uncompletable" => Term::Uncompletable,
        "p1" | "priority 1" => Term::Priority(4),
        "p2" | "priority 2" => Term::Priority(3),
        "p3" | "priority 3" => Term::Priority(2),
        "p4" | "priority 4" | "no priority" => Term::Priority(1),
        other => match dates::parse_due(other, today) {
            Some(due) if due.recurrence.is_none() => {
                Term::Due(When::On(Moment { day: due.date, time: due.time }))
            }
            _ => return Err(format!("\u{201c}{word}\u{201d} is not a condition I know")),
        },
    })
}

fn dated(key: &str, value: &str, today: NaiveDate) -> Result<Term, String> {
    let who = || match value {
        "me" => Ok(Who::Me),
        "others" => Ok(Who::Others),
        _ => Err("Only \u{201c}me\u{201d} and \u{201c}others\u{201d} work here".to_owned()),
    };
    match key {
        "assigned to" => return who().map(Term::AssignedTo),
        "added by" => return who().map(Term::AddedBy),
        "assigned by" | "workspace" => {
            return Err(format!("\u{201c}{key}:\u{201d} works only in Todoist itself"));
        }
        _ => {}
    }
    let day = moment(value, today).ok_or_else(|| format!("\u{201c}{value}\u{201d} is not a date"))?;
    let (field, when) = match key.rsplit_once(' ') {
        Some((field, "before")) => (field, When::Before(day)),
        Some((field, "after")) => (field, When::After(day)),
        _ => (key, When::On(day)),
    };
    match field {
        "date" => Ok(Term::Date(when)),
        "due" => Ok(Term::Due(when)),
        "deadline" => Ok(Term::Deadline(when)),
        "created" | "added" => Ok(Term::Added(when)),
        _ => Err(format!("\u{201c}{key}:\u{201d} is not a condition I know")),
    }
}

/// `-3 days`, `+2 weeks`, `+1 month`
fn relative(value: &str, today: NaiveDate) -> Option<NaiveDate> {
    let (sign, rest) = match value.split_at_checked(1)? {
        ("-", rest) => (-1, rest),
        ("+", rest) => (1, rest),
        _ => return None,
    };
    let (n, unit) = rest.trim().split_once(' ')?;
    let n = n.parse::<i32>().ok()?;
    match unit {
        "day" | "days" => today.checked_add_signed(Duration::days(i64::from(sign * n))),
        "week" | "weeks" => today.checked_add_signed(Duration::days(i64::from(sign * n) * 7)),
        "month" | "months" if sign < 0 => today.checked_sub_months(chrono::Months::new(n.unsigned_abs())),
        "month" | "months" => today.checked_add_months(chrono::Months::new(n.unsigned_abs())),
        _ => None,
    }
}

/// The moment it is, on `today`.
fn now(today: NaiveDate) -> NaiveDateTime {
    today.and_time(Local::now().time())
}

/// What may follow `before:`, `after:` or `date:`.
fn moment(value: &str, today: NaiveDate) -> Option<Moment> {
    // "in 1 minute", "+4 hours"
    let ahead = value.strip_prefix("in ").or_else(|| value.strip_prefix('+')).unwrap_or("");
    if let Some((n, unit)) = ahead.trim().split_once(' ')
        && let Ok(n) = n.parse::<i64>()
    {
        match unit {
            "minute" | "minutes" | "min" => return Some(Moment::at(now(today) + Duration::minutes(n))),
            "hour" | "hours" => return Some(Moment::at(now(today) + Duration::hours(n))),
            _ => {}
        }
    }
    // "1 week after next week"
    if let Some((offset, from)) = value.split_once(" after ") {
        return relative(&format!("+{offset}"), moment(from, today)?.day).map(Moment::day);
    }
    if value == "first day" {
        let next = today + chrono::Months::new(1);
        return next.with_day(1).map(Moment::day);
    }
    if value.starts_with(['+', '-']) {
        return relative(value, today).map(Moment::day);
    }
    dates::parse_due(value, today).map(|due| Moment { day: due.date, time: due.time })
}

fn day(text: Option<&str>) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text?.get(..10)?, "%Y-%m-%d").ok()
}

/// `*` in `pattern` stands for any text; case is ignored.
fn wildcard(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = pattern.split('*').collect();
    let [first, middle @ .., last] = parts.as_slice() else {
        return pattern == text;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    for part in middle {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

impl Query {
    pub fn matches(&self, task: &Task, cx: &Context<'_>) -> bool {
        match self {
            Self::And(a, b) => a.matches(task, cx) && b.matches(task, cx),
            Self::Or(a, b) => a.matches(task, cx) || b.matches(task, cx),
            Self::Not(q) => !q.matches(task, cx),
            Self::Term(term) => term.matches(task, cx),
        }
    }
}

impl Term {
    fn matches(&self, task: &Task, cx: &Context<'_>) -> bool {
        let time = task.due_time().and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok());
        let date = day(task.due_date_ymd()).map(|day| Moment { day, time });
        let deadline = day(task.deadline_date_ymd()).map(Moment::day);
        let due = date.or(deadline);
        let project = || cx.projects.iter().find(|p| p.id == task.project_id);
        match self {
            Self::All => true,
            Self::Overdue => due.is_some_and(|d| d.day < cx.today),
            Self::NoDate => date.is_none(),
            Self::NoTime => due.is_some() && time.is_none(),
            Self::Recurring => task.due.as_ref().is_some_and(|d| d.is_recurring),
            Self::Subtask => task.parent_id.is_some(),
            Self::NextDays(n) => {
                let other = cx.today + Duration::days(*n);
                due.is_some_and(|d| d.day >= cx.today.min(other) && d.day < cx.today.max(other))
            }
            Self::Date(when) => when.holds(date),
            Self::Due(when) => when.holds(due),
            Self::Deadline(when) => when.holds(deadline),
            Self::NoDeadline => deadline.is_none(),
            Self::Added(when) => when.holds(day(task.added_at.as_deref()).map(Moment::day)),
            Self::Priority(p) => task.priority == *p,
            Self::Label(name) => task.labels.iter().any(|l| wildcard(name, l)),
            Self::NoLabels => task.labels.is_empty(),
            Self::Project { name, nested: false } => {
                project().is_some_and(|p| wildcard(name, &p.name))
            }
            Self::Project { name, nested: true } => {
                let mut at = project();
                // A cycle in the data must not hang the app.
                for _ in 0..cx.projects.len() {
                    match at {
                        Some(p) if wildcard(name, &p.name) => return true,
                        Some(p) => {
                            at = p
                                .parent_id
                                .as_ref()
                                .and_then(|id| cx.projects.iter().find(|q| q.id == *id));
                        }
                        None => return false,
                    }
                }
                false
            }
            Self::Section(name) => task.section_id.as_ref().is_some_and(|id| {
                cx.sections
                    .iter()
                    .any(|s| s.id == *id && wildcard(name, &s.name))
            }),
            Self::NoSection => task.section_id.is_none(),
            Self::AssignedTo(who) => who.is(task.responsible_uid.as_deref(), cx.user),
            Self::AddedBy(who) => who.is(task.added_by_uid.as_deref(), cx.user),
            Self::Shared => project().is_some_and(|p| p.is_shared),
            Self::Uncompletable => task.is_note(),
            // Every word, in any order.
            Self::Search(text) => {
                let content = task.content.to_lowercase();
                text.split_whitespace().all(|word| content.contains(word))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn matching(query: &str) -> Vec<String> {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let projects: Vec<Project> = serde_json::from_value(json!([
            {"id": "work", "name": "Work"},
            {"id": "site", "name": "Site", "parent_id": "work"},
            {"id": "home", "name": "Home & Garden", "is_shared": true},
        ]))
        .unwrap();
        let sections: Vec<Section> = serde_json::from_value(json!([
            {"id": "s1", "project_id": "work", "name": "Doing"},
        ]))
        .unwrap();
        let tasks: Vec<Task> = serde_json::from_value(json!([
            {"id": "late", "project_id": "work", "content": "Send invoice", "priority": 4,
             "due": {"date": "2026-12-20"}, "added_at": "2026-12-01T08:00:00Z"},
            {"id": "today", "project_id": "work", "section_id": "s1", "content": "Call Budi", "priority": 3,
             "labels": ["phone", "waiting"], "due": {"date": "2026-12-29T09:00:00", "is_recurring": true}},
            {"id": "soon", "project_id": "site", "content": "Ship page", "parent_id": "late",
             "due": {"date": "2027-01-02"}, "deadline": {"date": "2027-01-04"}, "labels": ["home-office"]},
            {"id": "someday", "project_id": "home", "content": "Plant tree", "responsible_uid": "u1"},
        ]))
        .unwrap();
        let cx = Context { projects: &projects, sections: &sections, today, user: Some("u1") };
        let query = parse(query, today).unwrap();
        tasks
            .iter()
            .filter(|t| query.matches(t, &cx))
            .map(|t| t.id.clone())
            .collect()
    }

    #[test]
    fn matches_each_condition() {
        for (query, expected) in [
            ("all", vec!["late", "today", "soon", "someday"]),
            ("today", vec!["today"]),
            ("overdue", vec!["late"]),
            ("no date", vec!["someday"]),
            ("7 days", vec!["today", "soon"]),
            ("next 3 days", vec!["today"]),
            ("p1", vec!["late"]),
            ("no priority", vec!["soon", "someday"]),
            ("recurring", vec!["today"]),
            ("subtask", vec!["soon"]),
            ("@phone", vec!["today"]),
            ("@home*", vec!["soon"]),
            ("no labels", vec!["late", "someday"]),
            ("#Work", vec!["late", "today"]),
            ("##work", vec!["late", "today", "soon"]),
            (r"#Home \& Garden", vec!["someday"]),
            ("/Doing", vec!["today"]),
            ("search: call", vec!["today"]),
            ("due before: today", vec!["late"]),
            ("date after: jan 1", vec!["soon"]),
            ("deadline: jan 4", vec!["soon"]),
            ("created before: -7 days", vec!["late"]),
            ("!no time", vec!["today", "someday"]),
        ] {
            assert_eq!(matching(query), expected, "{query}");
        }
    }

    #[test]
    fn combines_conditions_with_the_usual_precedence() {
        assert_eq!(matching("today | overdue & p1"), ["late", "today"]);
        assert_eq!(matching("(today | overdue) & p1"), ["late"]);
        assert_eq!(matching("!(#Work | no date)"), ["soon"]);
        assert_eq!(matching("#Work & !@waiting"), ["late"]);
    }

    #[test]
    fn follows_the_documented_meanings() {
        for (query, expected) in [
            // `due` falls back to the deadline, `date` does not.
            ("due: jan 4", vec![]),
            ("date: jan 2", vec!["soon"]),
            ("search: invoice send", vec!["late"]),
            ("-10 days", vec!["late"]),
            ("today & due before: today at 2pm", vec!["today"]),
            ("today & due before: today at 8:30", vec![]),
            ("date before: 5/5", vec!["late", "today", "soon"]),
            ("date before: first day", vec!["late", "today"]),
            ("(date: next week | date after: next week) & date before: 1 week after next week", vec![]),
            // Only tasks with a date can lack a time.
            ("no time", vec!["late", "soon"]),
            ("assigned", vec!["someday"]),
            ("assigned to: me", vec!["someday"]),
            ("!assigned to: others", vec!["late", "today", "soon", "someday"]),
            ("shared", vec!["someday"]),
            ("uncompletable", vec![]),
        ] {
            assert_eq!(matching(query), expected, "{query}");
        }
    }

    #[test]
    fn explains_what_is_wrong() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        for (query, message) in [
            ("", "Enter a query"),
            ("(today", "Missing )"),
            ("today)", "Unexpected )"),
            ("today &", "A condition is missing"),
            ("p1 (today)", "Join conditions with & or |"),
            ("bananas", "\u{201c}bananas\u{201d} is not a condition I know"),
            ("due before: bananas", "\u{201c}bananas\u{201d} is not a date"),
        ] {
            assert_eq!(parse(query, today).unwrap_err(), message, "{query}");
        }
        assert!(parse_lists("today, , p1", today).is_err());
        assert_eq!(parse_lists("today, p1 & #Work", today).unwrap().len(), 2);
    }
}
