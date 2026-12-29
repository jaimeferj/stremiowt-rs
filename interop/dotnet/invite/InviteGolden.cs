global using System; global using System.Collections.Generic; global using System.Linq; global using System.Text;
global using System.Net.Http; global using System.Text.RegularExpressions; global using System.Threading; global using System.Threading.Tasks;
using System.IO;

namespace StremioWT
{
    // What Invite.cs needs from the rest of the original. Nothing here goes to the network.
    static class Program
    {
        internal static readonly Dictionary<string, object> Config = new Dictionary<string, object>();
        internal static void SaveConfig(Dictionary<string, object> config) { }
        internal static readonly JsonCodec Json = new JsonCodec();
        internal static readonly HttpClient Http = new HttpClient();
        internal static void Log(string line) { }
    }
    static class Telemetry { internal const string Url = "http://127.0.0.1:1"; }

    // One line per case: kind TAB input TAB output. Anything outside printable ASCII, and '\', is written \uXXXX.
    static class InviteGolden
    {
        static readonly StreamWriter Out = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };

        static string Esc(string s)
        {
            var sb = new StringBuilder();
            foreach (var c in s) if (c < 32 || c > 126 || c == '\\') sb.Append("\\u" + ((int)c).ToString("x4")); else sb.Append(c);
            return sb.ToString();
        }
        static void Line(string kind, string input, string output) => Out.WriteLine(kind + "\t" + Esc(input) + "\t" + Esc(output));

        static void Parse(string text, string kind = "parse")
        {
            var p = Invite.Parse(text);
            Line(kind, text, p == null ? "-" : p.Value.server + " " + p.Value.room);
        }
        static void Short(string text)
        {
            Line("typed", text, Invite.ShortIn(text, anywhere: false) ?? "-");
            Line("anywhere", text, Invite.ShortIn(text, anywhere: true) ?? "-");
        }
        static void Server(string server)
        {
            Line("make", server, Invite.Make(server, "A1B2C3"));
            Parse(Invite.Make(server, "A1B2C3"));
        }
        static string Raw(string json) => "WT-" + Convert.ToBase64String(Encoding.UTF8.GetBytes(json)).TrimEnd('=').Replace('+', '-').Replace('/', '_');

        static readonly Random Rng = new Random(36);
        static string Mutate(string s, string pool, int most)
        {
            var sb = new StringBuilder(s);
            for (int k = Rng.Next(1, most + 1); k > 0; k--)
            {
                int at = Rng.Next(sb.Length);
                var c = pool[Rng.Next(pool.Length)];
                switch (Rng.Next(3)) { case 0: sb.Remove(at, 1); break; case 1: sb[at] = c; break; default: sb.Insert(at, c); break; }
            }
            return sb.ToString();
        }

        static void Main()
        {
            const string tunnel = "https://abc-def.trycloudflare.com", lan = "http://192.168.1.10:8787";
            foreach (var s in new[] {
                tunnel, "https://a1b.trycloudflare.com", "https://" + new string('a', 80) + ".trycloudflare.com", "https://---.trycloudflare.com",
                lan, "http://10.0.0.1:1", "http://10.255.255.255:65535", "http://172.16.0.1:80", "http://172.31.255.254:8787", "http://192.168.0.0:8080",
                tunnel + "/", tunnel + "///", lan + "/",
                // Not an invite.
                "", "/", "https://", "https://evil.example.com", "https://trycloudflare.com", "https://.trycloudflare.com", "https://ab.trycloudflare.com", "https://" + new string('a', 81) + ".trycloudflare.com",
                "https://abc.trycloudflare.com.evil.com", "https://evil.com/abc.trycloudflare.com", "https://evil.com?.trycloudflare.com", "https://evil.com#.trycloudflare.com", "https://evil.com\\.trycloudflare.com",
                "https://user@abc.trycloudflare.com", "https://user:pw@abc.trycloudflare.com", "https://abc.trycloudflare.com@evil.com", "https://abc.trycloudflare.com:pw@evil.com", "http://192.168.1.10:8787@evil.com", "http://a@192.168.1.10:8787",
                "https://a.b.trycloudflare.com", "https://abc_def.trycloudflare.com", "https://abc%2e.trycloudflare.com", "https://abcétrycloudflare.com", "https://abcé.trycloudflare.com", "https://abcxtrycloudflare.com", "https://abc.trycloudflare.com.",
                "https://ABC.trycloudflare.com", "https://abc.TRYCLOUDFLARE.com", "HTTPS://abc.trycloudflare.com", "HTTP://192.168.1.10:8787", "https://\u212Abc.trycloudflare.com",
                "http://abc.trycloudflare.com", "https://abc.trycloudflare.com:443", "https://abc.trycloudflare.com:8787", "https://abc.trycloudflare.com/x", "https://abc.trycloudflare.com?x", "https://abc.trycloudflare.com#x", "https://abc.trycloudflare.com /",
                "ftp://192.168.1.10:8787", "https://192.168.1.10:8787", "file:///etc/passwd", "javascript:alert(1)", "//abc.trycloudflare.com", "abc.trycloudflare.com",
                "http://192.168.1.10", "http://192.168.1.10:", "http://192.168.1.10:123456", "http://192.168.1.10:8787x", "http://192.168.1.10:+80", "http://192.168.1.10:-80", "http://192.168.1.10: 80", "http://192.168.1.10:80:80", "http://192.168.1.10:8787/x", "http://192.168.1.10.evil.com:80",
                "http://8.8.8.8:8787", "http://127.0.0.1:8787", "http://localhost:8787", "http://0.0.0.0:8787", "http://169.254.169.254:80", "http://100.100.1.1:8787", "http://172.15.0.1:80", "http://172.32.0.1:80", "http://192.169.1.1:80", "http://192.1.1.1:80", "http://11.0.0.1:80", "http://1.10.0.1:80", "http://10.0.1:80", "http://10.1:80", "http://10.0.0.0.1:80", "http://0x0a.0.0.1:80", "http://167772161:80", "http://[::1]:8787", "http://[fd00::1]:8787", "http://[::ffff:10.0.0.1]:8787",
                "\n" + tunnel, " " + tunnel, tunnel + " ", tunnel + "\r\n", tunnel + "\n\n", tunnel + "\nevil", lan + "\r", "https://abc\n.trycloudflare.com", "https://evil.com\nhttps://abc.trycloudflare.com",
                // Read by the original, refused by us.
                tunnel + "\n", tunnel + "\n/", lan + "\n", "http://10.256.0.1:80", "http://10.0.0.999:80", "http://192.168.300.1:80", "http://172.16.0.256:80", "http://010.0.0.1:80", "http://10.0.0.01:80", "http://192.168.001.1:80",
                "http://192.168.1.10:0", "http://192.168.1.10:65536", "http://192.168.1.10:99999", "http://192.168.1.10:00080", "http://10.0.0.\u0661:80", "http://10.0.0.1:\u0668\u0660",
            }) Server(s);
            for (int i = 0; i < 500; i++) Server(Mutate(tunnel, "abc019-./:@#?%\\ \nAZ_é", 2));
            for (int i = 0; i < 500; i++) Server(Mutate("http://" + new[] { "10.20.30.40", "172.16.1.2", "192.168.1.10" }[i % 3] + ":8787", "0123456789./:@ \nx", 2));

            foreach (var r in new[] { "A1B2C3", "a1b2c3", "ff00aa", "000000", "", "A1B2C", "A1B2C3D", "G1B2C3", "A1B2C3\n", " A1B2C3", "../../x", "A1B2 3", "\u0661\u0661\u0661\u0661\u0661\u0661" }) Parse(Invite.Make(tunnel, r));

            var code = Invite.Make(tunnel, "A1B2C3");
            foreach (var t in new[] {
                "", "bonjour", "WT-", "WT-pasdubase64!!", "WT-abcdefg", "WT-abcdefgh", "WT-AAAAAAAAA", "WT-________",
                "Rejoins-nous : " + code + " (ce soir 21h)", "https://join.example/#" + code, "stremiowt://join/" + code, "x" + code, code + "\n", code + ".", code + "=", code + "==", code + "\u200b", "*" + code + "*", "«" + code + "»", "`" + code + "`",
                code + "_", code + "-", code + "A", code + code, code + " " + Invite.Make(lan, "ff00aa"), "WT-pasuncode " + code, "WT-K7MQ-2X9F " + code, "WT-short " + code, "WT-" + code, code.ToLowerInvariant(), code.ToUpperInvariant(), "wt-" + code.Substring(3), "WT " + code.Substring(3), "WT-\n" + code.Substring(3), code.Insert(20, "\n"), code.Insert(20, " "),
                "Rejoins ma soirée film sur Stremio !\n1. Télécharge l'appli : https://join.example/#" + code + "\n2. Copie ce message puis ouvre StremioWT.\n\n" + code,
            }) Parse(t);
            foreach (var j in new[] {
                "{\"r\":\"A1B2C3\",\"s\":\"" + tunnel + "\"}", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"x\":[1,{}]}", " {\"s\" : \"" + tunnel + "\" ,\n\"r\":\"A1B2C3\"} ", "{\"s\":\"https:\\/\\/abc-def.trycloudflare.com\",\"r\":\"A1B2C3\"}", "{\"s\":\"\\u0068ttps://abc-def.trycloudflare.com\",\"r\":\"A1B2C3\"}",
                "{\"s\":\"https://evil.com\",\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\"}", "{\"s\":\"" + tunnel + "\",\"s\":\"https://evil.com\",\"r\":\"A1B2C3\"}", "{\"S\":\"" + tunnel + "\",\"R\":\"A1B2C3\"}",
                "{\"s\":\"" + tunnel + "\"}", "{\"r\":\"A1B2C3\"}", "{\"s\":\"" + tunnel + "\",\"r\":123456}", "{\"s\":\"" + tunnel + "\",\"r\":null}", "{\"s\":[\"" + tunnel + "\"],\"r\":\"A1B2C3\"}", "[\"" + tunnel + "\",\"A1B2C3\"]", "null", "{}", "\"abcdefgh\"", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\"}x", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",}", "\ufeff{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\"}", "{'s':'" + tunnel + "','r':'A1B2C3'}",
            }) Parse(Raw(j));
            // Our extra field for direct connections (docs/DIRECT.md): the original has to read the invite as if it weren't there.
            const string direct = "{\"i\":\"kq3Zr0uV7xXQ2nZ4b8sYt1cJ6wLh5mPaG9eRfT_-DkE\",\"m\":\"https://relay.example.com/\",\"a\":[\"203.0.113.7:41234\",\"192.168.1.10:41234\",\"[2001:db8:85a3::8a2e:370:7334]:41234\"]}";
            foreach (var j in new[] {
                "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"d\":" + direct + "}", "{\"s\":\"" + lan + "\",\"r\":\"A1B2C3\",\"d\":" + direct + "}", "{\"d\":" + direct + ",\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\"}",
                "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"d\":\"" + new string('k', 2000) + "\"}", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"d\":{}}", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"d\":null}", "{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\",\"d\":{\"s\":\"https://evil.com\",\"r\":\"000000\"}}",
                "{\"s\":\"\",\"r\":\"A1B2C3\",\"d\":" + direct + "}", "{\"r\":\"A1B2C3\",\"d\":" + direct + "}",
            }) Parse(Raw(j), "extra");
            // Bits left over in the last character of the base64.
            foreach (var end in new[] { " ", "  " })
            {
                var spare = Raw("{\"s\":\"" + tunnel + "\",\"r\":\"A1B2C3\"}" + end);
                foreach (var last in "ABCEIQgw_") Parse(spare.Substring(0, spare.Length - 1) + last);
            }
            for (int i = 0; i < 600; i++) Parse(Mutate(i % 2 == 0 ? code : Invite.Make(lan, "ff00aa"), "ABCwxyz0189-_=+/ .", 3));

            foreach (var t in new[] {
                "", " ", "WT-K7MQ-2X9F", "wt-k7mq-2x9f", "Wt-K7mq-2X9f", "K7MQ2X9F", "k7mq2x9f", " k7mq 2x9f ", "K7MQ-2X9F", "K7MQ 2X9F", "K7MQ\t2X9F", "K7MQ\u00a02X9F", "K7MQ  2X9F", "K7MQ--2X9F", "K7MQ_2X9F", "WTK7MQ2X9F", "WTK7MQ-2X9F", "WT K7MQ2X9F", "WT--K7MQ2X9F", "WT-K7MQ 2X9F",
                "K7MO-2X9I", "K7MO2X9I", "KOIL2X9L", "K7MU2X9F", "WT-K7MU-2X9F", "OOOOIIII", "WT-OOOO-IIII", "PASSWORD", "12345678", "WT-PASSWORD", "WT-12345678", "bonjour1", "WTAB1234", "WT-AB12", "WTAB12CD34",
                "Rejoins-nous : WT-K7MQ-2X9F (21h)", "le code K7MQ2X9F", "bonjour à tous", "WT-K7MQ-2X9FA", "WT-K7MQ-2X9F-", "WT-K7MQ-2X9F_", "AWT-K7MQ-2X9F", "-WT-K7MQ-2X9F", "_WT-K7MQ-2X9F", "éWT-K7MQ-2X9F", "WT-K7MQ-2X9Fé", "#WT-K7MQ-2X9F", "WT-K7MQ-2X9F.",
                "WT-K7MQ-2X9FA WT-AAAA-1111", "WT-UUUU-1111 WT-AAAA-1111", "WT-BBBB-2222 WT-AAAA-1111", "WT-BBBB-222 WT-AAAA-1111", "WT-WT-AAAA-1111", "WT-BBBB-2222-WT-AAAA-1111 x WT-CCCC-3333", "\nK7MQ2X9F\r\n", "K7MQ2X9F\n\n", "\u2003K7MQ2X9F\u2028", "\u200bK7MQ2X9F", "\u0085K7MQ2X9F", "\u001fK7MQ2X9F",
                "K7MQ2X9\u0661", "\u212A7MQ2X9F", "WT-\u212A7MQ-2X9F", "WT-\u212A7MQ-2X9F WT-AAAA-1111", "K7MQ2\u017f9F", "WT-\u017f7MQ-2X9F WT-AAAA-1111", "\u017fWT-K7MQ-2X9F", "\u212AWT-K7MQ-2X9F", "WT-K7MQ-2X9F\u017f", "WT-K7MQ-2X9F\u212A", code,
            }) Short(t);
            for (int i = 0; i < 1500; i++) Short(Mutate(new[] { "WT-K7MQ-2X9F", " k7mq2x9f ", "a WT-K7MQ2X9F b WT-1A2B-3C4D" }[i % 3], "AOIULkz019-_ \nWTé", 3));
            Out.Flush();
        }
    }
}
