//! What the kernel knows about a process, and tables of numbers.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nix::time::clock_getcpuclockid;
use nix::unistd::Pid;
use wt_interop::log::Outcome;

/// What a process has used since it started.
pub struct Used {
    at: Instant,
    cpu: Duration,
    /// How often each of its threads went to sleep, which is how often something woke it up.
    sleeps: HashMap<PathBuf, u64>,
}

impl Used {
    fn wake_ups_since(&self, before: &Used) -> u64 {
        let now = self
            .sleeps
            .iter()
            .map(|(thread, sleeps)| sleeps - before.sleeps.get(thread).unwrap_or(&0));
        // One that ended took its number with it. It had to wake up for that.
        let ended = before
            .sleeps
            .keys()
            .filter(|thread| !self.sleeps.contains_key(*thread));
        now.sum::<u64>() + ended.count() as u64
    }
}

pub fn used(pid: i32) -> Outcome<Used> {
    // `/proc/<pid>/stat` counts in hundredths of a second, which is more than we use in a minute.
    let clock = clock_getcpuclockid(Pid::from_raw(pid)).and_then(|clock| clock.now());
    let mut sleeps = HashMap::new();
    for thread in fs::read_dir(format!("/proc/{pid}/task")).map_err(|e| e.to_string())? {
        let status = thread.map_err(|e| e.to_string())?.path().join("status");
        // It can end in between.
        if let Some(number) = number_in(&status, "voluntary_ctxt_switches:") {
            sleeps.insert(status, number);
        }
    }
    Ok(Used {
        at: Instant::now(),
        cpu: clock.map_err(|e| e.to_string())?.into(),
        sleeps,
    })
}

fn threads(pid: i32) -> Outcome<u64> {
    let status = format!("/proc/{pid}/status");
    number_in(Path::new(&status), "Threads:").ok_or(format!("no threads in {status}"))
}

/// In the kernel's kB, which are 1024 bytes.
struct Memory {
    /// Everything it has in memory.
    resident: u64,
    /// The same, with what it shares with other programs divided among them.
    proportional: u64,
    /// What it wrote itself, also the part that was moved out of memory because others needed the room.
    own: u64,
}

fn memory(pid: i32) -> Outcome<Memory> {
    let rollup = format!("/proc/{pid}/smaps_rollup");
    let kb = |name| number_in(Path::new(&rollup), name).ok_or(format!("no {name} in {rollup}"));
    Ok(Memory {
        resident: kb("Rss:")?,
        proportional: kb("Pss:")?,
        own: kb("Anonymous:")? + kb("Swap:")?,
    })
}

fn number_in(file: &Path, name: &str) -> Option<u64> {
    let text = fs::read_to_string(file).ok()?;
    let line = text.lines().find_map(|line| line.strip_prefix(name))?;
    line.split_whitespace().next()?.parse().ok()
}

pub fn load() -> f64 {
    let text = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let first = text.split(' ').next().and_then(|load| load.parse().ok());
    first.unwrap_or(f64::NAN)
}

/// Every number that was measured, under its name.
#[derive(Default)]
pub struct Table {
    rows: Vec<Row>,
}

struct Row {
    name: String,
    unit: &'static str,
    numbers: Vec<f64>,
}

impl Table {
    pub fn add(&mut self, name: &str, unit: &'static str, number: f64) {
        match self.rows.iter_mut().find(|row| row.name == name) {
            Some(row) => row.numbers.push(number),
            None => self.rows.push(Row {
                name: name.to_owned(),
                unit,
                numbers: vec![number],
            }),
        }
    }

    pub fn add_time(&mut self, name: &str, time: Duration) {
        self.add(name, "ms", time.as_secs_f64() * 1000.0);
    }

    /// What a process did since `before`, and the memory it has now.
    pub fn add_process(&mut self, name: &str, pid: i32, before: &Used) -> Outcome {
        let (now, memory) = (used(pid)?, memory(pid)?);
        let seconds = (now.at - before.at).as_secs_f64();
        let mb = |kb: u64| kb as f64 * 1024.0 / 1e6;
        self.add(
            &format!("{name}: memory, PSS"),
            "MB",
            mb(memory.proportional),
        );
        self.add(&format!("{name}: memory, RSS"), "MB", mb(memory.resident));
        self.add(&format!("{name}: memory, its own"), "MB", mb(memory.own));
        let cpu = (now.cpu - before.cpu).as_secs_f64();
        self.add(
            &format!("{name}: processor"),
            "% of a core",
            cpu / seconds * 100.0,
        );
        let wake_ups = now.wake_ups_since(before) as f64;
        self.add(&format!("{name}: wake-ups"), "a second", wake_ups / seconds);
        self.add(&format!("{name}: threads"), "", threads(pid)? as f64);
        Ok(())
    }

    pub fn print(&self) {
        println!("| | median | lowest | highest | times |\n|---|---|---|---|---|");
        for row in &self.rows {
            let (lowest, median, highest) = row.spread();
            println!(
                "| {} | **{}**{}{} | {} | {} | {} |",
                row.name,
                short(median),
                if row.unit.is_empty() { "" } else { " " },
                row.unit,
                short(lowest),
                short(highest),
                row.numbers.len()
            );
        }
    }

    /// Some rows next to what they should stay below: a name, what comes on top outside of this measurement, and the aim.
    pub fn print_aims(&self, aims: &[(&str, f64, f64)]) {
        println!("| | aim, below | median | highest | |\n|---|---|---|---|---|");
        for (name, on_top, aim) in aims {
            let Some(row) = self.rows.iter().find(|row| row.name == *name) else {
                continue;
            };
            let (_, median, highest) = row.spread();
            let (median, highest) = (median + on_top, highest + on_top);
            println!(
                "| {name} | {aim} {} | **{}** | {} | {} |",
                row.unit,
                short(median),
                short(highest),
                if median < *aim { "yes" } else { "**no**" }
            );
        }
    }
}

impl Row {
    /// The lowest, the median and the highest. A row starts with its first number, so there is one.
    fn spread(&self) -> (f64, f64, f64) {
        let mut numbers = self.numbers.clone();
        numbers.sort_by(f64::total_cmp);
        let last = numbers.len() - 1;
        let median = f64::midpoint(numbers[last / 2], numbers[last.div_ceil(2)]);
        (numbers[0], median, numbers[last])
    }
}

/// Three digits say enough.
fn short(number: f64) -> String {
    match number.abs() {
        n if n.fract() == 0.0 => format!("{number:.0}"),
        n if n >= 100.0 => format!("{number:.0}"),
        n if n >= 10.0 => format!("{number:.1}"),
        n if n >= 1.0 => format!("{number:.2}"),
        _ => format!("{number:.3}"),
    }
}
