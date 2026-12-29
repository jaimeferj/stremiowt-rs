//! Runs a test in a sandbox without a network and lists every outside address it tried to reach.
//!
//! `strace` sees each connection and each datagram as the kernel does, so it does not matter which library, thread or
//! child process makes them. Without a network nothing answers: a name is seen when it is looked up, an address when
//! it is connected to.

use std::collections::BTreeSet;
use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use regex::Regex;

const INSIDE: &str = "WT_PRIVACY_INSIDE";

/// The file that says the test is over. `strace` waits for every program that was started, and `tests/bin/flatpak`
/// closes when it sees this one.
const OVER: &str = "WT_PRIVACY_OVER";

/// systemd-resolved, which looks up names outside for whoever asks here. A file socket needs no network.
const RESOLVED: &str = "/run/systemd/resolve/io.systemd.Resolve";

/// Whether the loopback interface is the only one.
pub fn is_sealed() -> bool {
    fs::read_to_string("/proc/net/dev").is_ok_and(|devices| {
        let mut names = devices
            .lines()
            .skip(2)
            .filter_map(|line| line.split(':').next())
            .map(str::trim);
        names.next() == Some("lo") && names.next().is_none()
    })
}

/// Whether [`record`] started this, so that the home, the services and the network are not the person's.
pub fn is_recorded() -> bool {
    std::env::var_os(INSIDE).is_some() && is_sealed()
}

/// Programs that must not run for real, before all others.
const STAND_INS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bin");

/// Call it first in the test called `test`, which it runs a second time in the sandbox, `scenario` only. There it
/// returns `None`, and the test has nothing left to do. Outside, it returns names, and `address:port` for what was
/// reached without one. This machine itself is left out.
///
/// Panics if the scenario fails or cannot be watched: a check that did not run must not look like one that passed.
pub fn record(test: &str, scenario: impl FnOnce()) -> Option<BTreeSet<String>> {
    if std::env::var(INSIDE).is_ok_and(|inside| inside == test) {
        assert!(is_sealed(), "refusing: there is a network");
        assert!(
            !Path::new(RESOLVED).exists(),
            "refusing: names can be looked up outside; use interop/sandbox.sh"
        );
        scenario();
        if let Some(file) = std::env::var_os(OVER) {
            fs::write(file, "").unwrap();
        }
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let (home, traces) = (dir.path().join("home"), dir.path().join("traces"));
    fs::create_dir(&home).unwrap();
    fs::create_dir(&traces).unwrap();

    for program in ["flatpak", "xdg-open"] {
        let file = Path::new(STAND_INS).join(program);
        let runs = Command::new("test").arg("-x").arg(&file).status();
        assert!(
            file.is_file() && runs.is_ok_and(|status| status.success()),
            "refusing: without {file:?} the real one would run"
        );
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::iter::once(STAND_INS.into()).chain(std::env::split_paths(&path));
    let path = std::env::join_paths(path).expect("no `:` in the folder of the checkout");

    let mut command = if is_sealed() {
        // Someone already runs all the tests in the sandbox, and one does not start inside another.
        limited("strace")
    } else {
        let mut bwrap = limited("bwrap");
        bwrap
            .args(["--dev-bind", "/", "/", "--unshare-net", "--unshare-pid"])
            .args(["--proc", "/proc", "--die-with-parent"])
            // Services of the system listen on sockets here, and some would look up a name outside for us.
            .args(["--tmpfs", "/run", "strace"]);
        bwrap
    };
    let output = command
        // A file for each thread, so that no line is cut by another.
        // The filter spares every other system call, or the rooms would be too slow for their own timings.
        .args([
            "--seccomp-bpf",
            "-ff",
            "-xx",
            "-s",
            "4096",
            "-e",
            "signal=none",
        ])
        .args(["-e", "trace=connect,sendto,sendmsg,sendmmsg", "-o"])
        .arg(traces.join("t"))
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--include-ignored"])
        .env(INSIDE, test)
        .env(OVER, dir.path().join("over"))
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env_remove("XDG_RUNTIME_DIR")
        // Nobody's: without this, the program would look for the person's own in /run/user.
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", dir.path().join("no-bus").display()),
        )
        // Names are looked up as they are, not also below the local domain.
        .env("LOCALDOMAIN", "")
        .output()
        .expect("this test needs bwrap (bubblewrap) and strace");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{test} did not work in the sandbox (needs bwrap and strace), {}:\n{said}",
        output.status
    );
    let config = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    Some(read_traces(&traces, |line| {
        contacts(line, dir.path(), &config)
    }))
}

/// What connecting to does not leave the computer.
const ON_WINDOWS: [&str; 5] = [
    // `netdev` asks the system which address it would send from, with a UDP socket that sends nothing.
    "10.254.254.254:1",
    "fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff:1",
    // Wine itself: its own server, the screen, and the disks that are plugged in.
    "socket socket",
    "socket /tmp/.X11-unix/X7",
    "socket /run/dbus/system_bus_socket",
];

/// The same for the Windows build of that test, under Wine: `interop/windows/record.sh`. Wine turns what a Windows program
/// sends into calls of Linux, so `strace` sees it too.
pub fn record_windows(test: &str) -> BTreeSet<String> {
    let traces = tempfile::tempdir().unwrap();
    let output = Command::new(crate::root().join("interop/windows/record.sh"))
        .arg(test)
        .arg(traces.path())
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{test} did not work under Wine (needs Docker), {}:\n{said}",
        output.status
    );
    read_traces(traces.path(), |line| {
        contacts_on_windows(line, traces.path())
    })
}

fn contacts_on_windows(line: &str, ours: &Path) -> Vec<String> {
    // Its only resolver is on the computer itself.
    let mut found = contacts(line, ours, "");
    if line.starts_with("connect(") {
        found.retain(|to| !ON_WINDOWS.contains(&to.as_str()));
    }
    found
}

/// `strace` waits for every process that was started, so one that is left behind would keep it for ever.
fn limited(program: &str) -> Command {
    let mut command = Command::new("timeout");
    // The rooms need over a minute on a computer with nothing else to do.
    command.args(["--verbose", "--signal=KILL", "15m", program]);
    command
}

fn read_traces(traces: &Path, contacts: impl Fn(&str) -> Vec<String>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut calls = 0;
    for file in fs::read_dir(traces).unwrap() {
        let trace = fs::read_to_string(file.unwrap().path()).unwrap();
        calls += trace.lines().count();
        seen.extend(trace.lines().flat_map(&contacts));
    }
    assert!(calls > 0, "strace saw nothing at all");
    seen
}

/// What one line of `strace` tried to reach. `resolvers` is the `resolv.conf` it ran with.
fn contacts(line: &str, ours: &Path, resolvers: &str) -> Vec<String> {
    static V4: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"sin_port=htons\((\d+)\), sin_addr=inet_addr\("([^"]*)"\)"#).unwrap()
    });
    static V6: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"sin6_port=htons\((\d+)\).*?inet_pton\(AF_INET6, "([^"]*)""#).unwrap()
    });
    static FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"sun_path=@?"([^"]*)""#).unwrap());
    static TEXT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""((?:\\x[0-9a-f]{2})*)""#).unwrap());

    let mut found = Vec::new();
    for to in V4.captures_iter(line).chain(V6.captures_iter(line)) {
        let address = String::from_utf8(bytes(&to[2])).unwrap();
        let ip: IpAddr = address.parse().unwrap();
        let local = ip.to_canonical().is_loopback() || ip.is_unspecified();
        if !local && !(&to[1] == "53" && is_resolver(&address, resolvers)) {
            found.push(format!("{address}:{}", &to[1]));
        }
    }
    if let Some(to) = FILE.captures(line) {
        let path = String::from_utf8_lossy(&bytes(&to[1])).into_owned();
        // glibc tries these first. When nobody is there it goes on to DNS, where the name is seen; when somebody is, it is not.
        let names = path.ends_with("/run/nscd/socket") || path == RESOLVED;
        let nobody = names && line.contains(" = -1 ENOENT ");
        if !nobody && !Path::new(&path).starts_with(ours) {
            found.push(format!("socket {path}"));
        }
    }
    // Sent to whomever: nothing else we send looks like a DNS query.
    for text in TEXT.captures_iter(line) {
        let packet = bytes(&text[1]);
        // Over TCP, the length comes first.
        found.extend(question(&packet).or_else(|| question(packet.get(2..)?)));
    }
    found
}

fn is_resolver(address: &str, config: &str) -> bool {
    config
        .lines()
        .filter_map(|line| line.trim().strip_prefix("nameserver"))
        .any(|server| server.trim() == address)
}

/// `\x41\x42`, as `strace -xx` writes everything.
fn bytes(hex: &str) -> Vec<u8> {
    hex.split("\\x")
        .skip(1)
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

/// The name a DNS query asks for.
fn question(packet: &[u8]) -> Option<String> {
    // Not an answer, and one question without an answer in it: other bytes that we send can look like less than that.
    if packet.get(2)? & 0x80 != 0 || packet.get(4..10)? != [0, 1, 0, 0, 0, 0] {
        return None;
    }
    let mut labels = Vec::new();
    let mut at = 12;
    loop {
        let length = usize::from(*packet.get(at)?);
        if length == 0 {
            break;
        }
        labels.push(std::str::from_utf8(packet.get(at + 1..at + 1 + length)?).ok()?);
        at += 1 + length;
    }
    // Internet, after the kind of record.
    let name = labels.join(".").to_lowercase();
    (packet.get(at + 3..at + 5)? == [0, 1] && !name.is_empty() && name != "localhost")
        .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_one_question_and_no_answer() {
        let packet = |counts: &[u8; 8]| {
            let mut packet = vec![7, 7, 1, 0];
            packet.extend(counts);
            packet.extend(b"\x07example\x03org\0\0\x01\0\x01");
            packet
        };
        let name = Some("example.org".to_owned());
        assert_eq!(question(&packet(&[0, 1, 0, 0, 0, 0, 0, 0])), name);
        // With what the asker can do, as glibc's `edns0` and other libraries add it.
        assert_eq!(question(&packet(&[0, 1, 0, 0, 0, 0, 0, 1])), name);
        for not_one in [
            [0, 2, 0, 0, 0, 0, 0, 0],
            [0, 1, 0, 9, 0, 0, 0, 0],
            [0, 1, 0, 0, 9, 0, 0, 0],
        ] {
            assert_eq!(question(&packet(&not_one)), None);
        }
    }

    #[test]
    fn only_what_stays_on_the_computer_is_left_out() {
        let line = |call: &str, ip: &str, port: u16| {
            let hex: String = ip.bytes().map(|b| format!("\\x{b:02x}")).collect();
            format!(
                r#"{call}(9, {{sa_family=AF_INET, sin_port=htons({port}), sin_addr=inet_addr("{hex}")}}, 16) = 0"#
            )
        };
        let ours = Path::new("/tmp/ours");
        let probe = "10.254.254.254";
        assert!(contacts_on_windows(&line("connect", probe, 1), ours).is_empty());
        for (call, ip, port) in [
            ("sendto", probe, 1),
            ("connect", probe, 2),
            ("connect", "192.0.2.53", 53),
        ] {
            let seen = contacts_on_windows(&line(call, ip, port), ours);
            assert_eq!(seen, [format!("{ip}:{port}")]);
        }
        let resolver = line("connect", "192.0.2.53", 53);
        assert!(contacts(&resolver, ours, "nameserver 192.0.2.53\n").is_empty());
    }

    /// Fedora asks systemd-resolved before DNS, Ubuntu does not.
    #[test]
    fn a_name_service_only_counts_when_it_is_there() {
        let line = |path: &str, result: &str| {
            let hex: String = path.bytes().map(|b| format!("\\x{b:02x}")).collect();
            format!(r#"connect(9, {{sa_family=AF_UNIX, sun_path="{hex}"}}, 45) = {result}"#)
        };
        let seen = |path, result| contacts(&line(path, result), Path::new("/tmp/ours"), "");
        let missing = "-1 ENOENT (No such file or directory)";
        for path in [RESOLVED, "/var/run/nscd/socket"] {
            assert!(seen(path, missing).is_empty());
            assert_eq!(seen(path, "0"), [format!("socket {path}")]);
        }
        let other = "/run/dbus/system_bus_socket";
        assert_eq!(seen(other, missing), [format!("socket {other}")]);
    }
}
