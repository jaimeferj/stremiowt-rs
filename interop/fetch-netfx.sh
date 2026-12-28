#!/usr/bin/env bash
# Downloads Microsoft's published source (MIT) of the JSON code in .NET Framework 4.8, which the original's
# Windows program uses, into interop/netfx (git-ignored).
set -euo pipefail
cd "$(dirname "$0")"
commit=ec9fa9ae770d522a5b5f0607898044b7478574a3
[ ! -e netfx/done ] || exit 0
mkdir -p netfx
get() { curl -sfL "https://raw.githubusercontent.com/microsoft/referencesource/$commit/$1" | tr -d '\r' > "netfx/$(basename "$1")"; }
get LICENSE.txt
get System.Web/Util/Utf16StringValidator.cs
for f in JavaScriptConverter JavaScriptObjectDeserializer JavaScriptSerializer JavaScriptString JavaScriptTypeResolver ObjectConverter ScriptIgnoreAttribute; do
  get "System.Web.Extensions/Script/Serialization/$f.cs"
done

# Of HttpEncoder.cs only the three methods that write strings: the rest needs all of System.Web.
get System.Web/Util/HttpEncoder.cs
{
  echo 'using System; using System.Globalization; using System.Text;'
  echo 'namespace System.Web.Util { partial class HttpEncoder {'
  for start in 'private static void AppendCharAsUnicodeJavaScript(' 'private bool CharRequiresJavaScriptEncoding(' 'protected internal virtual string JavaScriptStringEncode('; do
    awk -v start="$start" 'index($0, start) { on = 1 } on { print } on && /^        }$/ { found = 1; exit } END { exit !found }' netfx/HttpEncoder.cs
  done
  echo '} }'
} > netfx/HttpEncoder.part.cs
rm netfx/HttpEncoder.cs

# .NET Framework writes and reads doubles in its own way, which .NET 9 no longer has: interop/dotnet/netfx/Framework.cs does it.
swap() { grep -qF "$2" "netfx/$1" || { echo "$1: not found: $2" >&2; exit 1; }; python3 -I - "netfx/$1" "$2" "$3" <<'PY'
import sys
path, old, new = sys.argv[1:]
text = open(path, encoding="utf-8-sig").read()
open(path, "w", encoding="utf-8").write(text.replace(old, new))
PY
}
swap JavaScriptSerializer.cs '((double)o).ToString("r", CultureInfo.InvariantCulture)' 'System.Web.Util.Doubles.Write((double)o)'
swap JavaScriptObjectDeserializer.cs 'Double.TryParse(' 'System.Web.Util.Doubles.TryParse('
touch netfx/done
