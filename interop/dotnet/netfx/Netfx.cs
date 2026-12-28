global using System; global using System.Collections.Generic; global using System.Linq;
using System.Collections; using System.Globalization; using System.IO; using System.Text;

namespace StremioWT
{
    // Takes the values in dotnet.tsv through .NET Framework's JSON code. One line per JSON text: who wrote it TAB text TAB what it says.
    // "dotnet": what .NET 9 wrote, and what .NET Framework reads in it. "netfx": what .NET Framework writes, and what it was given to write.
    // Values are listed as tokens: { } [ ], k:key, s:string, n:bits of the double, true, false, null. BAD: cannot be read.
    static class Netfx
    {
        static readonly JsonCodec J = new JsonCodec();

        static string Esc(string s)
        {
            var sb = new StringBuilder();
            foreach (var c in s) if (c < 32 || c > 126 || c == '\\') sb.Append("\\u" + ((int)c).ToString("x4")); else sb.Append(c);
            return sb.ToString();
        }
        static string Unesc(string s)
        {
            var sb = new StringBuilder();
            for (int i = 0; i < s.Length; i++)
                if (s[i] == '\\') { sb.Append((char)Convert.ToInt32(s.Substring(i + 2, 4), 16)); i += 5; } else sb.Append(s[i]);
            return sb.ToString();
        }

        static void Tokens(object v, List<string> to)
        {
            switch (v)
            {
                case null: to.Add("null"); break;
                case bool b: to.Add(b ? "true" : "false"); break;
                case string s: to.Add("s:" + Whole(s)); break;
                case IDictionary d:
                    to.Add("{");
                    foreach (DictionaryEntry e in d) { to.Add("k:" + Whole((string)e.Key)); Tokens(e.Value, to); }
                    to.Add("}"); break;
                case IEnumerable a: to.Add("["); foreach (var x in a) Tokens(x, to); to.Add("]"); break;
                case int or long or decimal or double: to.Add("n:" + BitConverter.DoubleToInt64Bits(Convert.ToDouble(v)).ToString("x16")); break;
                default: to.Add("other:" + v.GetType().Name); break;
            }
        }
        // Half of a surrogate pair cannot leave the program as UTF-8: it goes out as U+FFFD.
        static string Whole(string s) => Encoding.UTF8.GetString(Encoding.UTF8.GetBytes(s));
        static string Says(object v) { var t = new List<string>(); Tokens(v, t); return string.Join(" ", t.Select(x => Esc(x).Replace(" ", "\\u0020"))); }

        static void Main(string[] args)
        {
            CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
            var seen = new HashSet<string>();
            using var o = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };
            void Line(string who, string json, string says) { if (seen.Add(who + json)) o.WriteLine(who + "\t" + Esc(json) + "\t" + says); }
            void Writes(object v) { string s; try { s = J.Serialize(v); } catch { return; } Line("netfx", Whole(s), Says(v)); }

            foreach (var line in File.ReadLines(args[0]))
            {
                var p = line.Split('\t');
                if (p[0] != "string" && p[0] != "double" && p[0] != "roundtrip") continue;
                string input = Unesc(p[1]), wrote = Unesc(p[2]);
                if (p[0] == "string") Writes(new Dictionary<string, object> { ["k" + input] = input });
                if (p[0] == "double") Writes(new Dictionary<string, object> { ["d"] = BitConverter.Int64BitsToDouble(Convert.ToInt64(input, 16)) });
                if (wrote == "BAD" || wrote == "NULL" || wrote == "DEEP") continue;
                if (p[0] == "string") wrote = "{" + wrote + ":" + wrote + "}";
                Dictionary<string, object> read = null;
                try { read = J.Deserialize<Dictionary<string, object>>(wrote); } catch { }
                Line("dotnet", wrote, read == null ? "BAD" : Says(read));
                if (p[0] == "roundtrip" && read != null) Writes(read);
            }
        }
    }
}
