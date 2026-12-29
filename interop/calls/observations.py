"""Decisions made from one observation window. No devices or timers."""


def require(condition, what):
    if not condition:
        raise AssertionError(what)


def frames(drawn, slot, start, end):
    seen = [(size, image) for at, who, size, image in drawn if start <= at < end and who == slot]
    rate = len({image for _, image in seen}) / (end - start)
    return (seen[-1][0] if seen else (0, 0)), rate


def frame_rates(slow, fast):
    require(3 < slow < 11.5 and fast > slow + 2, f"10 vs 15 fps: {slow:.1f} vs {fast:.1f}")


def traffic(low, high):
    require(high > low + 150, f"48 vs 300 kbit/s: {low:.1f} vs {high:.1f} on the wire")


def pressure(changes, voices, moving):
    smaller = any(size in event.get("profile", "") for event in changes for size in ("144p", "180p"))
    require(smaller and all(voices) and moving,
            f"under pressure: reduced={smaller} speech={voices} moving={moving}")


class Recovery:
    def __init__(self):
        self.since = None

    def stable(self, events, now):
        for event in events:
            if event["is"] == "camera" and not event["on"]:
                raise AssertionError(f"camera stopped: {event}")
            if event["is"] == "sending":
                if "240p" not in event["profile"]:
                    self.since = None
                elif self.since is None:
                    self.since = now
        return self.since is not None and now - self.since >= 8
