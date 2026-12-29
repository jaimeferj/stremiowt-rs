//! The original reports by default, so its code only runs without a network and with its telemetry off.
#![cfg(target_os = "linux")]

use std::path::Path;

use regex::Regex;
use wt_privacy::source::{files, read};

/// Its programs are built into `out/`. Building needs the network and runs nothing of theirs.
#[test]
fn scripts_run_the_original_without_a_network() {
    let array = Regex::new(r"(?m)^\s*(\w+)=\([^)]*sandbox\.sh[^)]*\)").unwrap();
    let function = Regex::new(r"(?m)^\s*(\w+)\(\) *\{[^\n]*sandbox\.sh").unwrap();
    let mut runs = 0;
    let scripts = files()
        .into_iter()
        .filter(|file| file.starts_with("interop") && file.extension().is_some_and(|e| e == "sh"));
    for file in scripts {
        let script = read(&file).replace("\\\n", " ");
        let mut sealed = vec!["./sandbox.sh ".to_owned()];
        sealed.extend(
            array
                .captures_iter(&script)
                .map(|c| format!("\"${{{}[@]}}\"", &c[1])),
        );
        sealed.extend(
            function
                .captures_iter(&script)
                .map(|c| format!("{} ", &c[1])),
        );
        for line in script
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
        {
            if line.contains(".dll") {
                runs += 1;
                assert!(
                    sealed.iter().any(|way| line.contains(way.as_str())),
                    "{} runs the original with a network: {line}",
                    file.display()
                );
            }
        }
    }
    assert!(runs > 4, "the search finds the scripts");
}

/// Without a network, systemd-resolved still looks up names outside for whoever reaches its file socket in /run.
#[test]
fn no_sandbox_shows_the_services_of_the_computer() {
    let mut sandboxes = 0;
    for file in files() {
        if !file.starts_with("interop") && !file.starts_with("docs") {
            continue;
        }
        for line in read(&file).replace("\\\n", " ").lines() {
            if line.contains("bwrap ") && line.contains(" / / ") {
                sandboxes += 1;
                assert!(line.contains("--tmpfs /run"), "{}: {line}", file.display());
            }
        }
    }
    assert!(sandboxes > 0, "the search finds the sandboxes");
}

/// Whoever starts a program without the scripts finds this in the way.
#[test]
fn programs_refuse_to_run_with_a_network() {
    let targets = read(Path::new("interop/dotnet/Directory.Build.targets"));
    assert!(targets.contains(r#"<Compile Include="$(MSBuildThisFileDirectory)Sealed.cs" />"#));
    let guard = read(Path::new("interop/dotnet/Sealed.cs"));
    assert!(guard.contains("ModuleInitializer") && guard.contains("Environment.Exit"));

    let mut programs = 0;
    for project in files() {
        if !project.starts_with("interop") || project.extension().is_none_or(|e| e != "csproj") {
            continue;
        }
        programs += 1;
        let name = project.display();
        let text = read(&project);
        assert!(
            project.starts_with("interop/dotnet"),
            "{name} is out of Sealed.cs's reach"
        );
        assert!(
            !text.contains("ImportDirectoryBuildTargets"),
            "{name} leaves out Sealed.cs"
        );
        // The setting, on unless told otherwise, is in Program.cs.
        let reports = ["**", "Telemetry.cs", "Program.cs"]
            .iter()
            .any(|part| text.contains(part));
        let folder = project.parent().unwrap();
        let off = files()
            .iter()
            .filter(|file| file.starts_with(folder) && file.extension().is_some_and(|e| e == "cs"))
            .any(|file| read(file).contains(r#"["telemetry"] = false"#));
        assert!(
            !reports || off,
            "{name} compiles the original's telemetry or its setting and never turns it off"
        );
    }
    assert!(programs > 4, "the search finds the programs");
}

/// Its real Windows program runs under Wine, in containers of its own.
#[test]
fn its_windows_program_runs_without_a_network() {
    let pc = read(Path::new("interop/windows/pc.sh"));
    // Whoever starts it, pc.sh or a program that is given the file, has it from here.
    let (before, _) = pc
        .split_once("StremioWT.exe")
        .expect("pc.sh names the program");
    for check in ["/proc/net/route", "https://1.1.1.1", "getent ahosts"] {
        assert!(before.contains(check), "pc.sh names it before {check}");
    }
    assert!(before.contains(r#"echo '{"telemetry":false}' >"#));
    // Started by hand outside, it stops before its page takes a port that somebody's room may be using.
    let (first, _) = before.split_once("page.py").expect("pc.sh has a page");
    assert!(first.contains("/proc/net/route"));

    // The program that is given the file brings its own page, on the same port, and starts nothing before it has looked.
    let ours = read(Path::new("crates/wt-interop/src/bin/windows.rs"));
    let (_, main) = ours.split_once("async fn main()").expect("it has a main");
    assert!(
        main.trim_start_matches(" -> ExitCode {")
            .trim_start()
            .starts_with("if let Err(why) = alone()")
    );
    assert!(ours.contains("/proc/net/route"));

    let room = read(Path::new("interop/windows/room.sh"));
    // "isolated" also leaves this machine out, where somebody's room may be open.
    let network = "docker network create --internal --opt com.docker.network.bridge.gateway_mode_ipv4=isolated";
    assert!(room.contains(network));
    let starts: Vec<_> = room.lines().filter(|l| l.contains("docker run")).collect();
    assert!(!starts.is_empty());
    for line in starts {
        assert!(line.contains(r#"--network "$net""#), "{line}");
    }
}

/// Its real Linux program and its installer, next to ours.
#[test]
fn its_linux_program_runs_without_a_network() {
    let outside = read(Path::new("interop/side-by-side.sh")).replace("\\\n", " ");
    let starts: Vec<_> = outside
        .lines()
        .filter(|line| line.contains("/inside.sh") && !line.starts_with('#'))
        .collect();
    assert_eq!(starts.len(), 1);
    for part in [
        "--unshare-net",
        "--tmpfs /home",
        "--tmpfs /run",
        "--clearenv",
    ] {
        assert!(starts[0].contains(part), "side-by-side.sh without {part}");
    }

    // Started by hand outside, it would install over and remove the program that somebody is using.
    let inside = read(Path::new("interop/side-by-side/inside.sh"));
    let (checks, rest) = inside.split_once("\necho \"sealed: ").expect("it checks");
    for check in ["ip -brief addr", "ls -A /home /run"] {
        assert!(checks.contains(check), "inside.sh goes on without {check}");
    }
    assert!(!checks.contains("$HOME") && !checks.contains("/opt/"));
    for folder in ["$data", "$data/StremioWT"] {
        assert!(rest.contains(&format!(
            r#"echo '{{"telemetry":false}}' >"{folder}/config.json""#
        )));
    }
}
