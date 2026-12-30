"""One two-person call. Run only inside the private container started by run.py."""

import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess
import sys
import threading
from time import monotonic, sleep
import traceback

from devices import devices, motion
from observations import Recovery, frame_rates, frames, pressure, require, traffic

START = monotonic()
OWN, FRIEND = 0, 1
DEFAULT = "H.264 · 240p · 15 fps · 75 kbit/s"
SETTINGS = dict(upload=256, download=256, height=240, fps=15, bitrate=0,
                hevc=False, adaptive=True, receive=True)
PAGE = dict(SETTINGS, upload=1000, download=1000, adaptive=False)


def wire():
    for line in Path("/proc/net/dev").read_text().splitlines():
        if line.strip().startswith("lo:"):
            return int(line.split()[1])
    raise RuntimeError("no loopback device")


@contextmanager
def phase(label):
    before = wire()
    start = monotonic()
    try:
        yield
    finally:
        elapsed = monotonic() - start
        rate = (wire() - before) * 0.008 / elapsed
        print(f"PHASE {label} {elapsed:.2f}s {rate:.1f} kbit/s")


def until(what, test, seconds=20):
    end = monotonic() + seconds
    while monotonic() < end:
        found = test()
        if found:
            return found
        sleep(0.02)
    raise TimeoutError(what)


class Person:
    def __init__(self, name, version, env=None):
        self.name, self.version, self.env = name, version, env
        self.events, self.frames = [], []
        self.width = 320
        self.fault = None
        self.lock = threading.Lock()
        part = "relay" if name == "relay" else "call"
        self.child = subprocess.Popen([f"/inputs/{version}", part], env=env, text=True, bufsize=1,
                                      stdout=subprocess.PIPE, stdin=subprocess.PIPE)
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def tell(self, **message):
        with self.lock:
            if not self.child.stdin.closed:
                self.child.stdin.write(json.dumps(message) + "\n")

    def read(self):
        try:
            for line in self.child.stdout:
                event = json.loads(line)
                if event["is"] == "picture":
                    if event.get("jpeg"):
                        frame = base64.b64decode(event["jpeg"], validate=True)
                        at = frame.index(b"\xff\xc0")
                        size = tuple(int.from_bytes(frame[at + pos:at + pos + 2], "big") for pos in (7, 5))
                        self.frames.append((monotonic(), event["of"], size, hash(frame)))
                    self.tell(do="drawn", id=event["id"], width=self.width)
                else:
                    print(f"{monotonic() - START:6.2f} {self.name} {event}")
                    self.events.append(event)
        except Exception as error:
            self.fault = error

    def check(self):
        if self.fault:
            raise self.fault
        if self.child.poll() is not None:
            raise RuntimeError(f"{self.name} exited early: {self.child.returncode}")

    def since(self, kind, mark=0):
        self.check()
        return [event for event in self.events[mark:] if event["is"] == kind]

    def wait(self, kind, mark=0, **fields):
        def find():
            return next((event for event in self.since(kind, mark) if fields.items() <= event.items()), None)
        return until(f"{self.name} {kind} {fields}", find)

    def sending(self, wanted, mark=0):
        def current():
            updates = self.since("sending", mark)
            return updates and wanted in updates[-1]["profile"]
        until(f"{self.name} did not send {wanted}", current)

    def quality(self, settings, **change):
        mark = len(self.events)
        self.tell(do="quality", **dict(settings, **change))
        return mark

    def camera(self, other=None):
        self.tell(do="camera", on=True)
        self.wait("camera", on=True)
        if other:
            other.wait("person", camera=True)
            other.tell(do="pictures")
            other.wait("pictures", shown=True)

    def close(self):
        self.check()
        with self.lock:
            self.child.stdin.close()

    def ended(self):
        require(self.child.wait(timeout=10) == 0, f"{self.name} failed on exit")
        self.reader.join(timeout=2)
        require(not self.reader.is_alive(), f"{self.name} output still open")
        if self.fault:
            raise self.fault


def heard(people, marks):
    def both():
        return all(any(event["talks"] for event in person.since("person", mark))
                   for person, mark in zip(people, marks))
    until("speech in both directions", both, 30)


@contextmanager
def call(first, second, way, kind):
    with phase("devices"), ThreadPoolExecutor(max_workers=2) as pool:
        # Only that version has the cameras in windows of their own.
        displays = (first == "v020", second == "v020")
        ana_env, bea_env = pool.map(devices, ("ana", "bea"), displays)
    with phase("room"):
        relay = Person("relay", first)
        relay.tell(token="private-test")
        port = relay.wait("relay")["port"]
        room = subprocess.Popen(["/inputs/room", str(port)], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        door = int(room.stdout.readline())
        ana, bea = Person("ana", first, ana_env), Person("bea", second, bea_env)
        for person, address in ((ana, "127.0.0.1"), (bea, "localhost")):
            options = {}
            if "DISPLAY" in person.env:
                options = dict(title="Our room", filming="Your camera is on", hide="Hide my picture",
                               places=person.env["HOME"] + "/places")
            person.tell(do="join", relay=dict(url=f"http://{address}:{door}/call/", token="private-test"),
                        name=person.name, direct=way == "direct", listen_on="127.0.0.1", finders=[],
                        picture="test:gradient" if kind == "page" and person is ana and second == "new" else "test:bounce",
                        codec="/inputs/codec", preview=True, **options)
        ids = [person.wait("ready", **({"quality": True} if person.version == "new" else {}))["id"]
               for person in (ana, bea)]
        relay.tell(do="people", list=ids)
        ana.tell(do="people", list=[ids[1]], names=[bea.name])
        bea.tell(do="people", list=[ids[0]], names=[ana.name])
        for person in (ana, bea):
            person.wait("person", way=way)
            person.tell(do="mic", on=True)
        for person in (ana, bea):
            person.wait("mic", on=True)
    with phase("voice"):
        turn = 5 if kind.isdigit() else 2
        latency = [] if kind.isdigit() else ["--latency-msec=20"]
        for person in (ana, bea):
            subprocess.Popen(["paplay", *latency, "-d", "mouth", f"/audio/{person.name}-{turn}.wav"], env=person.env)
        heard((ana, bea), (0, 0))
    try:
        yield ana, bea
    finally:
        with phase("exit"):
            for person in (ana, bea, relay):
                person.close()
            for person in (ana, bea, relay):
                person.ended()
            room.stdin.close()
            require(room.wait(timeout=10) == 0, "room did not exit cleanly")


def moves(*views, wait=True):
    """Whether each picture changes within a second: in v0.2.0's window, or in what a newer one makes for Stremio's page."""
    windows = [view for view in views if "DISPLAY" in view[0].env]
    pages = [view for view in views if view not in windows]
    if wait:
        for person, slot in pages:
            picture(person, slot, lambda wide, high: wide > 0)
    good = motion(*windows, wait=wait)
    end = monotonic()
    for person, slot in pages:
        person.check()
        size, fps = frames(person.frames, slot, end - 1, end)
        print(f"{person.name} slot={slot} size={size} fps={fps:.1f}")
        good &= fps >= 2
    return good


def compatibility(ana, bea, kind):
    if kind == "voice":
        with phase("own camera with v0.1.0"):
            ana.camera()
            marks = [len(person.events) for person in (ana, bea)]
            require(moves((ana, OWN)) and moves((ana, OWN)), "no moving preview with old voice client")
            heard((ana, bea), marks)
        return
    with phase("one camera"):
        bea.camera(ana)
        require(moves((ana, FRIEND)), "Ana cannot see Bea")
        require(moves((ana, FRIEND)), "Bea stopped moving")
        require(not ana.since("person")[-1].get("paused"), "Bea paused")
    with phase("both cameras"):
        ana.camera(bea)
        require(moves((bea, FRIEND)), "Bea cannot see Ana")
        require(moves((ana, OWN), (ana, FRIEND), (bea, OWN), (bea, FRIEND)), "a camera froze")
    if ana.version == "new":
        with phase("manual profile"):
            ana.sending(DEFAULT)
            low = dict(SETTINGS, height=144, fps=10, hevc=True)
            mark = ana.quality(low)
            ana.sending("H.264 · 144p · 10 fps", mark)
            require(moves((bea, FRIEND)), "no motion at 144p")
        with phase("receive off"):
            ana.wait("no-picture", ana.quality(low, receive=False), of=FRIEND)
            off = monotonic()
            require(moves((ana, OWN), (bea, FRIEND)), "turning reception off stopped sending")
            require(not any(at > off and of == FRIEND for at, of, *_ in ana.frames), "Bea reappeared with reception off")
        with phase("restore defaults"):
            ana.sending(DEFAULT, ana.quality(SETTINGS))
            require(moves((ana, FRIEND)), "Ana did not see Bea again")
            require(not any(not event["on"] for event in ana.since("camera", mark)), "camera cycled")


def line(rate):
    root = ["dev", "lo", "root"]
    subprocess.run(["tc", "qdisc", "del", *root], stderr=subprocess.DEVNULL)
    shape = ["2mbit"] if rate == 2000 else [f"{rate}kbit", "limit", "60"]
    subprocess.run(["tc", "qdisc", "add", *root, "netem", "delay", "25ms", "rate", *shape], check=True)


def narrow(ana, bea, rate):
    with phase("line setup"):
        if rate == 220:
            bea.camera(ana)
        ana.camera(bea)
        ana.sending(DEFAULT)
    with phase("free line"):
        line(2000)
        start = monotonic()
        views = [(bea, FRIEND)]
        if rate == 220:
            views.append((ana, FRIEND))
        sleep(10)
        require(moves(*views, wait=False), "missing video before pressure")
        sleep(max(0, 12 - (monotonic() - start)))
        require(ana.since("sending")[-1]["profile"] == DEFAULT, "not at 240p before pressure")
    with phase(f"{rate} kbit/s"):
        line(rate)
        first, second = len(ana.events), len(bea.events)
        sleep(12)
        moving = moves((bea, FRIEND), wait=False)
        voices = [any(event["talks"] for event in person.since("person", mark))
                  for person, mark in ((ana, first), (bea, second))]
        changes = ana.events[first:]
        print("under pressure", voices, "moving", moving, "changes", ana.since("sending", first))
    with phase("recovery"):
        cursor = len(ana.events)
        line(2000)
        state = Recovery()
        state.stable(ana.since("camera", first), monotonic())
        pressure(changes, voices, moving)

        def recovered():
            nonlocal cursor
            ana.check()
            if rate == 220:
                require(all(event["on"] for event in bea.since("camera", second)), "Bea's camera stopped")
            else:
                bea.check()
            events = ana.events[cursor:]
            cursor += len(events)
            return state.stable(events, monotonic())

        until("no stable 240p after 80 seconds", recovered, 80)
        require(moves((bea, FRIEND), wait=False) and recovered(), "picture lost after recovery")


def observe(*views, seconds=3):
    start = monotonic()
    sleep(seconds)
    end = monotonic()
    results = []
    for person, slot in views:
        size, fps = frames(person.frames, slot, start, end)
        print(f"{person.name} slot={slot} size={size} fps={fps:.1f}")
        results.append((size, fps))
    return results


def picture(person, slot, matches):
    start = monotonic()

    def arrived():
        person.check()
        for at, who, size, _ in reversed(person.frames):
            if at < start:
                break
            if who == slot:
                return matches(*size)
        return False
    until(f"{person.name} waiting for picture {slot}", arrived, 10)


def delivered(ana, bea, height, fps=15):
    with phase(f"{height}p {fps} fps"):
        mark = len(bea.events)
        ana.sending(f"{height}p · {fps} fps", ana.quality(PAGE, height=height, fps=fps))
        picture(bea, FRIEND, lambda wide, high: abs(high - height) <= 8)
        (size, rate), (own, _) = observe((bea, FRIEND), (ana, OWN), seconds=6 if height == 240 else 3)
        require(abs(size[1] - height) <= 8 and rate > 3 and own[0] > 0, f"{height}p not delivered")
        require(all(event["camera"] for event in bea.since("person", mark)), "remote camera cycled")
        return rate


def bitrates(ana, bea):
    ana.width = bea.width = 320
    measured = []
    for bitrate in (48, 300):
        with phase(f"{bitrate} target"):
            mark = ana.quality(PAGE, height=360, bitrate=bitrate)
            ana.sending(f"360p · 15 fps · {bitrate} kbit/s", mark)
            picture(bea, FRIEND, lambda wide, high: wide == 320)
            before, start = wire(), monotonic()
            [(size, fps)] = observe((bea, FRIEND), seconds=8)
            rate = (wire() - before) * 0.008 / (monotonic() - start)
            print(f"{bitrate} target: {rate:.1f} kbit/s including speech and return traffic")
            require(size[0] == 320 and fps > 3, "bitrate affected page size or motion")
            measured.append(rate)
    return measured


def settings(ana, bea):
    with phase("page widths"):
        mark = len(ana.events)
        for width in (160, 640, 1280):
            ana.width = bea.width = width
            picture(ana, OWN, lambda wide, high: wide == min(width, 640))
            picture(bea, FRIEND, lambda wide, high: 0 < wide <= width)
            for size, fps in observe((ana, OWN), (bea, FRIEND)):
                require(0 < size[0] <= width and fps > 3, f"page width {width}: {size} at {fps}")
        require(not ana.since("sending", mark) and not ana.since("camera", mark), "resize changed sender")
    for height in (144, 480, 360):
        delivered(ana, bea, height)
    measured = bitrates(ana, bea)
    bea.width = 1280
    rates = [delivered(ana, bea, 240, fps) for fps in (10, 15)]
    delivered(ana, bea, 180)
    bea.width = 320
    with phase("pause and resume"):
        mark, seen = len(ana.events), len(bea.events)
        ana.width = 0
        ana.wait("camera", mark, paused=True)
        bea.wait("person", seen, camera=False)
        paused = ana.quality(PAGE, height=144)
        sleep(2)
        require(not any(event["profile"] for event in ana.since("sending", paused)), "sent while paused")
        mark, seen = len(ana.events), len(bea.events)
        ana.width = 320
        ana.sending("H.264 · 144p", mark)
        bea.wait("person", seen, camera=True)
        picture(bea, FRIEND, lambda wide, high: abs(high - 144) <= 8)
        [(size, rate)] = observe((bea, FRIEND))
        require(abs(size[1] - 144) <= 8 and rate > 3, "wrong picture on resume")
    return rates, measured


def page(ana, bea):
    with phase("both on page"):
        bea.camera(ana)
        ana.camera(bea)
        ana.sending(DEFAULT)
        if bea.version == "new":
            bea.quality(PAGE)
        picture(ana, FRIEND, lambda wide, high: wide == 320)
        [(size, fps)] = observe((ana, FRIEND))
        require(size[0] == 320 and fps > 3, "no 320-wide remote video")
    readings = settings(ana, bea) if bea.version == "new" else None
    with phase("receive off"):
        ana.wait("no-picture", ana.quality(PAGE, receive=False), of=FRIEND)
        (own, fps), (remote, _) = observe((ana, OWN), (ana, FRIEND))
        require(not remote[0] and own[0] > 0 and fps > 3, "did not keep just the preview")
    with phase("receive on"):
        ana.quality(PAGE)
        try:
            picture(ana, FRIEND, lambda wide, high: wide == 320)
        except TimeoutError:
            print("needed Show the cameras")
            ana.tell(do="pictures")
            picture(ana, FRIEND, lambda wide, high: wide == 320)
        [(size, fps)] = observe((ana, FRIEND))
        require(size[0] == 320 and fps > 3, "no picture after re-enabling reception")
    if bea.version == "v020":
        with phase("v0.2.0 full size"):
            ana.width = 1280
            picture(ana, FRIEND, lambda wide, high: (wide, high) == (640, 360))
            [(size, fps)] = observe((ana, FRIEND))
            require(size == (640, 360) and fps > 3, "old camera not shown whole")
            require(moves((bea, FRIEND)), "old receiver lost Ana")
        mark = len(bea.events)
        for height in (144, 360, 240):
            with phase(f"v0.2.0 sees {height}p"):
                ana.sending(f"{height}p", ana.quality(PAGE, height=height))
                require(moves((bea, FRIEND)) and moves((bea, FRIEND)), "old receiver froze")
    with phase("still speaking"):
        heard((ana, bea), [len(person.events) for person in (ana, bea)])
    if readings:
        rates, measured = readings
        frame_rates(*rates)
        traffic(*measured)
    else:
        require(all(event["camera"] for event in bea.since("person", mark)), "old receiver lost camera")


def main(first, second, way, kind):
    require({path.name for path in Path("/sys/class/net").iterdir()} == {"lo"}, "network not isolated")
    require(not any(Path(path).exists() for path in ("/dev/snd", "/dev/video0", "/dev/dri")), "real devices")
    with call(first, second, way, kind) as (ana, bea):
        if kind == "page":
            page(ana, bea)
        elif kind.isdigit():
            narrow(ana, bea, int(kind))
        else:
            compatibility(ana, bea, kind)


if __name__ == "__main__":
    try:
        main(*sys.argv[1:])
    except Exception as error:
        traceback.print_exc()
        print(f"FAIL {error}")
        print(f"RESULT FAIL {monotonic() - START:.2f}s")
        sys.exit(1)
    print(f"RESULT PASS {monotonic() - START:.2f}s")
