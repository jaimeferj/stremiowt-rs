"""Private audio and displays inside a single-use container."""

import json
import os
from pathlib import Path
import subprocess
import time
import wave

import numpy as np

RATE = 48000
PLACES = [(40, 60, 400), (480, 60, 400)]
WORDS = {
    "ana": ("en", "Did you see that? The one in the red coat was at the station before the train came in. I told you so an hour ago. "),
    "bea": ("es", "Espera un momento, que voy a por agua. No me cuentes nada de lo que pasa hasta que vuelva, por favor. "),
}


def speech(name):
    language, words = WORDS[name]
    raw, path = f"/tmp/{name}.wav", f"/audio/{name}.wav"
    subprocess.run(["espeak-ng", "-v", language, "-s", "150", "-w", raw, words * 40], check=True)
    subprocess.run(["sox", raw, "-r", str(RATE), "-c", "1", path, "gain", "-6", "trim", "0", "300"], check=True)
    with wave.open(path) as source:
        params = source.getparams()
        samples = np.frombuffer(source.readframes(source.getnframes()), dtype=np.int16).copy()
    for turn in (2, 5):
        talking = samples.copy()
        for start in range((turn if name == "ana" else 0) * RATE, len(samples), 2 * turn * RATE):
            overlap = RATE if start == 0 and turn == 2 else RATE // 2
            talking[start + overlap:start + turn * RATE] = 0
        with wave.open(f"/audio/{name}-{turn}.wav", "wb") as output:
            output.setparams(params)
            output.writeframes(talking.tobytes())
    os.remove(path)


def ready(env, *args, contains=""):
    deadline = time.monotonic() + 10
    while True:
        result = subprocess.run(args, env=env, capture_output=True, text=True, timeout=5)
        if result.returncode == 0 and contains in result.stdout:
            return
        if time.monotonic() > deadline:
            raise TimeoutError(f"{args} waiting for {contains}: {result.stderr} {result.stdout}")
        time.sleep(0.05)


def devices(name, windows):
    home = Path("/tmp") / name
    home.mkdir(mode=0o700)
    env = dict(os.environ, HOME=str(home), XDG_RUNTIME_DIR=str(home), PULSE_COOKIE=str(home / "cookie"))
    env["DBUS_SESSION_BUS_ADDRESS"] = subprocess.check_output(
        ["dbus-daemon", "--session", "--fork", "--print-address"], env=env, text=True).strip()

    def start(*command):
        subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    if windows:
        env["DISPLAY"] = ":11" if name == "ana" else ":12"
        start("Xvfb", env["DISPLAY"], "-screen", "0", "1280x720x24", "-nolisten", "tcp", "-fbdir", str(home))
        (home / "places").write_text(json.dumps({"hidden": False, "places": dict(enumerate(PLACES))}))
    start("pipewire")
    ready(env, "pw-cli", "info", "0")
    start("wireplumber")
    start("pipewire-pulse")
    env["PULSE_SERVER"] = f"unix:{home}/pulse/native"
    ready(env, "pactl", "info")

    def pactl(*args):
        subprocess.run(["pactl", *args], env=env, check=True, stdout=subprocess.DEVNULL, timeout=5)

    for sink in ("ear", "mouth"):
        pactl("load-module", "module-null-sink", f"sink_name={sink}", f"rate={RATE}", "channels=1")
    ready(env, "pactl", "list", "short", "sources", contains="mouth.monitor")
    pactl("load-module", "module-remap-source", "master=mouth.monitor", "source_name=mic", "channels=1")
    ready(env, "pactl", "list", "short", "sources", contains="\tmic\t")
    pactl("set-default-sink", "ear")
    pactl("set-default-source", "mic")
    ready(env, "pactl", "get-default-source", contains="mic")
    ready(env, "pactl", "get-default-sink", contains="ear")
    if windows:
        ready(env, "xdpyinfo")
        start("openbox")
        ready(env, "xprop", "-root", "_NET_SUPPORTING_WM_CHECK", contains="window id")
    return env


def shot(view):
    person, slot = view
    path = Path(person.env["HOME"]) / "Xvfb_screen0"
    header = np.fromfile(path, dtype=">u4", count=25).tolist()
    if header[1:8] != [7, 2, 24, 1280, 720, 0, 0] or header[11:13] != [32, 5120]:
        raise ValueError(f"unexpected XWD display: {header}")
    offset = header[0] + header[19] * 12
    pixels = np.memmap(path, mode="r", offset=offset, shape=(720, 1280, 4), dtype=np.uint8)
    left, top, width = PLACES[slot]
    tile = pixels[top:top + width * 9 // 16, left:left + width, :3].copy()
    gray = tile @ [0.0722, 0.7152, 0.2126]
    return gray.repeat(2, axis=0).repeat(2, axis=1).reshape(90, 5, 160, 5).mean(axis=(1, 3))


def motion(*views, wait=True):
    deadline = time.monotonic() + 10
    before = list(map(shot, views))
    while wait and any(frame.std() <= 5 for frame in before) and time.monotonic() < deadline:
        time.sleep(0.1)
        before = list(map(shot, views))
    time.sleep(1)
    after = list(map(shot, views))
    good = True
    for (person, slot), first, last in zip(views, before, after):
        change = np.abs(first - last).mean()
        print(f"{person.name} slot={slot} spread={first.std():.2f}/{last.std():.2f} change={change:.2f}")
        good &= min(first.std(), last.std()) > 5 and change > 0.2
    return good


if __name__ == "__main__":
    for speaker in WORDS:
        speech(speaker)
