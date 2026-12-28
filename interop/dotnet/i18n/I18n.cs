global using System; global using System.Collections.Generic; global using System.Linq;
using System.Globalization; using System.IO; using System.Reflection; using System.Text;

namespace StremioWT
{
    // What L.cs needs from the rest of the original.
    static class Program
    {
        internal static readonly Dictionary<string, object> Config = new Dictionary<string, object>();
        internal static void SaveConfig(Dictionary<string, object> config) { }
    }

    static class I18n
    {
        static readonly StreamWriter Out = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { NewLine = "\n" };

        static void Main(string[] args)
        {
            switch (args[0])
            {
                case "table": Table(); break;
                case "format": Format(); break;
                // The caller sets the environment.
                case "system": L.Init(); Out.WriteLine("system\t" + args[1] + "\t" + L.Lang); break;
            }
            Out.Flush();
        }

        static string Rust(string s)
        {
            var sb = new StringBuilder("\"");
            foreach (var c in s)
                // Characters nobody sees are written out, except the two joiners Hindi and Bengali are spelled with.
                sb.Append(c == '\n' ? "\\n" : c == '"' ? "\\\"" : c == '\\' ? "\\\\"
                    : char.IsControl(c) || (char.GetUnicodeCategory(c) == UnicodeCategory.Format && c != '‌' && c != '‍') ? "\\u{" + ((int)c).ToString("x") + "}"
                    : c.ToString());
            return sb.Append('"').ToString();
        }

        static void Table()
        {
            var table = (string[][])typeof(L).GetField("Table", BindingFlags.NonPublic | BindingFlags.Static).GetValue(null);
            int n = L.Languages.Length;
            Out.WriteLine("//! The texts of the original, from `src/Localization/L.cs`. Made by `interop/i18n.sh`: do not edit, see `extra.rs`.");
            Out.WriteLine();
            Out.WriteLine("/// Code and own name. A row of a table has its texts in this order; the first is the key.");
            Out.WriteLine($"pub const LANGUAGES: [(&str, &str); {n}] = [");
            foreach (var (code, name) in L.Languages) Out.WriteLine($"    ({Rust(code)}, {Rust(name)}),");
            Out.WriteLine("];");
            Out.WriteLine();
            Out.WriteLine("/// An empty text is one the original does not have.");
            Out.WriteLine($"pub(crate) static TABLE: [[&str; {n}]; {table.Length}] = [");
            foreach (var row in table)
            {
                if (row.Length > n) throw new Exception("more texts than languages: " + row[0]);
                Out.WriteLine("    [");
                for (int i = 0; i < n; i++) Out.WriteLine($"        {Rust(i < row.Length ? row[i] ?? "" : "")},");
                Out.WriteLine("    ],");
            }
            Out.WriteLine("];");
        }

        static void Format()
        {
            var args = new object[] { "a", "{1}", "c" };
            foreach (var s in new[] { "", "x", "{0}", "{0}{1}{2}", "{2} {0} {0}", "{{", "}}", "{{0}}", "{{{0}}}", "{{{{0}}}}", "{0}}}", "{{{0}", "a {{b}} {0}", "{00}", "{0 }",
                "{3}", "{", "}", "{0", "0}", "{}", "{x}", "{-1}", "{ 0}", "{0}}", "{{0}", "é{0}🔥{1}" })
            {
                string r;
                try { r = "=" + string.Format(s, args); } catch (FormatException) { r = "THROW"; }
                Out.WriteLine("format\t" + s + "\t" + r);
            }
        }
    }
}
