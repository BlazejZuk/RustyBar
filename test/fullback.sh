#!/bin/bash
# How long a bar stays behind, in milliseconds, after a full screen closes that was not the window in use, while nobody touches the PC
cd "${1:-$(dirname "$0")/..}"; . test/env.sh; . test/helpers.sh; quit
{ echo labels=0; echo seen=1; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; rm -f "$CFG/log.txt" "$CFG/design.txt"
(w RustyBar.exe --quiet >/dev/null &); sleep 3
(w 'C:\t\solo.exe' Mine 100 100 &) >/dev/null 2>&1; sleep 2
for how in close close close kill kill kill; do
  (w 'C:\t\left.exe' Full 1280 0 w=1280 h=800 cls=Filler &) >/dev/null 2>&1; sleep 2; p click 300 250 >/dev/null; n=$((n+2)); sleep 5.$n
  s=$(date +%s%N); if [ $how = close ]; then p post Filler 16 0 0 >/dev/null; else w taskkill /f /im left.exe >/dev/null; fi
  while [ "$(p list | grep -a RustyBar.Bar | grep -ac ' top')" != 2 ]; do [ $(( ($(date +%s%N)-s)/1000000 )) -gt 6000 ] && break; done
  echo -n "$how $(( ($(date +%s%N)-s)/1000000 )) "; w taskkill /f /im left.exe >/dev/null
done; echo ms; quit
