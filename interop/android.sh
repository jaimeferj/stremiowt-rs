#!/usr/bin/env bash
# Checks that the original's Android app reads invites with our extra field: runs its own Room.java, as it is, on
# Android 14's real org.json and Base64 classes. Invites come from the PC list (interop/invite.sh), so both apps get the
# same ones. Rebuilds crates/wt-invite/tests/golden/android.tsv. Needs a JDK.
set -euo pipefail
cd "$(dirname "$0")"
[ -e upstream/.git ] || ./fetch-upstream.sh
version=14-robolectric-10818077
sum=6be2218c6a53fe3c57bc22ebdc723edcb7270a8a6f187545708aa5c0ed813977
android=out/android/android-all.jar
golden=../crates/wt-invite/tests/golden
mkdir -p out/android/classes
[ -s "$android" ] || curl -s --fail -o "$android" \
    "https://repo1.maven.org/maven2/org/robolectric/android-all/$version/android-all-$version.jar"
sha256sum --quiet -c <<< "$sum  $android"
javac -nowarn -encoding UTF-8 -cp "$android" -d out/android/classes \
    upstream/android/app/src/com/stremiowt/android/Room.java android/invite/com/stremiowt/android/InviteAndroid.java
# Long invites only, never a short code: those would ask the original author's server. There is no network either way.
awk -F '\t' '$1 == "extra" { print $2 }' "$golden/dotnet.tsv" > out/android/invites
bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent \
    java -cp "out/android/classes:$android" com.stremiowt.android.InviteAndroid out/android/invites > "$golden/android.tsv.new"
mv "$golden/android.tsv"{.new,}
