"""Only on a clean CI machine: unpack the download, install for real, try both copies and remove it."""

import filecmp
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import zipfile

if os.getenv("GITHUB_ACTIONS") != "true" or not __debug__:
    sys.exit("Only for GitHub Actions with assertions enabled")

packed = Path(sys.argv[1])
windows = os.name == "nt"
exe = ".exe" if windows else ""
app = "stremiowt-rs" + exe
call = "stremiowt-rs-call" + exe
installed = (Path(os.environ["LOCALAPPDATA"]) / "Programs/stremiowt-rs" if windows
             else Path.home() / ".local/bin")


def try_pair(folder):
    help_text = subprocess.check_output([folder / app, "--help"], timeout=10)
    assert b"call on|off" in help_text, help_text
    usage = subprocess.run([folder / call], capture_output=True, timeout=10)
    assert usage.returncode == 2 and b"part of stremiowt-rs" in usage.stderr, usage
    subprocess.run([sys.executable, "-I", Path(__file__).with_name("voice.py"), folder / call], check=True, timeout=180)


with tempfile.TemporaryDirectory() as work:
    folder = Path(work) / "stremiowt-rs"
    if windows:
        with zipfile.ZipFile(packed / "stremiowt-rs-windows-x86_64.zip") as archive:
            archive.extractall(work)
    else:
        with tarfile.open(packed / "stremiowt-rs-linux-x86_64.tar.gz") as archive:
            archive.extractall(work, filter="data")

    names = ["LICENSE", "NOTICE", "LIBRARIES.txt", "README.txt", app, call]
    files = {folder / name for name in names}
    found = set(Path(work).rglob("*"))
    assert found == files | {folder}, found
    for path in files:
        assert path.is_file() and not path.is_symlink() and path.stat().st_size, path
    licences = (folder / "LIBRARIES.txt").read_text(encoding="utf-8")
    for dependency in ["tokio-tungstenite", "cpal"]:
        assert f"\n  {dependency} " in licences, dependency
    terms = Path(__file__).with_name("openh264.txt").read_text(encoding="utf-8")
    assert (terms in licences) == (not windows)
    assert Path(__file__).with_name("fonts.txt").read_text(encoding="utf-8") in licences

    assert not any((installed / name).exists() for name in [app, call])
    try_pair(folder)
    subprocess.run([folder / app, "install"], check=True, timeout=30)
    for name in [app, call]:
        assert filecmp.cmp(folder / name, installed / name, shallow=False), name
    subprocess.run([installed / app, "--version"], check=True, timeout=10)
    try_pair(installed)
    subprocess.run([folder / app, "uninstall", "--yes"], check=True, timeout=30)
    assert not any((installed / name).exists() for name in [app, call])
