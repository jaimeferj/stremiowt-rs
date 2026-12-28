using Obj = System.Collections.Generic.Dictionary<string, object>;
using List = System.Collections.ArrayList;

namespace StremioWT
{
    partial class Session
    {
        internal static Obj OptionsOf(Obj msg)
        {
            var o = Options(msg);
            return new Obj { ["mode"] = o.mode, ["battle"] = o.battle, ["mystery"] = o.mystery, ["source"] = o.source, ["genres"] = o.genres };
        }
    }

    // One line per case: kind TAB input TAB output, both JSON. Everything here is invented.
    // Doubles that matter to the last bit are written as their 16 hex digits.
    static class Cases
    {
        static readonly StreamWriter Out = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };
        static readonly System.Random rng = new System.Random(36); // the inputs; the draws use StremioWT.Random
        static readonly string[] AllGenres = Taste.Genres.Concat(new[] { "Film-Noir", "Music", "Adult", "Game-Show" }).ToArray();
        static readonly string[] Modes = { "classic", "horror", "nanar", "90s", "gem", "short" };

        static string J(object o) => Program.Json.Serialize(o);
        static object P(string s) => Program.Json.Deserialize<object>(s);
        static string Bits(double d) => BitConverter.DoubleToInt64Bits(d).ToString("x16");
        // The input is read back from its text, so both sides start from exactly the same thing.
        static void Case(string kind, object input, Func<Obj, object> run) => Text(kind, J(input), run);
        static void Text(string kind, string json, Func<Obj, object> run)
        {
            string got;
            try { got = J(run((Obj)P(json))); } catch (Exception e) when (!(e is InvalidCastException && Environment.GetEnvironmentVariable("WT_LOG") != null)) { got = "THROW"; }
            Out.WriteLine(kind + "\t" + json + "\t" + got);
        }

        static T[] Some<T>(T[] from, int max) => from.OrderBy(_ => rng.Next()).Take(rng.Next(max + 1)).ToArray();
        static string Tt(int n) => "tt" + n.ToString("0000000");
        static int I(object o) => Convert.ToInt32(o);
        static double D(object o) => Convert.ToDouble(o);
        static List<string> Strings(object o) => ((List)o).Cast<string>().ToList();

        static Obj RandomProfile()
        {
            var g = new Obj();
            foreach (var x in Some(AllGenres, 12)) g[x] = Math.Round(rng.NextDouble() * (rng.Next(4) == 0 ? 0.03 : 1), 3);
            return new Obj { ["genres"] = g, ["titles"] = rng.Next(3) == 0 ? rng.Next(8) : rng.Next(60) };
        }
        static TasteProfile Profile(object o)
        {
            var d = (Obj)o;
            return new TasteProfile { Titles = I(d["titles"]), Genres = ((Obj)d["genres"]).ToDictionary(kv => kv.Key, kv => D(kv.Value)) };
        }
        static Obj RandomFilm(int ids) => new Obj
        {
            ["id"] = Tt(rng.Next(ids)), ["genres"] = Some(AllGenres, 5), ["rating"] = Math.Round(rng.NextDouble() * 10, 1),
            ["minutes"] = rng.Next(4) == 0 ? 0 : rng.Next(40, 200), ["year"] = rng.Next(12) == 0 ? null : rng.Next(1970, 2026).ToString(),
        };
        static RouletteFilm Film(object o)
        {
            var d = (Obj)o;
            return new RouletteFilm { Id = (string)d["id"], Genres = Strings(d["genres"]), Rating = D(d["rating"]), Minutes = I(d["minutes"]), Year = (string)d["year"], Name = "x" };
        }
        static Obj Show(RouletteFilm f) => f == null ? null : new Obj
        {
            ["id"] = f.Id, ["name"] = f.Name, ["year"] = f.Year, ["poster"] = f.Poster, ["genres"] = f.Genres, ["rating"] = Bits(f.Rating), ["minutes"] = f.Minutes, ["trailer"] = f.Trailer,
        };
        static Obj Show(StremioFilm f, string today) => new Obj
        {
            ["id"] = f.ImdbId, ["type"] = f.Type, ["title"] = f.Title, ["year"] = f.Year, ["poster"] = f.Poster, ["date"] = f.WatchedDate == today ? "today" : f.WatchedDate,
            ["episodes"] = f.EpisodesWatched, ["last"] = f.LastEpisode,
        };

        static string Watched(byte[] bits, bool noise = false)
        {
            var ms = new MemoryStream();
            using (var z = new ZLibStream(ms, CompressionLevel.Optimal, true)) z.Write(bits, 0, bits.Length);
            var b = ms.ToArray();
            if (noise) b[rng.Next(b.Length)] ^= (byte)(1 << rng.Next(8));
            return "tt0000001:1:8:8:" + Convert.ToBase64String(b);
        }

        static void History()
        {
            Case("script", new Obj(), _ => Journal.HistoryScript.Replace("\r\n", "\n"));
            Obj Item(string type, object last, object watched = null, object video = null, string year = "1999", object name = null) =>
                new Obj { ["id"] = "tt0000001", ["type"] = type, ["name"] = name ?? "Un film", ["year"] = year, ["poster"] = "https://x.test/a.jpg", ["last"] = last, ["watched"] = watched ?? "", ["video"] = video ?? "" };
            void Case1(object item) => Case("history", new Obj { ["page"] = new List { item } }, i =>
            {
                var today = DateTime.Now.ToString("yyyy-MM-dd");
                return Journal.ParseHistory(i["page"]).Select(f => Show(f, today)).ToList();
            });
            foreach (var last in new object[] { "", "2024-03-01T20:11:05.123Z", "2024-03-01T23:30:00.000Z", "2024-07-01T22:00:00Z", "2024-07-01T21:59:59.999Z", "2024-03-31T00:59:59Z", "2024-12-31T23:00:00Z",
                "2024-03-01T20:11:05Z", "2024-03-01T20:11:05.1Z", "2024-03-01T20:11:05.123456789Z", "2024-03-01T20:11:05.123456789012Z", "2024-03-01T22:59:59.99999999Z", "2024-03-01T20:11Z", "2024-03-01T20Z", "2024-03-01", "2024-3-1", "2024-03-01T23:30:00", "2024-03-01 23:30:00", "2024-03-01 23:30:00Z",
                "2024-03-01T23:30:00+02:00", "2024-03-01T20:30:00-0500", "2024-03-01T20:30:00-05", "2024-03-01T20:30:00 +01:00", "  2024-03-01T20:11:05Z  ", "2024-02-30T00:00:00Z", "2023-02-29", "2024-02-29T23:59:59Z", "2024-13-01", "2024-00-10", "2024-03-01T24:00:00Z", "2024-03-01T23:60:00Z", "2024-03-01T23:59:60Z",
                "1970-01-01T00:00:00.000Z", "0001-01-01T00:00:00Z", "0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59Z", "9999-12-31T23:59:59-01:00", "10000-01-01T00:00:00Z", "+010000-01-01T00:00:00.000Z", "-000001-01-01T00:00:00.000Z", "24-03-01", "2024-03", "2024", "20240301", "20240301T201105Z", "1709323865", "x", "null",
                "2024-03-01t20:11:05z", "2024-03-01T20:11:05.Z", "2024-03-01T20:11:05,123Z", "2024-03-01T1:2:3Z", "2024-03-01T20:11:05ZZ", "2024-03-01T20:11:05Zx", "2024-03-01T20:11:05+15:00", "2024-03-01T20:11:05+14:00", "2024-03-01T20:11:05+00:00", "2024-03-01T20:11:05GMT", 1709323865, 1709323865123, null, true, new List() }) Case1(Item("movie", last));
            foreach (var year in new[] { "", "1999", "1999-2003", "1999–", "99", "2021-", "null", "🔥🔥🔥" }) foreach (var type in new[] { "movie", "series", "channel" }) Case1(Item(type, "2024-03-01", year: year));
            foreach (var video in new object[] { "", "tt1", "tt1:1", "tt1:1:2", "tt1:01:002", "tt1: 1 : 2 ", "tt1:-1:2", "tt1:a:2", "tt1:1:b", "tt1:1:2:3", "::", ":1:2", "tt1:99999999999:1", null, 5 }) Case1(Item("series", "2024-03-01", "", video));
            foreach (var watched in new object[] { "", null, 5, "x", ":", "tt1:1:8:8:", "tt1:1:8:8:AA==", "tt1:1:8:8:eJw=", "tt1:1:8:8:eJz", "tt1:1:8:8:eJ z7DwABAQEA", "tt1:1:8:8:eJz7 DwA BAQEA", "tt1:1:8:8:eJz7DwABAQEA:", "eJz7DwABAAEA", "eJz7DwABAAEB", "eJz7DwABAAEBAAAA", "eJz7Dw==", "eJz7Dx==", "eJz7DwAB", "eJz7DwA=", "eA==", "eJw=", "eJwBAQD+/wc=", "eJwBAgD9/wcH", "eJwBAgD9/wc=" }) Case1(Item("series", "2024-03-01", watched));
            for (int i = 0; i < 80; i++) { var b = new byte[rng.Next(1, 60)]; rng.NextBytes(b); if (i % 2 == 0) for (int k = 0; k < b.Length; k++) b[k] = (byte)(rng.Next(3) == 0 ? 255 : 0); Case1(Item("series", "2024-03-01", Watched(b, i % 4 > 1))); }
            { var b = new byte[20000]; Array.Fill(b, (byte)255); Case1(Item("series", "2024-03-01", Watched(b))); }
            Case1(5); Case1(null); Case1(new Obj()); Case1(new Obj { ["id"] = 5 }); Case1(new Obj { ["id"] = null });
            foreach (var gone in new[] { "id", "type", "name", "year", "poster", "last", "watched", "video" })
                foreach (var how in new[] { 0, 1, 2 })
                    foreach (var type in new[] { "movie", "series" }) { var it = Item(type, "2024-03-01"); if (how == 0) it.Remove(gone); else it[gone] = how == 1 ? null : (object)7; Case1(it); }
            foreach (var page in new object[] { null, 5, "x", new Obj { ["id"] = "tt1" }, new List() }) Case("history", new Obj { ["page"] = page }, i => Journal.ParseHistory(i["page"]).Select(f => Show(f, "")).ToList());
        }

        static void Tastes()
        {
            for (int n = 0; n < 120; n++)
            {
                int ids = rng.Next(1, 90);
                var genres = new Obj();
                for (int i = 0; i < ids; i++) if (rng.Next(6) > 0) genres[Tt(i)] = Some(AllGenres, 6);
                var history = Enumerable.Range(0, ids).Select(i => (object)new Obj
                {
                    ["id"] = Tt(i), ["type"] = new[] { "movie", "movie", "series", "series", "channel" }[rng.Next(5)], ["episodes"] = rng.Next(3) == 0 ? 0 : rng.Next(300),
                    ["date"] = new DateTime(2026, 12, 28).AddDays(-rng.Next(n % 3 == 0 ? 95 : 900)).ToString("yyyy-MM-dd"),
                }).ToList();
                Case("build", new Obj { ["today"] = "2026-12-28", ["genres"] = genres, ["history"] = history }, i =>
                {
                    var list = ((List)i["history"]).Cast<Obj>().Select(h => new StremioFilm { ImdbId = (string)h["id"], Type = (string)h["type"], EpisodesWatched = I(h["episodes"]), WatchedDate = (string)h["date"] }).ToList();
                    var p = Taste.Build(list, ((Obj)i["genres"]).ToDictionary(kv => kv.Key, kv => Strings(kv.Value)), DateTime.Parse((string)i["today"]));
                    return new Obj { ["recent"] = Taste.Recent(list).Select(f => f.ImdbId).ToList(), ["genres"] = p.Genres, ["titles"] = p.Titles };
                });
            }
            for (int n = 0; n < 200; n++)
                Case("merge", new Obj { ["profiles"] = Enumerable.Range(0, rng.Next(5)).Select(_ => RandomProfile()).ToList() }, i =>
                {
                    var (combined, avoided) = Taste.Merge(((List)i["profiles"]).Cast<object>().Select(Profile));
                    return new Obj { ["combined"] = combined.ToDictionary(kv => kv.Key, kv => (object)Bits(kv.Value)), ["avoided"] = avoided.ToList(), ["top"] = Taste.TopGenres(combined, 6) };
                });
            for (int n = 0; n < 150; n++)
                Case("rank", new Obj { ["mode"] = Modes[n % 6], ["profiles"] = Enumerable.Range(0, rng.Next(4)).Select(_ => RandomProfile()).ToList(), ["seen"] = Enumerable.Range(0, 10).Select(_ => Tt(rng.Next(60))).ToList(),
                    ["pool"] = Enumerable.Range(0, rng.Next(60)).Select(_ => RandomFilm(60)).ToList() }, i =>
                {
                    var (combined, avoided) = Taste.Merge(((List)i["profiles"]).Cast<object>().Select(Profile));
                    return Taste.Rank(((List)i["pool"]).Cast<object>().Select(Film), combined, avoided, new HashSet<string>(Strings(i["seen"])), (string)i["mode"]).Select(f => new List { f.Id, Bits(f.Score) }).ToList();
                });
            foreach (var mode in Modes)
                foreach (var rating in new[] { 0, 2.4, 2.5, 5.4, 5.5, 5.6, 5.7, 5.9, 6, 7.2, 7.3, 10 })
                    foreach (var minutes in new[] { 0, 69, 70, 100, 101 })
                        foreach (var year in new[] { "1989", "1990", "1999", "2000", "199", "", null })
                            foreach (var genres in new[] { new[] { "Horror" }, new[] { "Drama" } })
                                if (minutes == 70 || year == "1990")
                                    Case("accepts", new Obj { ["mode"] = mode, ["film"] = new Obj { ["id"] = "tt1", ["genres"] = genres, ["rating"] = rating, ["minutes"] = minutes, ["year"] = year } }, i => RouletteMode.Accepts((string)i["mode"], Film(i["film"])));
            for (int n = 0; n < 200; n++)
                Case("compat", new Obj { ["a"] = RandomProfile(), ["b"] = RandomProfile() }, i => Taste.Compatibility(Profile(i["a"]), Profile(i["b"])));
            for (int n = 0; n < 150; n++)
                Case("fit", new Obj { ["people"] = new[] { "Zoé", "Ana", "bob", "Bob", "🔥", "￮", "Émile" }.OrderBy(_ => rng.Next()).Take(rng.Next(5)).ToDictionary(x => x, x => (object)RandomProfile()), ["genres"] = Some(AllGenres, 5) }, i =>
                    Taste.BestFit(((Obj)i["people"]).ToDictionary(kv => kv.Key, kv => Profile(kv.Value)), new RouletteFilm { Genres = Strings(i["genres"]) }));
        }

        static void Draws()
        {
            for (int n = 0; n < 200; n++)
            {
                var films = Enumerable.Range(0, rng.Next(1, 80)).Select(_ => Math.Round(rng.NextDouble() * (rng.Next(5) == 0 ? 0 : 1.4), 3)).ToList();
                List<RouletteFilm> Films(Obj i) => ((List)i["scores"]).Cast<object>().Select((s, k) => new RouletteFilm { Id = Tt(k), Score = D(s) }).ToList();
                Case("pick", new Obj { ["seed"] = n, ["scores"] = films.Take(12).ToList() }, i => { Random.Seed((ulong)I(i["seed"])); return Taste.PickWinner(Films(i), new Random(0)); });
                Case("eliminate", new Obj { ["seed"] = n, ["scores"] = films.Take(n % 6 + 1).ToList() }, i => { Random.Seed((ulong)I(i["seed"])); return Taste.EliminationOrder(Films(i), new Random(0)); });
                Case("sample", new Obj { ["seed"] = n, ["size"] = n % 2 == 0 ? 12 : 20, ["scores"] = films, ["recent"] = Enumerable.Range(0, rng.Next(48)).Select(_ => Tt(rng.Next(80))).ToList() }, i =>
                {
                    Random.Seed((ulong)I(i["seed"]));
                    return Taste.SampleReel(Films(i), I(i["size"]), new Random(0), new HashSet<string>(Strings(i["recent"]))).Select(f => f.Id).ToList();
                });
            }
            // Sizes and numbers of films at which the pool's limits show.
            foreach (var (size, count) in new[] { (5, 80), (12, 61), (13, 90), (20, 101), (20, 140) })
                for (int n = 0; n < 4; n++)
                    Case("sample", new Obj { ["seed"] = n, ["size"] = size, ["scores"] = Enumerable.Range(0, count).Select(k => k * 37 % 101 / 100.0).ToList(), ["recent"] = new List<string>() }, i =>
                    {
                        Random.Seed((ulong)I(i["seed"]));
                        return Taste.SampleReel(((List)i["scores"]).Cast<object>().Select((s, k) => new RouletteFilm { Id = Tt(k), Score = D(s) }).ToList(), I(i["size"]), new Random(0), new HashSet<string>()).Select(f => f.Id).ToList();
                    });
            for (int n = 0; n < 120; n++)
                Case("urls", new Obj { ["seed"] = n, ["mode"] = Modes[n % 6], ["genres"] = Some(AllGenres, 3) }, i =>
                {
                    Random.Seed((ulong)I(i["seed"]));
                    Program.Catalog.Asked.Clear();
                    Taste.Candidates(Strings(i["genres"]), new Random(0), (string)i["mode"]).Wait();
                    return Program.Catalog.Asked.ToList();
                });
            foreach (var genre in new[] { "Sci-Fi", "a b", "é&=?/#", "🔥" })
                Case("urls", new Obj { ["seed"] = 1, ["mode"] = "classic", ["genres"] = new[] { genre } }, i =>
                {
                    Random.Seed(1);
                    Program.Catalog.Asked.Clear();
                    Taste.Candidates(Strings(i["genres"]), new Random(0), "classic").Wait();
                    return Program.Catalog.Asked.ToList();
                });
        }

        static void Films()
        {
            void Film1(string json) => Text("film", json, i => Show(Taste.ToFilm(i)));
            Film1("{}");
            Film1("{\"id\":\"tt0000001\"}");
            Film1("{\"id\":\"tt0000001\",\"name\":\"Le Phare\",\"year\":\"2019\",\"poster\":\"https://x.test/p.jpg\",\"genres\":[\"Drama\",\"Horror\"],\"imdbRating\":\"7.4\",\"runtime\":\"109 min\",\"trailerStreams\":[{\"title\":\"a\",\"ytId\":\"Hyag7lR8CPA\"}]}");
            foreach (var id in new[] { "\"tt1\"", "\"tt12345678901234\"", "\"TT1\"", "\"tt\"", "\"tt1 \"", "\"tt1\\n\"", "\"tt1\\n\\n\"", "\" tt1\"", "\"tt٣\"", "\"tt𝟎\"", "\"xtt1\"", "\"kitsu:1\"", "5", "null", "[]" }) Film1("{\"id\":" + id + "}");
            foreach (var y in new[] { "\"\"", "\"19\"", "\"1999\"", "\"1999-2003\"", "\"2003–\"", "1999", "1999.0", "1.5", "12345678901", "null", "true", "false", "[]", "[1999]", "{}", "\"🔥🔥🔥\"", "\"199🔥\"" }) { Film1("{\"id\":\"tt1\",\"year\":" + y + ",\"releaseInfo\":\"2001\"}"); Film1("{\"id\":\"tt1\",\"releaseInfo\":" + y + "}"); }
            foreach (var r in new[] { "\"7.4\"", "7.4", "7", "\"7\"", "\" 7.4 \"", "\"7,4\"", "\"1,234.5\"", "\"\"", "\"N/A\"", "\"7.4/10\"", "null", "true", "[]", "{}", "\"1e1\"", "\"-1\"", "\"+5\"", "\"(5)\"", "\"NaN\"", "\"Infinity\"", "\"-Infinity\"", "\"1e999\"", "\".5\"", "\"5.\"", "\"0x5\"", "1e1", "7.40", "0.1", "\"nan\"", "\"inf\"", "\"8.1\\u0000\"", "\"٧\"" }) Film1("{\"id\":\"tt1\",\"imdbRating\":" + r + "}");
            foreach (var r in new[] { "\"109 min\"", "\"109\"", "\"1h 49min\"", "\"min\"", "\"\"", "109", "null", "\"~95 min\"", "\"-95\"", "\"2147483647\"", "\"2147483648\"", "\"99999999999999999999\"", "\"٩٥ min\"", "\"𝟗𝟓 95\"", "\"0095\"", "\"1.5h\"" }) Film1("{\"id\":\"tt1\",\"runtime\":" + r + "}");
            foreach (var g in new[] { "[]", "null", "\"Drama\"", "[\"Drama\"]", "[\"Drama\",null,5,\"War\"]", "[\"a\",\"b\",\"c\",\"d\",\"e\",\"f\",\"g\"]", "[1,2,3,4,5,6,\"g\"]", "{}", "[\"Drama\",\"Drama\"]" }) { Film1("{\"id\":\"tt1\",\"genres\":" + g + ",\"genre\":[\"Sport\"]}"); Film1("{\"id\":\"tt1\",\"genre\":" + g + "}"); }
            foreach (var t in new[] { "[]", "null", "5", "{}", "[{}]", "[{\"ytId\":\"abc\"},{\"ytId\":\"abcdefghi-_\"}]", "[{\"ytId\":5},{\"ytId\":\"abcdefghijk\"},{\"ytId\":\"ABCDEFGHIJK\"}]", "[null,\"abcdefghijk\",{\"ytId\":\"abcdefghijk\\n\"}]", "[{\"ytId\":\"abcdefghijkl\"}]", "[{\"ytId\":\"abcdefghi&=\"}]", "[{\"ytId\":\"abcdefghijé\"}]" }) Film1("{\"id\":\"tt1\",\"trailerStreams\":" + t + "}");
            foreach (var n in new[] { "null", "5", "\"\"", "\"é\"" }) { Film1("{\"id\":\"tt1\",\"name\":" + n + "}"); Film1("{\"id\":\"tt1\",\"poster\":" + n + "}"); }

            void Options1(string json) => Text("options", json, i => Session.OptionsOf(i));
            foreach (var source in new[] { null, "taste", "genres", "list", "x", "LIST" })
                foreach (var genres in new[] { null, "[]", "[\"Drama\",\"War\"]", "[\"drama\",\"Adult\",5,null]", "[\"Drama\",\"Drama\",\"War\",\"Crime\",\"x\",\"Sport\",\"Horror\"]", "\"Drama\"" })
                    foreach (var mode in new[] { null, "\"gem\"", "\"Gem\"", "\"90s\"", "5" })
                        Options1("{\"type\":\"roulette\"" + (source == null ? "" : ",\"source\":\"" + source + "\"") + (genres == null ? "" : ",\"genres\":" + genres) + (mode == null ? "" : ",\"mode\":" + mode) + ",\"battle\":" + (mode == null ? "1" : "true") + (mode == "5" ? ",\"mystery\":true" : ",\"mystery\":\"true\"") + "}");
            Options1("{\"source\":5,\"battle\":false,\"mystery\":null}");
        }

        // What each file says after being read, and what is written back once something changes.
        static void Files()
        {
            var path = Path.Combine(Program.DataDir, "roulette.json");
            void Stats(string text) => Case("stats", new Obj { ["file"] = text }, i =>
            {
                File.WriteAllText(path, (string)i["file"]);
                var s = RouletteStats.Load();
                var picked = RouletteStats.Picked("tt7", "É \"x\"").Picks;
                var a = File.ReadAllText(path);
                RouletteStats.Feedback(false);
                return new Obj { ["picks"] = s.Picks, ["good"] = s.Good, ["bad"] = s.Bad, ["last"] = s.Last, ["name"] = s.LastName, ["asked"] = s.Asked, ["then"] = picked, ["picked"] = a, ["rated"] = File.ReadAllText(path) };
            });
            foreach (var s in new[] { "", "x", "null", "[]", "5", "{}", "{\"Picks\":3,\"Good\":1,\"Bad\":1,\"Last\":\"tt7\",\"LastName\":\"X\",\"Asked\":true}", "{\"Picks\":3,\"Last\":\"tt8\",\"LastName\":null,\"Asked\":false,\"Other\":[1]}", "{\"picks\":3}", "{\"Picks\":\"3\"}", "{\"Picks\":3.0}", "{\"Picks\":3e0}",
                "{\"Picks\":null}", "{\"Picks\":2147483648}", "{\"Picks\":-2}", "{\"Last\":5}", "{\"Asked\":1}", "{\"Asked\":null}", "{\"Picks\":1,\"Picks\":2}", "{\"Picks\":3,}", "{\"Picks\":3} x", "﻿{\"Picks\":3}", "{\"Good\":2147483647,\"Picks\":2147483647}" }) Stats(s);

            var listPath = Path.Combine(Program.DataDir, "roulette-list.json");
            const string film = "{\"Id\":\"tt0000001\",\"Name\":\"É\",\"Year\":\"1999\",\"Poster\":\"https://x.test/a.jpg\",\"Genres\":[\"Drama\",\"War\",\"Crime\",\"Sport\"],\"Rating\":7.25,\"Minutes\":100,\"Trailer\":\"abcdefghijk\",\"By\":\"Bob\"}";
            void ListFile(string text) => Case("list", new Obj { ["file"] = text }, i =>
            {
                File.WriteAllText(listPath, (string)i["file"]);
                var l = RouletteList.Load();
                RouletteList.Change(_ => true);
                return new Obj { ["films"] = l.Select(f => f.ToPage()).ToList(), ["written"] = File.ReadAllText(listPath) };
            });
            foreach (var s in new[] { "", "x", "null", "{}", "[]", "[null]", "[" + film + "]", "[" + film + "," + film.Replace("7.25", "1") + "]", "[5]", "[{}]", "[{\"Id\":null}]", "[{\"Id\":\"tt1\"}]", "[{\"Id\":\"tt1\\n\"}]", "[{\"Id\":\"tt12345678901\"}]", "[{\"Id\":\"nm1\"}]", "[{\"id\":\"tt1\"}]",
                "[{\"Id\":\"tt1\",\"Genres\":[]}]", "[{\"Id\":\"tt1\",\"Rating\":\"7\"}]", "[{\"Id\":\"tt1\",\"Rating\":7}]", "[{\"Id\":\"tt1\",\"Rating\":7.05}]", "[{\"Id\":\"tt1\",\"Rating\":1e2}]", "[{\"Id\":\"tt1\",\"Minutes\":1.5}]", "[{\"Id\":\"tt1\",\"Rating\":null}]", "[{\"Id\":\"tt1\",\"Name\":5}]", "[{\"Id\":\"tt1\",\"Genres\":\"x\"}]", "[{\"Id\":\"tt1\",\"Genres\":[5]}]",
                "[" + string.Join(",", Enumerable.Range(1, 53).Select(n => film.Replace("tt0000001", Tt(n)))) + "]" }) ListFile(s);

            var cachePath = Path.Combine(Program.DataDir, "genres.json");
            foreach (var s in new[] { "", "x", "null", "[]", "{}", "{\"tt0000001\":[\"Drama\"],\"tt0000002\":[],\"tt0000003\":null,\"tt0000004\":\"x\",\"tt0000005\":[1,\"War\",null]}", "{\"tt1\":[\"É\"],\"tt1\":[\"a\"]}" })
                Case("genres", new Obj { ["file"] = s }, i =>
                {
                    File.WriteAllText(cachePath, (string)i["file"]);
                    typeof(Taste).GetField("cache", BindingFlags.NonPublic | BindingFlags.Static).SetValue(null, null);
                    var all = Taste.GenresFor(Enumerable.Range(1, 5).Select(n => new StremioFilm { ImdbId = Tt(n) }).Append(new StremioFilm { ImdbId = "tt0000404" })).Result;
                    return new Obj { ["known"] = all, ["written"] = File.ReadAllText(cachePath) };
                });
        }

        internal static void Run()
        {
            History(); Tastes(); Draws(); Films(); Files();
            Out.Flush();
        }
    }
}
