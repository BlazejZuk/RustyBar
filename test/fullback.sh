#!/bin/bash
# How long a bar stays behind after a full screen closes while nobody touches the PC, in milliseconds
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh; quit
{ echo labels=0; echo seen=1; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; rm -f "$CFG/log.txt" "$CFG/design.txt"
(w RustyBar.exe --quiet >/dev/null &); sleep 9
for i in 1 2 3 4 5 6; do
  (w 'C:\t\left.exe' Full 1280 0 w=1280 h=800 &) >/dev/null 2>&1; sleep 4.$((i*2-1))
  closeall; s=$(date +%s%N)
  while [ "$(p list | grep -a RustyBar.Bar | grep -ac ' top')" != 2 ]; do [ $(( ($(date +%s%N)-s)/1000000 )) -gt 6000 ] && break; done
  echo -n "$(( ($(date +%s%N)-s)/1000000 )) "; sleep 0.5
done; echo "ms"; grep -a "full screen\|back in front" "$CFG/log.txt"; quit
