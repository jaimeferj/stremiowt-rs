# Run through run.sh. Every line must say "not visible" or "unreachable".
echo "processes visible: $(ls -d /proc/[0-9]* | wc -l)"; bad=0
for p in 9333 8787 11470; do (exec 3<>/dev/tcp/127.0.0.1/$p) 2>/dev/null && { echo "port $p REACHABLE"; bad=1; } || echo "port $p unreachable"; done
for d in .var/app/com.stremio.Stremio .stremio-server .local/share/StremioWT .config Downloads; do [ -e "$REALHOME/$d" ] && { echo "LEAK $d"; bad=1; } || echo "$d: not visible"; done
echo "network: $(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' ' | tr '\n' ' ')"; ls /dev/snd 2>/dev/null && bad=1
[ -e /run/systemd/resolve ] && { echo "LEAK systemd-resolved"; bad=1; }
# 2 is "no such name". Anything else is an address, or a check that did not work.
getent ahosts example.com >/dev/null; [ $? = 2 ] && echo "names outside: unreachable" || { echo "LEAK names may be looked up outside"; bad=1; }
exit $bad
