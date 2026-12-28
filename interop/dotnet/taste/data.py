#!/usr/bin/env python3
"""Writes the invented catalogue and the scripted scenes of crates/wt-roulette/tests/golden.

No film, person or history here is real. catalog.tsv: path pattern, delay in ms, status, body.
scenes/*.tsv: ms, step, argument; the steps are read by Stubs.cs and by the Rust tests alike.
"""
import json, random, sys
from pathlib import Path

out = Path(sys.argv[1])
rng = random.Random(1987)
GENRES = "Action Adventure Animation Biography Comedy Crime Documentary Drama Family Fantasy History Horror Mystery Romance Sci-Fi Sport Thriller War Western".split()
J = lambda o: json.dumps(o, ensure_ascii=False, separators=(",", ":"))
A = "Le Grand Petit Dernier Autre Faux Vieux Nouveau Triste Joyeux".split()
B = "Phare Jardin Voyage Boulanger Fantôme Été Train Miroir Capitaine Dimanche Violon Désert".split()

# --- Films ---------------------------------------------------------------------------------------------------------
films = {}
def film(year=None, genres=(), low=False):
    n = len(films) + 1
    g = list(dict.fromkeys(list(genres) + rng.sample(GENRES, rng.randint(0, 3))))
    f = {"id": f"tt9{n:06}", "type": "movie", "name": f"{rng.choice(A)} {rng.choice(B)} {n}", "genres": g}
    if n % 17 == 0: f["name"] += " " + "très long titre 🔥 " * 5
    y = year or rng.randint(1960, 2025)
    f["year" if n % 3 else "releaseInfo"] = str(y) if n % 5 else f"{y}–{y + 2}"
    if n % 11: f["poster"] = f"https://img.test/{n}.jpg"
    if n % 13: f["imdbRating"] = str(round(rng.uniform(2, 6.5) if low else rng.uniform(5, 9.4), 1))
    if n % 7: f["runtime"] = f"{rng.randint(55, 180)} min"
    if n % 4: f["trailerStreams"] = [{"title": f["name"], "ytId": f"vid{n:08}"}]
    films[f["id"]] = f
    return f

lines = []
def answer(path, body, delay=0, status=200): lines.append(f"{path}\t{delay}\t{status}\t{body if isinstance(body, str) else J(body)}")
def page(path, items): answer(path, {"metas": items})
for g in GENRES:
    own = [film(genres=[g]) for _ in range(14)]
    page(rf"/catalog/movie/top/genre={g}&skip=(0|50)\.json", own[:8])
    page(rf"/catalog/movie/top/genre={g}&skip=(100|150)\.json", own[6:])
    page(rf"/catalog/movie/imdbRating/genre={g}&skip=(0|50|100)\.json", own[3:11])
    page(rf"/catalog/movie/imdbRating/genre={g}&skip=\d+\.json", own[9:] + own[:2])
popular = [film() for _ in range(24)]
page(r"/catalog/movie/top/skip=(0|50)\.json", popular[:14] + [{"id": "kitsu:1", "name": "x"}, "x", None])
page(r"/catalog/movie/top/skip=\d+\.json", popular[10:])
page(r"/catalog/movie/imdbRating/skip=\d+\.json", popular[5:18])
for y in range(1985, 2025):
    own = [film(year=y, low=True) for _ in range(5)]
    page(rf"/catalog/movie/year/genre={y}\.json", own)
    if y % 2: page(rf"/catalog/movie/year/genre={y}&skip=50\.json", own[3:] + [film(year=y, low=True)])
    else: answer(rf"/catalog/movie/year/genre={y}&skip=50\.json", "oops", status=500)

# What people have watched: tt80000NN are films, tt80001NN series.
tastes = {0: ["Drama", "Crime"], 1: ["Comedy", "Romance"], 2: ["Sci-Fi", "Action", "Adventure"], 3: ["Horror", "Thriller"], 4: ["Documentary"]}
for n in range(1, 100):
    for kind, id in (("movie", f"tt80000{n:02}"), ("series", f"tt80001{n:02}")):
        g = tastes[n % 5] + (["Mystery"] if n % 4 == 0 else [])
        if n % 19 == 0: continue
        meta = {"id": id, "genre" if n % 6 == 0 else "genres": g}
        answer(f"/meta/{kind}/{id}\\.json", {"meta": meta})
answer(r"/meta/movie/tt000000[13]\.json", {"meta": {"id": "tt1", "genres": ["Drama", "War"]}})
answer(r"/meta/movie/tt0000002\.json", {"meta": {"id": "tt1"}})
answer(r"/meta/movie/tt0000004\.json", {"meta": {"id": "tt1", "genre": ["Sport"]}})
answer(r"/meta/movie/tt0000005\.json", {"metas": []})
for f in list(films.values())[:60]: answer(f"/meta/movie/{f['id']}\\.json", {"meta": f}, delay=100)
answer(r"/meta/movie/tt7000001\.json", {}); answer(r"/meta/movie/tt7000002\.json", {"meta": {"id": "tt7000002"}}); answer(r"/meta/movie/tt7000003\.json", "[1]")
answer(r"/meta/movie/tt7000004\.json", {"meta": {"id": "tt7000004", "name": "n" * 79 + "🔥", "genres": ["a", "b", "c", "d"], "imdbRating": "7.25", "runtime": "1h", "year": 2001}})
answer(r"/meta/movie/tt7000005\.json", {"meta": {"id": "tt7000005", "name": "Lent"}}, delay=9000)
answer(r"/meta/movie/tt700001\d\.json", {"meta": {"id": "tt7000010", "name": "Un autre id"}}, delay=700)
out.mkdir(parents=True, exist_ok=True)
(out / "catalog.tsv").write_text("\n".join(lines) + "\n")

# --- Scenes --------------------------------------------------------------------------------------------------------
def seen(ids, series=(), date="2005-06-{:02}T12:00:00.000Z"):
    """A history. Dates are long past or far ahead: `recent` must not depend on the day the scene is played."""
    item = lambda i, kind, n: {"id": n, "type": kind, "name": f"Vu {n}", "year": "2001", "poster": "", "last": date.format(i % 28 + 1), "watched": "", "video": ""}
    h = [item(i, "movie", f"tt80000{n:02}") for i, n in enumerate(ids)] + [item(i, "series", f"tt80001{n:02}") for i, n in enumerate(series)]
    for i, x in enumerate(h):
        if i % 9 == 4: x["last"] = "2099-01-01T12:00:00.000Z"
        if x["type"] == "series": x["watched"] = "tt1:1:8:8:eJz7DwABAQEA" if i % 2 else "tt1:1:8:8:eJxjYGD4DwABAwEA"
    return h
ANA = seen(range(1, 31), range(1, 9)) + [{"id": f, "type": "movie", "name": "", "year": "", "poster": "", "last": "2004-01-01", "watched": "", "video": ""} for f in list(films)[:40:3]]

def scene(name, *steps, me="Ana", host=True, members=("Ana",), history=ANA, seed=1, lang="fr"):
    head = [(0, "seed", str(seed)), (0, "lang", lang), (0, "me", me), (0, "members", J(list(members))), (0, "history", J(history))]
    if host: head.append((0, "host", ""))
    path = out / "scenes" / f"{name}.tsv"
    path.parent.mkdir(exist_ok=True)
    path.write_text("".join(f"{t}\t{what}\t{a if isinstance(a, str) else J(a)}\n" for t, what, a in head + list(steps)))
P = lambda t, kind, **m: (t, "page", {"type": kind, **m})
def R(t, who, kind, **m): return (t, "room", {"type": kind, **m, "from": who})
def T(t, who, round, genres, titles=30): return R(t, who, "roulette-taste", round=round, genres=genres, titles=titles)
members = lambda t, *m: (t, "members", list(m))

scene("classic",
    P(300, "roulette", mode="classic", battle=False, mystery=False),
    T(700, "Bob", 1, {"Comedy": 0.6, "Drama": 0.35, "Crime": 0.05, "Horror": 0.3}),
    P(800, "roulette", mode="gem"),
    T(900, "Cleo", 0, {"War": 1}), T(950, "Cleo", 7, {"War": 1}),
    T(1100, "Cleo", 1, {"Drama": 0.5, "Sci-Fi": 0.5, "x" * 31: 1, "Romance": 2, "War": -3, "Family": None, "Sport": "0.25"}, titles=20000),
    T(1300, "Eve", 1, {"Action": 1}, titles=4),
    (1500, "room", {"type": "roulette-taste", "round": 1, "genres": {"Drama": "x"}, "titles": 30, "from": "Dan"}),
    (1600, "room", {"type": "roulette-taste", "round": "un", "genres": {}, "titles": 30, "from": "Dan"}),
    (1700, "room", {"type": "roulette-taste", "round": 1, "titles": "many", "from": "Dan"}),
    T(2100, "Dan", 1, {f"g{i}": 0.1 for i in range(39)} | {"Drama": 0.9, "Western": 0.9}, titles=16),
    (3000, "room", '{"type":"roulette-seen","round":1,"seen":$some,"from":"Bob"}'),
    R(3100, "Cleo", "roulette-seen", round=2, seen=["tt9000001"]), R(3200, "Cleo", "roulette-seen", round=1),
    R(3300, "Dan", "roulette-seen", round=1, seen=[None, 5, "x"]), R(3700, "Eve", "roulette-seen", round=1, seen=[]),
    P(4500, "roulette-done"), P(4550, "roulette-done", round=None), P(4600, "roulette-done", round=2), P(4650, "roulette-done", round="x"),
    R(4700, "Bob", "roulette-vote", round=1, yes=True),
    P(5000, "roulette-done", round="1"), P(5100, "roulette-done", round=1),
    P(5300, "roulette-vote", yes=True), R(5500, "Bob", "roulette-vote", round=1, yes=False), R(5700, "Bob", "roulette-vote", round=1, yes=True),
    R(5800, "Cleo", "roulette-vote", round=0, yes=False), R(5900, "Cleo", "roulette-vote", round=1, yes="true"), R(6100, "Dan", "roulette-vote", round=1),
    R(6300, "Eve", "roulette-vote", round=1, yes=True), R(8000, "Cleo", "roulette-vote", round=1, yes=True),
    (9500, "watched", "tt9999999"), (9600, "watched", "$winner"), P(9700, "roulette-feedback", good=True), P(9800, "roulette-feedback", good=False), (9900, "watched", "$winner"),
    P(10000, "roulette-go", id="$winner"), (10100, "watched", "$winner"), P(10200, "roulette-feedback"), P(10300, "roulette-go", id="tt9000002"), P(10400, "roulette-go", id="nm1"), P(10500, "roulette-go"),
    P(10600, "roulette-react", e="🔥"), P(10700, "roulette-react", e="❌"), R(10800, "Bob", "roulette-react", e="🍿"), R(10900, "Bob", "roulette-react", e="<b>"), (10950, "room", {"type": "roulette-react", "e": "💀"}),
    P(11000, "roulette-trailer", yt="abcdefghi-_"), P(11100, "roulette-trailer", yt="abcdefghi-_&"), P(11200, "roulette-trailer"),
    P(11300, "roulette-other"), R(11400, "Bob", "roulette-other"), (12000, "end", ""),
    members=("Ana", "Bob", "Cleo", "Dan"))

scene("silent",
    P(300, "roulette", mode="90s"), T(2000, "Cleo", 1, {"Comedy": 0.6, "Drama": 0.35}), P(6000, "roulette"),
    P(20000, "roulette-vote", yes=True), R(46000, "Cleo", "roulette-vote", round=1, yes=False), P(47000, "roulette-vote", yes=True), P(59000, "roulette-vote", yes=True),
    P(60000, "roulette-done", round=1), P(60500, "roulette-go", id="$winner"), (61000, "end", ""),
    members=("Ana", "Bob", "Cleo"), seed=2)

scene("battle",
    P(300, "roulette", mode="nanar", battle=True, mystery=True), T(700, "Bob", 1, {"Comedy": 0.8, "Horror": 0.2}), R(1700, "Bob", "roulette-seen", round=1, seen=[]),
    P(62500, "roulette-vote", yes=False), R(62700, "Bob", "roulette-vote", round=1, yes=False),
    P(65000, "roulette", mode="nanar", battle=True), T(65500, "Bob", 2, {"Comedy": 0.8, "Horror": 0.2}), R(66500, "Bob", "roulette-seen", round=2, seen=[]),
    P(68000, "roulette-done", round=2), R(68300, "Bob", "roulette-vote", round=1, yes=False), P(68500, "roulette-vote"), R(68700, "Bob", "roulette-vote", round=2, yes=True), (71500, "end", ""),
    members=("Ana", "Bob"), seed=3)

draws = [dict(mode=m) for m in ("horror", "nanar", "90s", "gem", "short", "classic", "disco")] + [
    dict(source="genres", genres=["Western", "War"]), dict(source="genres", genres=["Horror"], mode="gem", battle=True), dict(source="genres", genres=["Drama", "Comedy", "Crime", "Action", "War"], mode="90s"),
    dict(source="genres", genres=["drama"]), dict(source="genres", genres=["Documentary", "Sport"], mode="nanar", mystery=True), dict(battle=True), dict(source="?"), dict(), dict(), dict()]
scene("modes", *[P(1000 + i * 700, "roulette", **d) for i, d in enumerate(draws)], (14000, "end", ""), seed=4)
scene("modes-nobody", *[P(500 + i * 700, "roulette", **d) for i, d in enumerate(draws)], (13500, "end", ""), history=[], seed=5)

scene("fallback",
    (0, "answer", '/catalog/movie/[^/]+/genre=(Horror|199\\d).*\t0\t200\t{"metas":[]}'),
    P(500, "roulette", mode="horror"), P(1500, "roulette", mode="90s", battle=True, mystery=True), P(2500, "roulette", source="genres", genres=["Horror"], mode="horror"),
    (3000, "answer", "/catalog/.*\t0\t503\t"), P(3200, "roulette", mode="gem"), P(3700, "roulette"),
    (4200, "answer", '/catalog/.*\t0\t200\t{"metas":[{"id":"tt9000901","name":"Seul","imdbRating":"8","runtime":"~99 min"}]}'), P(4400, "roulette", battle=True),
    (4900, "answer", '/catalog/.*\t0\t200\t{"metas":[{"id":"tt9000901","runtime":"99999999999 min"}]}'), P(5100, "roulette"),
    (5600, "answer", '/catalog/.*\t0\t200\t{"metas":{}}'), P(5800, "roulette"),
    (6300, "end", ""), seed=6)

full = lambda n: J([{"Id": f"tt6{i:06}", "Name": f"Film {i}", "Year": "1999", "Poster": None, "Genres": ["Drama"], "Rating": 7.0, "Minutes": 100, "Trailer": None, "By": "Bob"} for i in range(n)])
scene("list",
    P(200, "roulette-list-get"), R(300, "Bob", "roulette-list-get"), P(400, "roulette", source="list"),
    P(1000, "roulette-list-add", id="tt9000001"), R(1500, "B" * 31 + "🔥", "roulette-list-add", id="tt9000002"), R(2000, "Bob", "roulette-list-add", id="tt9000002"),
    P(2500, "roulette-list-add", id="tt7000001"), P(2700, "roulette-list-add", id="tt7000002"), P(2900, "roulette-list-add", id="tt7000003"), P(3100, "roulette-list-add", id="tt7000004"), P(3300, "roulette-list-add", id="tt404"),
    P(3500, "roulette-list-add", id="nope"), P(3600, "roulette-list-add"), R(3700, "Bob", "roulette-list-add", id=5), P(3750, "roulette-list-remove", id="x"), P(3800, "roulette-list-remove", id="tt1"), R(3900, "Bob", "roulette-list-remove", id="tt7000002"),
    R(4000, "Bob", "roulette-list-clear"), R(4050, "Bob", "roulette-list", films=[]), (4100, "room", {"type": "roulette-list-add", "id": "tt9000005"}), P(4150, "roulette-list-other"), P(4300, "roulette-list-add", id="tt9000017"),
    P(5000, "roulette", source="list", mode="gem", battle=True, mystery=True, genres=["Drama"]), P(5500, "roulette-done", round=2), P(5800, "roulette-vote", yes=False),
    P(7500, "roulette", source="list"), P(8000, "roulette-done", round=3), P(8300, "roulette-vote", yes=True), P(11500, "roulette", source="list", battle=True), P(11800, "roulette-veto"),
    P(12000, "roulette-go", id="$winner"), P(12500, "roulette-list-clear"), P(12600, "roulette-list-clear"), P(12700, "roulette-list-add", id="tt9000004"),
    P(13200, "roulette", source="list"), P(13500, "roulette-done", round=5), P(13700, "roulette-vote"), P(15200, "roulette", source="list", battle=True),
    P(16000, "roulette-list-add", id="tt7000005"), P(17000, "roulette-list-remove", id="tt9000004"), P(17500, "roulette-list-add", id="tt7000011"), (25500, "end", ""),
    members=("Ana",), seed=7)
scene("list-full",
    (0, "file", "roulette-list.json\t" + full(49)), P(200, "roulette-list-add", id="tt9000001"), R(230, "Bob", "roulette-list-add", id="tt7000010"), R(1500, "Bob", "roulette-list-add", id="tt9000003"), R(1700, "Bob", "roulette-list-add", id="tt6000003"),
    P(2000, "roulette", source="list", battle=True), P(2500, "roulette", source="list"), P(3000, "roulette-go", id="tt6000003"), (3500, "end", ""), seed=8)
scene("list-odd",
    (0, "file", 'roulette-list.json\t[{"Id":"tt6000001"}]'), P(200, "roulette-list-get"), P(400, "roulette", source="list"), (800, "file", "roulette-list.json\tbroken"), P(1000, "roulette-list-get"),
    P(1200, "roulette-list-add", id="tt9000001"), (1700, "end", ""), seed=9)

spin = {"round": 4, "by": "Bob", "mode": "gem", "reels": [[0]], "picks": [0], "eliminated": [], "winner": 0, "vetoUsed": ["Cleo"], "items": [{"id": "tt9000001", "name": "Le Phare", "rating": 7.5}], "extra": {"a": [1, 2.50, None]}}
scene("guest",
    P(200, "roulette", mode="gem"), P(250, "roulette-go", id="tt9000001"), P(300, "roulette-done", round=0), P(350, "roulette-vote", yes=True),
    R(500, "Bob", "roulette-ask", round=4, by="Bob"), R(1200, "Bob", "roulette-check", round=4, ids=["tt8000001", "tt9000001", "tt9000002", 5, None, "tt8000101"] + [f"x{i}" for i in range(56)] + ["tt9000004", "tt8000002"]),
    R(1500, "Bob", "roulette-ask", round="5"), (1700, "room", {"type": "roulette-ask", "by": None}), R(1900, "Bob", "roulette-ask", round=1.5, by=5), R(2100, "Bob", "roulette-ask", round=99999999999), R(2200, "Bob", "roulette-check", round=9),
    R(2500, "Bob", "roulette-spin", **spin), R(2700, "Bob", "roulette-spin", round=6), R(2800, "Bob", "roulette-spin", round=6, vetoUsed=["Ana", 5]), R(2900, "Bob", "roulette-spin", round=6, vetoUsed="Ana"), R(2950, "Bob", "roulette-spin", round=6, host=True, stats=1),
    R(3000, "Bob", "roulette-vote-open", round=6, seconds=12), P(3100, "roulette-vote", yes=True), P(3150, "roulette-vote", yes=1), P(3200, "roulette-veto"), R(3300, "Bob", "roulette-votes", round=6, yes=1, no=0, result="yes"),
    R(3400, "Bob", "roulette-vetoed", by="Ana"), R(3500, "Bob", "roulette-error"), R(3550, "Bob", "roulette-error", round="x"),
    R(3600, "Bob", "roulette-open", id="tt9000001", name="Le Phare"), R(3700, "Bob", "roulette-open", id="tt9000001", name="n" * 80), R(3800, "Bob", "roulette-open", id="tt9000002", name="n" * 79 + "🔥"), (3850, "watched", "tt9000002"),
    R(3900, "Bob", "roulette-open", id="tt9000003", name=5), R(4000, "Bob", "roulette-open", id="tt12345678901", name="x"), R(4050, "Bob", "roulette-open", id=5), R(4100, "Bob", "roulette-open", id="tt9000001\n"), (4200, "watched", "tt9000001\n"), P(4300, "roulette-feedback", good=1),
    R(4400, "Bob", "roulette-taste", round=6, genres={"Drama": 1}, titles=9), R(4500, "Bob", "roulette-seen", round=6, seen=[]), R(4600, "Bob", "roulette-vote", round=6, yes=True), R(4700, "Bob", "roulette-veto", round=6), R(4800, "Bob", "roulette-react", e="👏"), P(4900, "roulette-react", e="👏"),
    P(5000, "roulette-list-get"), P(5100, "roulette-list-get", id="tt1"), P(5200, "roulette-list-add", id="tt1"), P(5300, "roulette-list-add", id="x"), P(5400, "roulette-list-remove", id="tt1"), P(5500, "roulette-list-clear"), P(5550, "roulette-list-other", id="tt1"),
    R(5600, "Bob", "roulette-list", films=[{"id": "tt1", "rating": 7.0}], max=50, note="full", host=True), R(5700, "Bob", "roulette-list-get"), R(5800, "Bob", "roulette-list-add", id="tt9000001"), P(5900, "roulette-trailer", yt="ABCDEFGHIJK"), (6500, "end", ""),
    host=False, members=("Ana", "Bob"), seed=10, lang="en")

scene("down", (0, "answer", ".*\t0\t500\t"), P(300, "roulette"), P(1000, "roulette", mode="gem"), P(1500, "roulette-list-add", id="tt9000001"), (2000, "end", ""), seed=11)
scene("detached", P(300, "roulette", mode="gem"), P(900, "roulette-done", round=1), (1500, "end", ""), history="detached", seed=12)
scene("page-stuck", P(300, "roulette"), P(900, "roulette-vote", yes=True), P(1200, "roulette", source="list"), (1500, "history", J(ANA)), P(1700, "roulette"), (2500, "end", ""), history="timeout", seed=13)
scene("guest-stuck", R(300, "Bob", "roulette-ask", round=1, by="Bob"), R(600, "Bob", "roulette-check", round=1, ids=["tt8000001"]), (900, "history", J("detached")), R(1100, "Bob", "roulette-ask", round=2, by="Bob"), R(1300, "Bob", "roulette-check", round=2, ids=["tt8000001"]), (1700, "end", ""),
    host=False, members=("Ana", "Bob"), history="timeout", seed=14)

scene("round-zero", P(200, "roulette-vote", yes=True), P(1600, "roulette-vote", yes=False), R(1700, "Bob", "roulette-vote", round=0, yes=False), R(3000, "Bob", "roulette-vote", round=0, yes=True), P(3200, "roulette-veto"), P(3300, "roulette-done", round=0), P(3400, "roulette-go", id="tt9000001"), (6000, "end", ""), members=(), seed=15)

scene("slow",
    (0, "answer", '/meta/.*\t4000\t200\t{"meta":{"genres":["War","Drama"]}}'), (0, "answer", '/catalog/movie/imdbRating/.*\t7000\t200\t{"metas":[]}'),
    P(300, "roulette"), P(17000, "roulette"), P(23500, "roulette"), (30500, "end", ""), seed=16)

scene("leaving",
    P(300, "roulette"), T(700, "Bob", 1, {"Comedy": 0.5, "Drama": 0.2, "Crime": 0.3}), members(1000, "Ana", "Bob", "Dan"), T(1500, "Dan", 1, {"Drama": 1}),
    members(9000, "Ana", "Dan"), R(9500, "Dan", "roulette-seen", round=1, seen=[]),
    P(15000, "roulette-done", round=1), P(15300, "roulette-vote", yes=True), members(15500, "Ana"), R(15700, "Dan", "roulette-vote", round=1, yes=False), P(18000, "roulette-vote", yes=False),
    members(18500, "Ana", "Dan"), P(19000, "roulette"), T(19400, "Dan", 1, {"War": 1}), T(19800, "Dan", 2, {"Drama": 1}), R(20800, "Dan", "roulette-seen", round=2, seen=[]),
    R(21500, "Dan", "roulette-veto", round=1), R(21600, "Dan", "roulette-veto", round=2), R(21700, "Dan", "roulette-veto", round=2), P(21800, "roulette-done", round=2), P(21900, "roulette-veto"), P(22000, "roulette-veto"), P(22100, "roulette-go", id="$winner"),
    P(23000, "roulette"), T(23400, "Dan", 3, {"Drama": 1}), R(24400, "Dan", "roulette-seen", round=3, seen=[]), R(25000, "Dan", "roulette-veto", round=3), R(25100, "Dan", "roulette-ask", round=9, by="Dan"), (26000, "end", ""),
    members=("Ana", "Bob", "Cleo"), seed=17)

crowd = {"Zoé": {"Drama": 0.7, "Crime": 0.6}, "bob": {"Comedy": 1, "Drama": 0.01}, "Bob": {"Drama": 0.7, "Crime": 0.6}, "🔥": {"Sci-Fi": 0.9, "Action": 0.8}, "￮": {"Drama": 0.3, "Sci-Fi": 0.3, "Comedy": 0.3}, "Ana": {"Horror": 1}}
scene("crowd",
    P(300, "roulette", battle=True), *[T(600 + 50 * i, who, 1, g, titles=20) for i, (who, g) in enumerate(crowd.items())],
    *[R(1800 + 50 * i, who, "roulette-seen", round=1, seen=[]) for i, who in enumerate(crowd)], (3000, "end", ""),
    members=list(crowd), seed=18)

# More films than the room is asked about, and enough turns for the first ones shown to come back.
plenty = [{"id": f"tt98{i:05}", "name": f"Film {i}", "year": "1999", "genres": [("Drama", "Comedy", "Crime")[i % 3]], "imdbRating": str(6 + (i * 37 % 101) / 34)[:4], "runtime": "100 min"} for i in range(100)]
scene("plenty",
    (0, "answer", f"/catalog/.*\t0\t200\t{J({'metas': plenty})}"),
    *[P(500 + i * 600, "roulette") for i in range(7)],
    members(4800, "Ana", "Bob"), P(5000, "roulette"), T(5400, "Bob", 8, {"Drama": 0.6, "Comedy": 0.4}), R(6400, "Bob", "roulette-seen", round=8, seen=[f"tt98{i:05}" for i in range(0, 100, 7)]),
    members(7500, "Ana"), P(7700, "roulette", battle=True), P(8300, "roulette"), (9000, "end", ""), seed=19)
