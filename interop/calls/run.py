"""Local Linux call checks. Run from the checkout, not from inside a quick job."""

import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from time import monotonic
import uuid

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TARGET = ROOT / "target"
CASES = {
    f"{pair}-{way}": (first, second, way, kind)
    for way in ("direct", "relay")
    for pair, first, second, kind in (
        ("new-v010", "new", "v010", "voice"),
        ("new-main", "new", "v020", "windows"),
        ("main-new", "v020", "new", "windows"),
        ("new-new", "new", "new", "windows"),
    )
}
CASES.update({
    "page-new": ("new", "new", "direct", "page"),
    "page-v020": ("new", "v020", "direct", "page"),
    "full-old-190-1": ("new", "v020", "direct", "190"),
    "full-old-190-2": ("new", "v020", "direct", "190"),
    "new-new-slow": ("new", "new", "direct", "220"),
})
SKIPPED = ("full-old-160", "full-new-160", "full-new-130")
DEFAULT_CASES = sorted((name for name, case in CASES.items() if case[-1] != "190"),
                       key=lambda name: CASES[name][-1] != "page")
VIDEO = ("fast_image_resize", "yuv", "jpeg-encoder", "moq-video", "moq-ext-sources")
INPUTS = {
    "v010": ("CALL_010", "bf51467bef8f38de15f8f3df021916daf42a9f384171c61948a1a308e8754433"),
    "v020": ("CALL_020", "e5766b4f8d81cf9cbb7a31f330ead9127ba8824a2d6e54b94f1cacfaae6dd2f3"),
    "codec": ("STREMIOWT_CODEC", "1522f873a482923c5ec018a4415e1866898197528828c50f90fd300c94620df3"),
}


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def inputs(cases):
    paths = {}
    for name, (key, expected) in INPUTS.items():
        if name != "codec" and not any(name in CASES[case] for case in cases):
            continue
        path = Path(os.environ.get(key, "")).resolve()
        if not path.is_file() or sha256(path) != expected:
            raise ValueError(f"missing or wrong {key} (expected SHA-256 {expected})")
        paths[name] = path
    return paths


def docker(image, mounts, command, *, shaped=False, audio=None, timeout=300):
    name = f"wt-call-{uuid.uuid4().hex}"
    args = ["docker", "run", "--rm", "--pull=never", "--name", name, "--network=none",
            "--cpus=4", "--cpu-shares=512", "--memory=4g", "-e", "OPENBLAS_NUM_THREADS=1",
            "-e", "LP_NUM_THREADS=2", "-e", "STREMIOWT_CODEC=/inputs/codec", "-e", "RUST_TEST_THREADS=4"]
    if shaped:
        args += ["--cap-add=NET_ADMIN"]
    if audio:
        args += ["--user", f"{os.getuid()}:{os.getgid()}", "--mount", f"type=bind,src={audio},dst=/audio"]
    for path, dest in mounts:
        args += ["--mount", f"type=bind,src={path},dst={dest},readonly"]
    try:
        return subprocess.run([*args, image, *command], text=True, timeout=timeout,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    except (subprocess.TimeoutExpired, KeyboardInterrupt):
        subprocess.run(["docker", "rm", "-f", name], check=False)
        raise


def prepare(folder, cases, image):
    files = inputs(cases)
    scripts = folder / "checks"
    scripts.mkdir()
    for source in HERE.glob("*.py"):
        shutil.copyfile(source, scripts / source.name)
    common = ["--locked", "--offline", "--target-dir", str(TARGET)]
    subprocess.run(["cargo", "build", *common, "-p", "wt-relay", "--example", "call_room"], check=True)
    for package in VIDEO:
        common.extend(["--config", f"profile.dev.package.{package}.opt-level=3"])
    tests = subprocess.check_output([
        "cargo", "test", *common, "--manifest-path", "crates/wt-call/Cargo.toml", "--no-run",
        "--bin", "stremiowt-rs-call", "--test", "two_people", "--message-format=json-render-diagnostics",
    ], text=True)
    for line in tests.splitlines():
        item = json.loads(line)
        if item.get("executable") and item["profile"]["test"]:
            files[item["target"]["name"]] = Path(item["executable"])
    binary = TARGET / "debug/stremiowt-rs-call"
    files["room"] = TARGET / "debug/examples/call_room"
    files["new"] = folder / "call"
    subprocess.run(["strip", "--strip-debug", "-o", files["new"], binary], check=True)
    audio = folder / "audio"
    audio.mkdir()
    result = docker(image, [(scripts, "/checks")], ["python3", "-B", "/checks/devices.py"], audio=audio)
    if result.returncode:
        raise RuntimeError(result.stdout)
    hashes = {key: sha256(value) for key, value in files.items()}
    hashes.update({path.name: sha256(path) for path in scripts.iterdir()})
    mounts = [(scripts, "/checks"), (audio, "/audio"), (files["new"], binary)]
    return mounts + [(path, f"/inputs/{key}") for key, path in files.items()], hashes


def checks(cases, image, mounts, output):
    records = {}
    start = monotonic()
    for case in cases:
        before = monotonic()
        print("START", case, flush=True)
        if case == "rules":
            command = ["/inputs/stremiowt-rs-call", "quality::tests::", "camera::tests::",
                       "--skip", "a_graphics_card_leaves", "--nocapture"]
        elif case == "page-gate":
            command = ["/inputs/two_people", "--exact", "both_cameras_start", "--ignored", "--nocapture"]
        else:
            command = ["python3", "-uB", "/checks/pair.py", *CASES[case]]
        timer = None
        try:
            result = docker(image, mounts, command, shaped=case in CASES and CASES[case][-1].isdigit())
            text = result.stdout
            passed = result.returncode == 0
            if case == "rules":
                passed &= ("the_encoder_keeps_to_the_bitrate ... ok" in text and
                           "no codec from Cisco" not in text and "quality::tests::" in text)
            elif case == "page-gate":
                passed &= "both_cameras_start ... ok" in text
            else:
                for line in text.splitlines():
                    if line.startswith("RESULT "):
                        timer = float(line.split()[-1].removesuffix("s"))
                passed &= timer is not None and "RESULT PASS" in text
        except subprocess.TimeoutExpired as error:
            text = (error.stdout or b"").decode(errors="replace") + "\nTIMEOUT"
            passed = False
        (output / f"{case}.log").write_text(text)
        duration = monotonic() - before
        status = "PASS" if passed else "FAIL"
        records[case] = dict(status=status, wall=duration, timer=timer)
        print(status, case, f"{duration:.2f}s", flush=True)
        for line in text.splitlines():
            if line.startswith(("PHASE ", "FAIL ", "RESULT ")) or "the_encoder_keeps" in line:
                print(line)
    elapsed = monotonic() - start
    failures = [name for name, result in records.items() if result["status"] != "PASS"]
    print(f"wall={elapsed:.2f}s passed={len(cases) - len(failures)} failed={failures}")
    return dict(wall=elapsed, failed=failures, results=records)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true")
    parser.add_argument("cases", nargs="*", metavar="case")
    args = parser.parse_args()
    cases = args.cases or DEFAULT_CASES
    skipped = {case: "excluded in the original run; no acceptance rule" for case in SKIPPED}
    if not args.cases:
        skipped.update({case: "by request only (#87)" for case in CASES if case not in DEFAULT_CASES})
    if args.list:
        for case, description in CASES.items():
            print("DEFAULT" if case in DEFAULT_CASES else "OPTIONAL", case, *description)
        for case in SKIPPED:
            print("SKIP", case, skipped[case])
        return 0
    if set(cases) - CASES.keys() or len(set(cases)) != len(cases):
        parser.error("unknown or repeated case; see --list")
    if os.getenv("STREMIOWT_BESIDE"):
        parser.error("do not start measurements inside a quick job")
    if not os.getenv("STREMIOWT_SLOT"):
        os.environ["CALL_QUEUED"] = str(monotonic())
        slot = os.environ.get("CALL_SLOT", str(ROOT / "interop/slot.sh"))
        sys.stdout.flush()
        os.execv(slot, [slot, sys.executable, "-B", str(HERE / "run.py"), *sys.argv[1:]])
    start = monotonic()
    queue = start - float(os.environ.get("CALL_QUEUED", start))
    print(f"queue={queue:.2f}s")
    for case, reason in skipped.items():
        print("SKIP", case, reason)
    os.chdir(ROOT)
    os.umask(0o077)
    TARGET.mkdir(exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix="calls-", dir=TARGET))
    print("output", output, flush=True)
    image = subprocess.check_output(["docker", "image", "inspect", "--format", "{{.Id}}",
                                     os.getenv("CALL_IMAGE", "wt-call-checks")], text=True).strip()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    print("image", image, "revision", revision)
    with tempfile.TemporaryDirectory(dir=output) as temp:
        mounts, hashes = prepare(Path(temp), cases, image)
        prep = monotonic() - start
        print(f"preparation={prep:.2f}s", flush=True)
        with open("/tmp/stremiowt-rs-beside", "a") as lock:
            waiting = monotonic()
            fcntl.flock(lock, fcntl.LOCK_EX)
            beside = monotonic() - waiting
            print(f"beside={beside:.2f}s; exclusive only with jobs using the heavy or beside lock", flush=True)
            gates = checks(["rules", "page-gate"], image, mounts, output)
            calls = checks(cases, image, mounts, output)
    report = dict(revision=revision, image=image, inputs=hashes, optimized=VIDEO, queue=queue, preparation=prep,
                  beside=beside, gates=gates, calls=calls, skipped=skipped)
    (output / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    timers = [record["timer"] for record in calls["results"].values()]
    if None not in timers:
        print(f"scenario timers={sum(timers):.2f}s")
    failed = len(calls["failed"]) + len(gates["failed"])
    passed = len(cases) + len(gates["results"]) - failed
    print("FAIL" if failed else "PASS", f"passed={passed} failed={failed} skipped={len(skipped)} (including gates)")
    return int(bool(failed))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"SKIP run (blocked): {error}", file=sys.stderr)
        sys.exit(2)
