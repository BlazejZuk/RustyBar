#!/bin/bash
# What happens to tray icons, badges and progress on real Windows, step by step, with the log
cd "$(dirname "$0")/../.."; . test/env.sh; . test/helpers.sh; quit
{ echo labels=0; echo seen=1; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; rm -f "$CFG/log.txt" "$CFG/design.txt"
front() { p list | grep -a "Shell_TrayWnd" | head -3; }
(w 'C:\t\solo.exe' Early 100 100 tray &) ; sleep 1.5; front; (w RustyBar.exe --quiet &) ; sleep 3; echo "after 3 s"; front; grep -a "tray\|icon" "$CFG/log.txt"; sleep 4; echo "after 7 s"; front; grep -a "tray\|icon" "$CFG/log.txt"
(w 'C:\t\left.exe' Trayed 300 100 tray &); sleep 2; (w 'C:\t\right.exe' Real 500 100 realtray &); sleep 3; echo "two more"; grep -a "tray\|icon" "$CFG/log.txt"
for b in badge realbadge; do (w 'C:\t\left.exe' Badge$b 1400 100 $b &); sleep 3; shot $PFX/$b.png; p list | grep -a "Badge\|NoBand"; for x in 1340 1380 1420 1460 1480; do for y in 790 794 797; do echo -n "$x,$y $(convert $PFX/$b.png -format "%[pixel:p{$x,$y}]" info:)  "; done; done; echo; [ $b = badge ] && w taskkill /f /im left.exe >/dev/null; sleep 1; done
echo LOG; cat "$CFG/log.txt"; p list | grep -a "RustyBar\|Shell_" ; closeall; quit
