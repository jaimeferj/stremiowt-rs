global using System; global using System.Collections.Generic; global using System.Linq;
using System.Globalization; using System.IO; using System.Text;

namespace StremioWT
{
    // One line per case: kind TAB input TAB output. Anything outside printable ASCII, and '\', is written \uXXXX.
    static class Golden
    {
        static readonly JsonCodec J = new JsonCodec();
        static readonly StreamWriter Out = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };

        static string Esc(string s)
        {
            var sb = new StringBuilder();
            foreach (var c in s) if (c < 32 || c > 126 || c == '\\') sb.Append("\\u" + ((int)c).ToString("x4")); else sb.Append(c);
            return sb.ToString();
        }
        static void Line(string kind, string input, string output) => Out.WriteLine(kind + "\t" + Esc(input) + "\t" + Esc(output));

        // What the relay does with a body: parse to a dictionary, write it again.
        // BAD = cannot be read, NULL = not an object, DEEP = read but cannot be written again.
        static void RoundTrip(string json)
        {
            Dictionary<string, object> v;
            try { v = J.Deserialize<Dictionary<string, object>>(json); } catch { Line("roundtrip", json, "BAD"); return; }
            if (v == null) { Line("roundtrip", json, "NULL"); return; }
            string r;
            try { r = J.Serialize(v); } catch { r = "DEEP"; }
            Line("roundtrip", json, r);
        }

        static string Inv(double d) => d.ToString("R", CultureInfo.InvariantCulture);
        static string Try(Func<string> f) { try { return f(); } catch { return "THROW"; } }

        static void Main()
        {
            CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
            var rng = new Random(36);

            for (int i = 0; i < 0x250; i++) Line("string", ((char)i).ToString(), J.Serialize(((char)i).ToString()));
            foreach (var s in new[] { "\u2028", "\u20ac", "\ufeff", "\uffff", "\U0001F525", "\U0010FFFF", "a\ud83db", "\udd25", "\ud83d", "Émile & <b>'x'</b> + \"y\" `z` \\ /", "/Date(5)/", "\\/Date(5)\\/", "\"\\/Date(5)\\/\"", "C'est l'épisode 3 : « ça va » ? \U0001F468\u200d\U0001F469\u200d\U0001F467 \U0001F1EA\U0001F1F8", "don't; <3 & </script>\r\n\tok" }) Line("string", s, J.Serialize(s));

            var doubles = new List<double> { 0, -0.0, 1, -1, 42000, 0.1, 2.5, 1e14, 999999999999999, 1e15, 1e16, 12345678901234567, 1e17, 123456789012345678, 1e18, 1e21, 1e22, 1e-3, 1e-4, 1.5e-4, 1e-5, 1.5e-7, 1.0 / 3, 5e-324, double.MaxValue, 16.0 / 9, 9007199254740993, 1e100, 1.5e300 };
            for (int i = 0; i < 400; i++) doubles.Add((rng.NextDouble() - 0.5) * Math.Pow(10, rng.Next(-12, 24)));
            for (int i = 0; i < 200; i++) doubles.Add(Math.Round(rng.NextDouble(), rng.Next(1, 5)));
            foreach (var d in doubles) Line("double", BitConverter.DoubleToInt64Bits(d).ToString("x16"), J.Serialize(new Dictionary<string, object> { ["d"] = d }));

            var numbers = new List<string> { "1", "-0", "0", "1.0", "1.50", "-1.50", "2147483647", "2147483648", "-2147483648", "-2147483649", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809",
                "1e5", "1E5", "1e+5", "1.5e3", "1e-3", "1.0e2", "1e28", "7.9e28", "8e28", "1e29", "1e400", "-1e400", "1e-28", "1e-29", "-1e-29", "1e-400", "1e99999999999", "1e-99999999999", "0e10", "0e29", "0e400", "0e-5", "0e-50", "-0.0", "-0.00", "0.000", "1e0", "100e-2", "120e-1",
                "1.23456789012345678901234567890123", "0.12345678901234567890123456789", "12345.678901234567890123456789", "0.00000000000000000000000000005", "0.00000000000000000000000000015", "0.00000000000000000000000000025", "0.000000000000000000000000000050000000001",
                "79228162514264337593543950335", "79228162514264337593543950335.4", "79228162514264337593543950335.5", "79228162514264337593543950334.5", "79228162514264337593543950336", "7922816251426433759354395033.55", "7922816251426433759354395033.45", "7922816251426433759354395034.5",
                "01", "1.", "+1", ".5", "NaN", "-", "1e", "1e+", "--1", "0x1", "Infinity", "1_000" };
            for (int i = 0; i < 600; i++)
            {
                var n = (rng.Next(2) == 0 ? "-" : "") + rng.Next(1, 10) + new string(Enumerable.Range(0, rng.Next(0, 30)).Select(_ => (char)('0' + rng.Next(10))).ToArray());
                if (rng.Next(3) > 0) n += "." + new string(Enumerable.Range(0, rng.Next(1, 34)).Select(_ => (char)('0' + rng.Next(10))).ToArray());
                if (rng.Next(3) == 0) n += (rng.Next(2) == 0 ? "e" : "E") + (rng.Next(3) == 0 ? "+" : "") + rng.Next(-35, 30);
                numbers.Add(n.Replace("+-", "-"));
            }
            // Exact halves at the last digit a decimal can keep: .NET does not treat them all alike.
            numbers.AddRange(new[] { "5e-29", "25e-29", "15e-29", "45e-29", "0.25e-27", "0.45e-27", "2.5e-28", "4.5e-28", "20.5e-28", "0.12345678901234567890123456785", "0.12345678901234567890123456765", "1.00000000000000000000000000005", "1.00000000000000000000000000025", "1.0000000000000000000000000004500",
                "0.00000000000000000000000000450", "0.000000000000000000000000000450", "0.00012345678901234567890123445", "10.0000000000000000000000000025", "10.000000000000000000000000002500000000000", "10.000000000000000000000000002500000000001", "100000000000000000000000000002.5", "100000000000000000000000000004.50", "0.25000000000000000000000000025e1", "0.025e-26", "0.000000000000000000000000000025e1" });
            for (int i = 0; i < 300; i++)
            {
                // A random even digit then an exact half, at a random size.
                int whole = rng.Next(0, 28);
                var w = whole == 0 ? "0" : rng.Next(1, 10) + new string(Enumerable.Range(1, whole - 1).Select(_ => (char)('0' + rng.Next(10))).ToArray());
                int keep = Math.Min(28, 29 - whole);
                var f = new string(Enumerable.Range(1, keep - 1).Select(k => k < rng.Next(0, 28) ? '0' : (char)('0' + rng.Next(10))).ToArray()) + 2 * rng.Next(5) + "5" + new string('0', rng.Next(3));
                numbers.Add(w + "." + f);
                numbers.Add(w + f + "e-" + f.Length);
            }
            foreach (var n in numbers) RoundTrip("{\"n\":" + n + "}");
            // Reading a number back as a double (Convert.ToDouble on the parsed value).
            foreach (var n in numbers)
                Line("todouble", n, Try(() => BitConverter.DoubleToInt64Bits(Convert.ToDouble(J.Deserialize<Dictionary<string, object>>("{\"n\":" + n + "}")["n"])).ToString("x16")));
            foreach (var n in new[] { "1.5", "2.5", "-1.5", "-2.5", "2.4999", "0.5", "2147483647.4", "2147483647.5", "-2147483648.5", "3000000000", "1e10", "true", "false", "null", "\"5\"", "\" 5 \"", "\"-7\"", "\"5.5\"", "\"x\"", "\"\"", "[]", "{}" })
                Line("toint", n, Try(() => Convert.ToInt32(J.Deserialize<Dictionary<string, object>>("{\"n\":" + n + "}")["n"]).ToString()));
            foreach (var n in new[] { "true", "false", "null", "\"5\"", "\" 1.5 \"", "\"1e3\"", "\"-2.25\"", "\"x\"", "\"\"", "\"Infinity\"", "\"NaN\"", "[]", "{}" })
                Line("todouble", n, Try(() => BitConverter.DoubleToInt64Bits(Convert.ToDouble(J.Deserialize<Dictionary<string, object>>("{\"n\":" + n + "}")["n"])).ToString("x16")));

            foreach (var s in new[] { "", " ", "[]", "[1]", "null", "1", "\"a\"", "true", "{}", " {\"a\":1} ", "\t\r\n{ \"a\" : 1 }\n", "{\"a\":1,}", "{,}", "{\"a\"}", "{\"a\":}", "{a:1}", "{\"a\":1", "{\"a\":1}x", "{\"a\":1}{}", "[1,]", "{\"a\":[1,]}", "{\"a\":[,1]}", "{\"a\":[1 2]}",
                "{\"a\":1,\"b\":2,\"a\":3}", "{\"type\":\"chat\",\"from\":\"x\",\"text\":\"y\"}", "{\"\":1}", "{\"\\u0061\":1,\"a\":2}", "{\"a\":\"\\ud83d\"}", "{\"a\":\"\\udd25\"}", "{\"a\":\"\\udd25\\ud83d\"}", "{\"a\":\"\\ud83d\\udd25\"}", "{\"a\":\"\\uD83Dx\"}", "{\"\\ud83d\":1}", "{\"a\":\"\\u0000\"}", "{\"a\":\"\\u00e9é\"}",
                "{\"a\":\"\t\"}", "{\"a\":\"\n\"}", "{\"a\":\"\u007f\"}", "{\"a\":\"\\b\\f\\n\\r\\t\\/\\\\\\\"\"}", "{\"a\":\"\\x\"}", "{\"a\":\"\\u12\"}", "{\"a\":\"\\u12G4\"}", "{\"a\":\"\\U0041\"}", "\ufeff{\"a\":1}", "\u00a0{}", "\f{}", "\v{}", "{'a':1}", "{\"a\":1 /*c*/}", "{\"a\":1}//c", "{\"a\":True}", "{\"a\":nul}", "{\"a\":truex}",
                "{\"a\":true,\"b\":null,\"c\":[1,[2,{\"x\":\"é\"}]],\"d\":{},\"e\":[]}", "{\"a\":\"\ufffd\"}", "{\"type\":\"chat\",\"from\":\"a1b2c3d4e5f60718\",\"name\":\"Zoé d'Arc\",\"text\":\"<3 & \\u00abça\\u00bb \\ud83d\\udd25\"}", "{\"type\":\"status\",\"time\":1234.567891,\"duration\":7265.333333333333,\"paused\":false,\"rate\":1,\"buffer\":0.1,\"seq\":4294967296}", "{\"type\":\"open\",\"hash\":\"#/player/eAEBRgC5%2F%2F8/https%3A%2F%2Fv3-cinemeta.strem.io%2Fmanifest.json/series/tt0944947/tt0944947%3A1%3A2\",\"time\":null}", "{\"d\":\"\\/Date(5)\\/\"}", "{\"d\":\"/Date(5)/\"}", "{\"__type\":\"x\",\"a\":1}" }) RoundTrip(s);
            foreach (var n in Enumerable.Range(60, 7))
            {
                RoundTrip("{\"a\":" + new string('[', n) + new string(']', n) + "}");
                RoundTrip("{\"a\":" + new string('[', n) + "1" + new string(']', n) + "}");
                RoundTrip("{\"a\":" + new string('[', n) + "null" + new string(']', n) + "}");
                RoundTrip(string.Concat(Enumerable.Repeat("{\"a\":", n)) + "1" + new string('}', n));
                RoundTrip(string.Concat(Enumerable.Repeat("{\"a\":", n)) + "{}" + new string('}', n));
            }
            // Random edits of a valid message: mostly unreadable, sometimes not.
            var seed = "{\"type\":\"open\",\"private\":false,\"time\":12.50,\"hash\":\"#/player/\\u00e9\",\"n\":[1,-2.0,null,true,{\"k\":\"v\"}],\"e\":1e2}";
            for (int i = 0; i < 1500; i++)
            {
                var sb = new StringBuilder(seed);
                for (int k = rng.Next(1, 3); k > 0; k--)
                {
                    int at = rng.Next(sb.Length);
                    const string pool = "{}[]\",:\\0123456789.eE+-tfn /u\t";
                    switch (rng.Next(3)) { case 0: sb.Remove(at, 1); break; case 1: sb[at] = pool[rng.Next(pool.Length)]; break; default: sb.Insert(at, pool[rng.Next(pool.Length)]); break; }
                }
                RoundTrip(sb.ToString());
            }

            foreach (var s in new[] { "", "a%20b", "a%2", "%", "%zz", "%C3%A9", "%C3", "%C3%28", "%c3%a9", "%F0%9F%94%A5", "%F0%9F%94", "%ED%A0%80", "%00", "é", "%25", "%2541", "%2B", "%E2%82", "%E2%82%AC", "%FF%C3%A9", "%C3%A9%FF", "%C0%80", "%F4%90%80%80", "%C3é", "%E2%82%C3%A9", "%F0%9F%41", "%E2%82%41", "%C3%C3%A9", "%80", "%80%80", "%E2%28%A1", "a%", "%4", "%4g%41" })
                Line("unescape", s, Uri.UnescapeDataString(s));
            for (int i = 0; i < 400; i++)
            {
                var bytes = new[] { 0x41, 0x25, 0x7f, 0x80, 0x9f, 0xa0, 0xbf, 0xc2, 0xc3, 0xe0, 0xe2, 0xed, 0xf0, 0xf4, 0xff };
                var s = string.Concat(Enumerable.Range(0, rng.Next(1, 7)).Select(_ => rng.Next(12) == 0 ? "z" : "%" + bytes[rng.Next(bytes.Length)].ToString(rng.Next(2) == 0 ? "x2" : "X2")));
                Line("unescape", s, Uri.UnescapeDataString(s));
            }
            foreach (var s in new[] { "é a+b&c=d/?#[]@!$'()*,;:-_.~%\"<>\\^`{|}", "\U0001F525", "a\ud83db", "\n", "Jean-Luc", "" }) Line("escape", s, Uri.EscapeDataString(s));

            foreach (var s in new[] { "12", " 12 ", "+12", "-5", "- 5", "1 2", "12a", "0x5", "2147483647", "2147483648", "9999999999", "１２", "12\0", "12\0\0", "12\0 ", "1,2", "(5)", "12\t", "\v12\f", "\u00a012", "", " ", "+", "007", "12.0", "1e2" })
                Line("tryint", s, int.TryParse(s, out var q) ? q.ToString() : "0");
            for (int i = 0; i < 0x3100; i++) if (char.IsWhiteSpace((char)i)) Line("blank", ((char)i).ToString(), "");
            foreach (var d in new[] { 0.25, 0.35, 2.5, 0.05, 1.005, 7.45, 7.55, 8.25, 8.35, 6.95, 9.05, 0, 10 }.Concat(Enumerable.Range(0, 200).Select(_ => Math.Round(rng.NextDouble() * 10, 2))))
                Line("round1", BitConverter.DoubleToInt64Bits(d).ToString("x16"), BitConverter.DoubleToInt64Bits(Math.Round(d, 1)).ToString("x16"));
            foreach (var d in new[] { 0.5, 1.5, 2.5, -0.5, -1.5, 1e15 + 0.5, 3.49999 }) Line("round0", BitConverter.DoubleToInt64Bits(d).ToString("x16"), BitConverter.DoubleToInt64Bits(Math.Round(d)).ToString("x16"));

            var names = new[] { "bob", "Bob", "BOB", "alice", "Zoé", "zoe", "Zoe", "Émile", "emile", "eva", "_x", "-y", "1", "10", "2", "Ñu", "nz", "na", "a b", "ab", "a-c", "ab c", "\U0001F525", "Hôte", "hote", "Hote", "Ä", "b", " a", "A", "a", "Invité", "Invite", "invite", "Œuf", "oeuf", "ß", "ss", "Лена", "лев", "李", "王", "مريم", "é", "e\u0301", "e", "ʻx", "x'y", "xy", "x.y", "@me", "~z", "$5", "É", "o'b", "ob" };
            foreach (var culture in new[] { "", "en-US", "fr-FR" })
            {
                CultureInfo.CurrentCulture = new CultureInfo(culture);
                Line("sort:" + culture, string.Join("|", names), string.Join("|", names.OrderBy(n => n)));
            }
            var utf8 = new List<byte[]> { new byte[] { 0x61, 0xff, 0xc3, 0x28, 0xe2, 0x82, 0xf0, 0x9f, 0x94, 0xed, 0xa0, 0x80, 0x62 }, new byte[] { 0xef, 0xbb, 0xbf, 0x7b, 0x7d } };
            for (int i = 0; i < 200; i++) { var b = new byte[rng.Next(1, 9)]; for (int k = 0; k < b.Length; k++) b[k] = (byte)new[] { 0x41, 0x80, 0x9f, 0xa0, 0xbf, 0xc1, 0xc3, 0xe0, 0xe2, 0xed, 0xf0, 0xf4, 0xf5, 0xff }[rng.Next(14)]; utf8.Add(b); }
            foreach (var b in utf8) Line("utf8", Convert.ToHexString(b), Encoding.UTF8.GetString(b));
            Out.Flush();
        }
    }
}
