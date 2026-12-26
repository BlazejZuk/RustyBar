#!/bin/bash
# A window shows in full size while the mouse is on its picture in a preview. Same setup as run.sh, with build/RustyBar-test.exe:
# Wine cannot show it, so the test build writes into the log what it asks Windows for.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
settings() { rm -f "$CFG"/{design,rules,monitors,preview,language}.txt; { printf '%s\n' "labels=0" "seen=1"; for n in 0 1; do monitor $n; printf 'pin=Left\t%sleft.exe\t\t\tC:\\t\n' "$B"; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep 1.7; }
bar() { for i in 1 2 3; do w taskkill /f /im RustyBar-test.exe >/dev/null; sleep .5; done; printf 'rustybar design 1\nlabels=0\ngroup=1\n%s\n' "$1" > "$CFG/design.txt"; app build/RustyBar-test.exe --quiet; sleep 1.5; }
fg() { p list | grep -a ' fg' | cut -d'|' -f2 | tr -d '\r'; }
pv() { p list | grep -a RustyBar.Preview | cut -d'|' -f3; }
new() { tail -n +$(($(cat $PFX/fs_seen)+1)) "$CFG/log.txt" | tr -d '\r' | grep -ao 'full size: .*' | sed 's/full size: //; s/window at //' | tr '\n' ' ' | sed 's/ $//'; new_; }   # what was asked since the last time
new_() { grep -ac . "$CFG/log.txt" > $PFX/fs_seen; }
over() { p move 900 300; sleep .3; p move 74 776; sleep 1; IFS=, read l t r b < <(pv); y=$((t+90)); a=$((l+(r-l)/4)); z=$((l+(r-l)*3/4)); }   # the preview of both windows; a and z are on their pictures
rm -f "$CFG/log.txt"; quit; settings; bar; app 'C:\t\left.exe' One 100 100; app 'C:\t\left.exe' Two 300 150; p click 900 600; new_; was=$(fg)
one=$(p list | grep -a 'TestApp|One|' | cut -d'|' -f3 | cut -d, -f1,2); two=$(p list | grep -a 'TestApp|Two|' | cut -d'|' -f3 | cut -d, -f1,2)
over; check "the preview alone shows nothing in full size" "$(new)" ""
p move $a $y; sleep .25; check "nor does the mouse on its way" "$(new)" ""
sleep .8; check "a rest on a picture shows its window" "$(new)" "$one"; shot $PFX/fs_one.png
p move $z $y; sleep .4; check "the next picture follows at once" "$(new)" "$two"
p move $((z-20)) $((y+5)); sleep .8; check "moving about on it asks for nothing more" "$(new)" ""
p move 900 300; sleep .9; check "it ends when the mouse leaves" "$(new) $(pv | wc -l)" "over 0"; check "no window came to the front" "$(fg)" "$was"
over; p move $a $y; sleep .9; new_; p click $a $y; sleep .8; check "a click ends it and goes to the window" "$(new) $(fg)" "over One"
over; p move $z $y; sleep .9; new_; p click $((r-20)) $((t+18)); sleep .5; check "so does its X" "$(new | cut -d' ' -f1) $(on Two)" "over "
p move 900 300; sleep 1; app 'C:\t\left.exe' Two 300 150
for i in 0 1; do p reach RustyBar.Bar $i Start >/dev/null; sleep .4; p keys 27; done; new_   # see keys.sh
p keys w84 38; sleep 1.2; check "the keys show it as well" "$(new)" "$one"; p keys 27; sleep .5; check "Escape ends it" "$(new)" over; p keys 27
bar fullSize=0; new_; over; check "switched off, the preview still comes" "$(pv | wc -l)" 1; p move $a $y; sleep 1; check "but nothing shows in full size" "$(new)" ""
bar; over; p move $a $y; sleep .9; new_; w taskkill /f /im RustyBar-test.exe >/dev/null; sleep 1.5; check "should the bars end in the middle of it, the second copy ends it" "$(new | grep -c over)" 1
w taskkill /f /im RustyBar-test.exe >/dev/null; closeall; finish
