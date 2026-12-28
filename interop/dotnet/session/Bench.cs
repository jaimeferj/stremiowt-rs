using System.Net.Http;

namespace StremioWT
{
    // Stands in for the original's window: takes orders on stdin and tells what a user would see on stdout, one JSON
    // object per line each way. Everything between is the original's.
    //
    //   session host|guest --name N --room R --page PORT --mocks PORT --data DIR
    //
    // --page   where this person's fake page is; whatever the original asks of 127.0.0.1:9333 goes there
    // --mocks  the film catalogue, GIFs, short codes and Stremio's streaming server
    //
    // A host starts its relay at once and says on which port. Nobody enters the room before {"do":"join","server":URL}, so
    // that something can listen in between.
    static class Entry
    {
        // Apart from Program, so that not a line of the original has run when it refuses.
        static async Task<int> Main(string[] args)
        {
            var outside = NetworkInterface.GetAllNetworkInterfaces().Select(i => i.Name).Where(n => n != "lo").ToArray();
            if (outside.Length == 0) return await Program.Bench(args);
            Console.Error.WriteLine("refused: this machine's network is in reach (" + string.Join(", ", outside) + "); run it through interop/rooms.sh");
            return 2;
        }
    }

    static partial class Program
    {
        static TextWriter report;
        static Session session;
        static string me;

        internal static async Task<int> Bench(string[] args)
        {
            Config["telemetry"] = false;
            report = TextWriter.Synchronized(new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true });

            string Arg(string key) { var i = Array.IndexOf(args, "--" + key); return i > 0 && i + 1 < args.Length ? args[i + 1] : null; }
            var data = Arg("data");
            if (data == null || Path.GetFullPath(data) != Environment.GetEnvironmentVariable("XDG_DATA_HOME") || DataDir != Path.Combine(Path.GetFullPath(data), "StremioWT"))
                return Refuse("XDG_DATA_HOME must be the directory given with --data, and exist");

            var handler = new OnlyHere(int.Parse(Arg("page")), int.Parse(Arg("mocks")));
            typeof(HttpMessageInvoker).GetField("_handler", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(Http, handler);

            Config["lang"] = "fr"; // its texts are the keys of every other language
            L.Init();
            OpenLog();
            Output += line => { Say("line", ("text", line)); Rating(line); };

            // Without a page, the original would look for a Stremio to stop and start.
            if (await StremioApp.FindPageWsUrl() == null) return Refuse("no fake page on port " + Arg("page"));

            bool host = args[0] == "host";
            string name = me = Arg("name"), room = Arg("room");
            Relay relay = null;
            if (host)
            {
                relay = new Relay();
                int port = relay.Start(0, lan: false);
                if (!await Relay.Answers(port)) return Refuse("the relay does not answer");
                Say("relay", ("port", port));
            }
            for (string text; (text = await Task.Run(Console.In.ReadLine)) != null;)
            {
                var order = Json.Deserialize<Dictionary<string, object>>(text);
                string Text(string key) => order.TryGetValue(key, out var v) ? v as string : null;
                bool On(string key) => order.TryGetValue(key, out var v) && v is bool b && b;
                switch (Text("do"))
                {
                    case "join": Join(Text("server"), room, name, host, relay); break;
                    case "chat": Say("sent", ("ok", session.SendChat(Text("text"), Text("gif")))); break;
                    case "admin": session.SetAdmin(On("on")); break;
                    case "dont-wait": session.ToggleDontWait(Text("who")); break;
                    case "rate":
                        session.ShareRating(new JournalEntry { ImdbId = Text("imdb"), Title = Text("title"), Rating = Convert.ToDouble(order["rating"]) });
                        break;
                    case "short-make": Say("short", ("code", await Invite.RegisterShort(Text("server"), Text("room")))); break;
                    case "short-read":
                        try { var (s, r) = await Invite.ResolveShort(Text("code")); Say("invite", ("server", s), ("room", r)); }
                        catch (Exception e) { Say("invite", ("error", e.Message)); }
                        break;
                    case "leave": Environment.Exit(0); break;
                    default: return Refuse("unknown order: " + text);
                }
            }
            return 0;
        }

        static void Join(string server, string room, string name, bool host, Relay relay)
        {
            // Not a browser's name, or the original would say so in the chat.
            session = new Session(server, room, name, host, "/nonexistent/stremio", relay);
            session.ChatReceived += m => Say("chat", ("from", m.From), ("text", m.Text), ("gif", m.Gif), ("mine", m.Mine), ("system", m.System));
            session.FilmFinished += e => Say("film", ("imdb", e.ImdbId));
            session.StateChanged += State;
            Say("joining");
            _ = Task.Run(async () => { try { await session.Run(); } catch (Exception e) { Say("crash", ("text", e.ToString())); } });
        }

        static void State()
        {
            var members = session.Members.ToList();
            Say("state", ("connected", session.Connected), ("admin", session.AdminOn), ("down", session.StremioDown), ("members", members),
                ("loading", members.Where(session.IsLoading).ToList()), ("notWaited", members.Where(session.IsNotWaited).ToList()),
                ("shells", members.Where(m => session.ShellOf(m) != null).Distinct().ToDictionary(m => m, m => (object)session.ShellOf(m))));
        }

        // The original only shows a rating as a line of text.
        static void Rating(string line)
        {
            var m = Regex.Match(line, @"^(?:Ta note|(?<who>.+) a noté) (?<title>.+) : (?<stars>★*½?)(?: · moyenne du salon (?<avg>★*½?) .*)?$");
            if (!m.Success) return;
            double Stars(string s) => s.Count(c => c == '★') + (s.EndsWith("½") ? 0.5 : 0);
            Say("rating", ("who", m.Groups["who"].Success ? m.Groups["who"].Value : me), ("title", m.Groups["title"].Value),
                ("rating", Stars(m.Groups["stars"].Value)), ("average", m.Groups["avg"].Success ? Stars(m.Groups["avg"].Value) : null));
        }

        internal static void Say(string ev, params (string key, object value)[] fields)
        {
            var o = new Dictionary<string, object> { ["ev"] = ev };
            foreach (var (key, value) in fields) o[key] = value;
            report.WriteLine(Json.Serialize(o));
        }

        static int Refuse(string why)
        {
            Say("refused", ("why", why));
            return 2;
        }

        // What the original's Program.<platform>.cs provides.
        internal static void Fail(string msg)
        {
            var version = Regex.Match(msg, @"^L'hôte utilise StremioWT (\S*), toi");
            Say("fatal", ("kind", version.Success ? "version" : msg.StartsWith("Ce salon est plein") ? "full" : "other"), ("host", version.Success ? version.Groups[1].Value : null), ("text", msg));
        }
        internal static void Restart() { }
        static string clipboard = "";
        internal static string GetClipboardText() => clipboard;
        internal static void SetClipboardText(string text) => clipboard = text;
    }

    // Every request of the original goes through Program.Http. Its page is sent to this person's own, so that several can share
    // a machine; servers it must never reach are sent to the mocks; anything else is refused and reported.
    class OnlyHere : DelegatingHandler
    {
        readonly int page, mocks;
        public OnlyHere(int page, int mocks) : base(new HttpClientHandler { UseProxy = false, AllowAutoRedirect = false }) { this.page = page; this.mocks = mocks; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token)
        {
            var asked = request.RequestUri;
            string to = asked.Authority switch
            {
                "127.0.0.1:9333" => $"http://127.0.0.1:{page}",
                "127.0.0.1:11470" => $"http://127.0.0.1:{mocks}/streaming",
                "v3-cinemeta.strem.io" => $"http://127.0.0.1:{mocks}/catalog",
                "stremiowt-stats.stremiowt.workers.dev" => $"http://127.0.0.1:{mocks}/worker",
                _ => asked.Scheme == "http" && asked.Host == "127.0.0.1" ? $"http://{asked.Authority}" : null,
            };
            if (to == null)
            {
                Program.Say("reached-out", ("url", asked.ToString()));
                throw new HttpRequestException("not allowed in a test: " + asked);
            }
            request.RequestUri = new Uri(to + asked.PathAndQuery);
            return base.SendAsync(request, token);
        }
    }
}
