#!/usr/bin/env bash
# Rebuilds the texts of wt-i18n from the original L.cs, and what real .NET 9 answers to the cases its tests use:
#   crates/wt-i18n/src/table.rs, crates/wt-i18n/tests/golden/dotnet.tsv
set -euo pipefail
cd "$(dirname "$0")"
[ -e upstream/.git ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
"$dotnet" build dotnet/i18n -c Release --nologo -v q -o out/i18n

i18n=(bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "$dotnet" out/i18n/i18n.dll)

crate=../crates/wt-i18n
mkdir -p "$crate/tests/golden"
"${i18n[@]}" table > "$crate/src/table.rs.new"
{
  "${i18n[@]}" format
  # The language .NET picks for an environment.
  for env in "" "LANG=" "LANG=C" "LANG=C.UTF-8" "LANG=fr_FR.UTF-8" "LANG=pt_BR.UTF-8" "LANG=zh_CN.UTF-8" "LANG=ar" \
    "LANG=es.UTF-8" "LANG=es-ES" "LANG=fr_FR@euro" "LANG=FR_fr" "LANG=sv_SE.UTF-8" "LANG=fil_PH" "LANG=in_ID" "LANG=french" \
    "LANG=es_ES.UTF-8 LC_ALL=de_DE.UTF-8" "LANG=es_ES.UTF-8 LC_MESSAGES=de_DE.UTF-8" "LANG=es_ES.UTF-8 LC_CTYPE=de_DE.UTF-8" \
    "LC_MESSAGES=it_IT.UTF-8 LC_ALL=de_DE.UTF-8" "LANG=es_ES.UTF-8 LANGUAGE=de:fr" "LANG=es_ES.UTF-8 LC_ALL=" \
    "LANG=es_ES.UTF-8 LC_MESSAGES=" "LANG=es_ES.UTF-8 LC_ALL=C" "LANG=es_ES.UTF-8 LC_ALL=C.UTF-8"; do
    # shellcheck disable=SC2086
    env -u LANG -u LANGUAGE -u LC_ALL -u LC_MESSAGES -u LC_CTYPE $env "${i18n[@]}" system "$env"
  done
} > "$crate/tests/golden/dotnet.tsv.new"
mv "$crate/src/table.rs"{.new,}
mv "$crate/tests/golden/dotnet.tsv"{.new,}
