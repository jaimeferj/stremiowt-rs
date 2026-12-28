//! Numbers as a file, limits made from them, and the table that compares both.

use std::collections::BTreeSet;
use std::fmt::Write;

use wt_protocol::{Msg, json};

use crate::situations::{Cost, Situation};

const SCHEMA: i32 = 1;
/// The size of the room in "an evening".
pub const EVENING_PEOPLE: usize = 4;
const EVENING: &str = "evening";

/// What has a limit: its key, and its title in the table.
const LIMITED: [(&str, &str); 5] = [
    ("bytes", "Bytes"),
    ("bursts", "Bursts"),
    ("connections", "Requests"),
    ("reaction", "Reaction, ms"),
    ("apart", "Apart, ms"),
];

/// One situation in a room of one size. The first name is its id.
#[derive(Debug)]
pub struct Numbers(Vec<Msg>);

fn id(situation: Situation, people: usize) -> String {
    format!("{}-{people}", situation.id())
}

fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

impl Numbers {
    pub fn of(costs: &[(Situation, usize, Cost)]) -> Self {
        let mut rows: Vec<Msg> = costs
            .iter()
            .map(|(s, p, cost)| row(id(*s, *p), cost))
            .collect();
        rows.push(evening(costs));
        Self(rows)
    }

    /// One situation per line, so that a change can be read in git.
    pub fn write(&self) -> String {
        let rows: Vec<String> = self
            .0
            .iter()
            .map(|row| format!("    {}", json::write_msg(row).expect("flat numbers")))
            .collect();
        format!(
            "{{\n  \"schemaVersion\": {SCHEMA},\n  \"situations\": [\n{}\n  ]\n}}\n",
            rows.join(",\n")
        )
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let file = json::parse_msg(text)
            .map_err(|e| e.to_string())?
            .ok_or("not an object")?;
        if number(&file, "schemaVersion") != Some(f64::from(SCHEMA)) {
            return Err(format!("schemaVersion is not {SCHEMA}"));
        }
        let rows = file.arr("situations").ok_or("no situations")?;
        let rows: Option<Vec<Msg>> = rows.iter().map(|row| row.as_obj().cloned()).collect();
        let rows = rows.ok_or("a situation is not an object")?;
        let mut ids = BTreeSet::new();
        for row in &rows {
            let id = row.str("id").ok_or("a situation has no id")?;
            if !ids.insert(id) {
                return Err(format!("{id} is there twice"));
            }
        }
        Ok(Self(rows))
    }

    fn find(&self, id: &str) -> Option<&Msg> {
        self.0.iter().find(|row| row.str("id") == Some(id))
    }

    /// Limits a little above these numbers. The evening's are tighter: they catch what gets a bit worse everywhere.
    pub fn limits(&self) -> Self {
        let rows = self.0.iter().map(|row| {
            let id = row.str("id").unwrap_or_default();
            let slack = if id == EVENING { 1.05 } else { 1.15 };
            let mut limit = Msg::new().with("id", id);
            for (key, _) in LIMITED {
                if let Some(value) = number(row, key) {
                    limit.set(key, (value * slack).ceil());
                }
            }
            limit
        });
        Self(rows.collect())
    }
}

fn number(row: &Msg, key: &str) -> Option<f64> {
    row.get(key).and_then(|v| v.to_f64().ok())
}

fn row(id: String, cost: &Cost) -> Msg {
    let mut row = Msg::new()
        .with("id", id)
        .with("bytes", (cost.sent + cost.received) as f64)
        .with("sent", cost.sent as f64)
        .with("received", cost.received as f64)
        .with("bursts", cost.bursts as f64)
        .with("connections", cost.connections as f64);
    if let Some((mean, worst)) = cost.reaction {
        row.set("reaction", tenths(mean));
        row.set("reactionWorst", tenths(worst));
    }
    row.with("apart", tenths(cost.apart.0))
        .with("apartWorst", tenths(cost.apart.1))
}

/// What a film of two hours costs each guest.
fn evening(costs: &[(Situation, usize, Cost)]) -> Msg {
    let sum = |what: fn(&Cost) -> u64| -> f64 {
        let all: f64 = costs
            .iter()
            .filter(|(_, people, _)| *people == EVENING_PEOPLE)
            .map(|(situation, _, cost)| situation.times() * what(cost) as f64)
            .sum();
        (all / (EVENING_PEOPLE - 1) as f64).round()
    };
    Msg::new()
        .with("id", EVENING)
        .with("bytes", sum(|c| c.sent + c.received))
        .with("sent", sum(|c| c.sent))
        .with("received", sum(|c| c.received))
        .with("bursts", sum(|c| c.bursts))
        .with("connections", sum(|c| c.connections))
}

/// A Markdown table, and whatever is wrong.
pub fn compare(now: &Numbers, limits: &Numbers, before: Option<&Numbers>) -> (String, Vec<String>) {
    let mut table = String::from("| Situation | People |");
    for (_, title) in LIMITED {
        let _ = write!(table, " {title} |");
    }
    table.push_str("\n|---|---:|");
    table.push_str(&"---:|".repeat(LIMITED.len()));
    table.push('\n');
    let mut wrong = Vec::new();
    for row in &now.0 {
        let id = row.str("id").unwrap_or_default();
        let limit = limits.find(id);
        if limit.is_none() {
            wrong.push(format!("{id}: has no limits"));
        }
        let before = before.and_then(|b| b.find(id));
        let (what, people) = describe(id);
        let _ = write!(table, "| {what} | {people} |");
        for (key, title) in LIMITED {
            let value = number(row, key);
            let limit = limit.and_then(|l| number(l, key));
            let _ = write!(
                table,
                " {} |",
                cell(value, limit, before.and_then(|b| number(b, key)))
            );
            match (value, limit) {
                (Some(value), Some(limit)) if value > limit => {
                    wrong.push(format!(
                        "{id}: {title} is {value}, over the limit of {limit}"
                    ));
                }
                (None, Some(_)) => wrong.push(format!("{id}: {title} was not measured")),
                (Some(_), None) if limits.find(id).is_some() => {
                    wrong.push(format!("{id}: {title} has no limit"));
                }
                _ => {}
            }
        }
        table.push('\n');
    }
    for limit in &limits.0 {
        let id = limit.str("id").unwrap_or_default();
        if now.find(id).is_none() {
            wrong.push(format!("{id}: was not measured"));
        }
    }
    (table, wrong)
}

fn describe(id: &str) -> (&str, &str) {
    if id == EVENING {
        return ("**A film of two hours, for each guest**", "4");
    }
    let (name, people) = id.rsplit_once('-').unwrap_or((id, ""));
    let known = Situation::ALL.into_iter().find(|s| s.id() == name);
    (known.map_or(name, |situation| situation.what()), people)
}

/// The number, how it changed, and a mark when it is over the limit.
fn cell(value: Option<f64>, limit: Option<f64>, before: Option<f64>) -> String {
    let Some(value) = value else {
        return "–".to_owned();
    };
    let mut text = grouped(value);
    if let Some(before) = before.filter(|b| *b > 0.0 && *b != value) {
        let _ = write!(text, " ({:+.0} %)", (value / before - 1.0) * 100.0);
    }
    if limit.is_some_and(|limit| value > limit) {
        text = format!("**{text}** ❌");
    }
    text
}

/// 1234567 as "1 234 567", with a space that does not break the line.
fn grouped(value: f64) -> String {
    let digits = format!("{value:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('\u{a0}');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(bytes: u64) -> Cost {
        Cost {
            sent: bytes / 4,
            received: bytes - bytes / 4,
            bursts: 10,
            connections: 4,
            reaction: Some((90.0, 120.0)),
            apart: (45.04, 80.0),
        }
    }

    fn numbers(bytes: u64) -> Numbers {
        let costs: Vec<_> = Situation::ALL
            .into_iter()
            .map(|situation| (situation, EVENING_PEOPLE, cost(bytes)))
            .collect();
        Numbers::of(&costs)
    }

    #[test]
    fn a_file_reads_back_as_it_was() {
        let written = numbers(3000).write();
        assert_eq!(Numbers::read(&written).unwrap().write(), written);
    }

    #[test]
    fn a_file_with_a_situation_twice_or_of_another_version_is_refused() {
        let twice = r#"{"schemaVersion":1,"situations":[{"id":"a"},{"id":"a"}]}"#;
        assert_eq!(Numbers::read(twice).unwrap_err(), "a is there twice");
        assert!(Numbers::read(r#"{"schemaVersion":2,"situations":[]}"#).is_err());
        assert!(Numbers::read("[]").is_err());
    }

    #[test]
    fn the_same_numbers_pass_and_a_fifth_more_does_not() {
        let limits = numbers(3000).limits();
        assert_eq!(compare(&numbers(3000), &limits, None).1, [""; 0]);
        let wrong = compare(&numbers(3600), &limits, None).1;
        // Every situation, and the evening.
        assert_eq!(wrong.len(), Situation::ALL.len() + 1, "{wrong:?}");
    }

    #[test]
    fn a_tenth_more_everywhere_only_shows_in_the_evening() {
        let limits = numbers(3000).limits();
        let wrong = compare(&numbers(3300), &limits, None).1;
        assert_eq!(wrong.len(), 1, "{wrong:?}");
        assert!(wrong[0].starts_with("evening: Bytes"));
    }

    #[test]
    fn what_is_missing_on_either_side_is_wrong() {
        let few = Numbers::read(r#"{"schemaVersion":1,"situations":[{"id":"join-4","bytes":1}]}"#);
        let few = few.unwrap();
        let all = numbers(3000);
        let missing = Situation::ALL.len();
        let wrong = compare(&few, &all.limits(), None).1;
        // The other seven and the evening, and four numbers of this one.
        assert_eq!(wrong.len(), missing + 4, "{wrong:?}");
        let wrong = compare(&all, &few.limits(), None).1;
        assert_eq!(
            wrong
                .iter()
                .filter(|w| w.ends_with("has no limits"))
                .count(),
            missing
        );
    }

    #[test]
    fn a_film_of_two_hours_takes_two_hours() {
        let minutes: f64 = Situation::ALL
            .iter()
            .map(|s| s.times() * s.seconds() / 60.0)
            .sum();
        assert!((minutes - 120.0).abs() < 1.5, "{minutes}");
    }

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!(grouped(1_234_567.0), "1\u{a0}234\u{a0}567");
        assert_eq!(
            cell(Some(80.0), Some(75.0), Some(100.0)),
            "**80 (-20 %)** ❌"
        );
        assert_eq!(cell(None, None, None), "–");
    }
}
