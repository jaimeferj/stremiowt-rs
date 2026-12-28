// What the original files expect around them. These types hide the real ones because they share the original's namespace.
namespace StremioWT
{
    static class Program
    {
        internal static readonly string DataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "StremioWT");
        internal static readonly JsonCodec Json = new JsonCodec();
        internal static readonly Catalog Catalog = new Catalog();
        internal static readonly HttpClient Http = new HttpClient(Catalog) { Timeout = Timeout.InfiniteTimeSpan };
        internal static Dictionary<string, object> Config = new Dictionary<string, object> { ["telemetry"] = false };
        internal static bool IsWindows => false;
        internal static bool IsMac => false;
        internal static void Log(string line) { if (Environment.GetEnvironmentVariable("WT_LOG") != null) Console.Error.WriteLine(line); }
        internal static void SaveConfig(Dictionary<string, object> c) { }

        static void Main(string[] args)
        {
            // docs/INTEROP.md: never with a network, never with someone's own files.
            if (NetworkInterface.GetAllNetworkInterfaces().Any(i => i.NetworkInterfaceType != NetworkInterfaceType.Loopback)) throw new Exception("refusing: there is a network");
            if (!Path.IsPathRooted(DataDir) || !DataDir.StartsWith(Environment.GetEnvironmentVariable("XDG_DATA_HOME") + "/")) throw new Exception("refusing: XDG_DATA_HOME is not ready");
            if (Directory.Exists(DataDir)) throw new Exception("refusing: " + DataDir + " exists");
            CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
            Directory.CreateDirectory(DataDir);
            Catalog.Read(args[1]);
            if (args[0] == "cases") Cases.Run();
            else new Session().Replay(args[2]);
        }
    }

    static class Telemetry { internal static Task Send(string kind, int people, string detail) => Task.CompletedTask; }

    // Both sides draw from the same numbers: SplitMix64, read the way crates/wt-roulette reads its generator.
    class Random : System.Random
    {
        static ulong state;
        internal static void Seed(ulong seed) => state = seed;
        public Random(int seed) { }
        static ulong Bits()
        {
            ulong z = state += 0x9E3779B97F4A7C15;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
            return z ^ (z >> 31);
        }
        public override double NextDouble() => (Bits() >> 11) * (1.0 / (1UL << 53));
        public override int Next() => (int)(Bits() >> 33);
        public override int Next(int min, int max) => min + (int)(Bits() % (ulong)(max - min));
    }

    // Trailers: said, not opened.
    static class Process { internal static void Start(ProcessStartInfo p) => Session.Say("url", p.ArgumentList.Count == 0 ? p.Arguments : string.Join(" ", p.ArgumentList)); }

    // The film catalogue, from a file: pattern TAB delay in ms TAB status TAB body. The first pattern that matches answers.
    class Catalog : HttpMessageHandler
    {
        readonly List<(Regex path, int delay, int status, string body)> answers = new List<(Regex, int, int, string)>();
        internal readonly List<string> Asked = new List<string>();
        internal void Read(string file) { foreach (var l in File.ReadAllLines(file).Where(l => l != "")) answers.Add(Answer(l)); }
        internal void First(string line) { lock (Asked) answers.Insert(0, Answer(line)); }
        static (Regex, int, int, string) Answer(string line) { var p = line.Split('\t'); return (new Regex("^(?:" + p[0] + ")$"), int.Parse(p[1]), int.Parse(p[2]), p[3]); }
        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancel)
        {
            if (request.Method != HttpMethod.Get || request.RequestUri.GetLeftPart(UriPartial.Authority) != "https://v3-cinemeta.strem.io") throw new Exception("unexpected request");
            var path = request.RequestUri.PathAndQuery;
            (Regex path, int delay, int status, string body) answer;
            lock (Asked) { Asked.Add(path); answer = answers.FirstOrDefault(a => a.path.IsMatch(path)); }
            var (_, delay, status, body) = answer;
            if (delay > 0) await Task.Delay(delay, cancel);
            return new HttpResponseMessage(status == 0 ? HttpStatusCode.NotFound : (HttpStatusCode)status) { Content = new StringContent(body ?? "", Encoding.UTF8, "application/json") };
        }
    }

    partial class Session
    {
        static readonly Stopwatch clock = new Stopwatch();
        static readonly StreamWriter said = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };
        string name = "Ana";
        bool isHost;
        List<string> members = new List<string>();
        object history = new System.Collections.ArrayList();

        internal static void Say(string kind, string what) { lock (said) said.WriteLine(clock.ElapsedMilliseconds + "\t" + kind + "\t" + what); }
        Task Post(Dictionary<string, object> msg)
        {
            var text = Program.Json.Serialize(msg);
            Say("post", text);
            var m = Program.Json.Deserialize<Dictionary<string, object>>(text);
            if ((string)m["type"] == "roulette-spin") winner = (string)((Dictionary<string, object>)((System.Collections.ArrayList)m["items"])[(int)m["winner"]])["id"];
            if ((string)m["type"] == "roulette-check") some = Program.Json.Serialize(((System.Collections.ArrayList)m["ids"]).Cast<string>().Where((_, i) => i % 3 == 0).ToList());
            return Task.CompletedTask;
        }
        volatile string winner = "", some = "[]"; // what $winner and $some stand for in a script: the last film drawn, every third film of the last check
        void ToPage(Dictionary<string, object> msg) => Say("page", Program.Json.Serialize(msg));
        Task<List<StremioFilm>> ReadHistory()
        {
            Say("eval", "history");
            if (history is string s) return s == "detached" ? Task.FromResult(new List<StremioFilm>()) : Task.FromException<List<StremioFilm>>(new TimeoutException());
            return Task.FromResult(Journal.ParseHistory(history));
        }

        // A script: ms TAB what TAB argument. Lines at 0 set things up; `end` says what is left on disk and what was asked.
        internal void Replay(string script)
        {
            clock.Start();
            foreach (var step in File.ReadAllLines(script).Where(l => l != "" && l[0] != '#').Select(l => l.Split('\t', 3)))
            {
                var wait = long.Parse(step[0]) - clock.ElapsedMilliseconds;
                if (wait > 0) Thread.Sleep((int)wait);
                var arg = (step.Length > 2 ? step[2] : "").Replace("$winner", winner).Replace("$some", some);
                object Value() => Program.Json.Deserialize<object>(arg);
                switch (step[1])
                {
                    case "seed": Random.Seed(ulong.Parse(arg)); break;
                    case "lang": Program.Config["lang"] = arg; L.Init(); break;
                    case "me": name = arg; break;
                    case "host": isHost = true; break;
                    case "members": members = ((System.Collections.ArrayList)Value()).Cast<string>().ToList(); break;
                    case "history": history = Value(); break;
                    case "answer": Program.Catalog.First(arg); break;
                    case "file": var f = arg.Split('\t', 2); File.WriteAllText(Path.Combine(Program.DataDir, f[0]), f[1]); break;
                    case "watched": AskRouletteFeedback(arg); break;
                    // The original's session catches what a handler throws and drops the message.
                    case "page": var p = (Dictionary<string, object>)Value(); try { OnRoulettePage((string)p["type"], p); } catch (Exception e) { Program.Log("dropped: " + e.Message); } break;
                    case "room": var r = (Dictionary<string, object>)Value(); try { OnRouletteMessage((string)r["type"], r); } catch (Exception e) { Program.Log("dropped: " + e.Message); } break;
                    case "end":
                        foreach (var file in Directory.GetFiles(Program.DataDir).OrderBy(x => x, StringComparer.Ordinal)) Say("file", Path.GetFileName(file) + "\t" + File.ReadAllText(file));
                        lock (Program.Catalog.Asked) foreach (var path in Program.Catalog.Asked.OrderBy(x => x, StringComparer.Ordinal)) Say("get", path);
                        said.Flush();
                        return;
                    default: throw new Exception("unknown step " + step[1]);
                }
            }
        }
    }
}
