#!/bin/bash
# A window shows in full size while the mouse is on its picture in a preview. Same setup as run.sh, with build/RustyBar-test.exe:
# Wine has no live pictures, so the test build fills the place of the large one with orange.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
settings() { rm -f "$CFG"/{design,rules,monitors,preview,language}.txt; { printf '%s\n' "labels=0" "seen=1"; for n in 0 1; do monitor $n; printf 'pin=Left\t%sleft.exe\t\t\tC:\\t\n' "$B"; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep 1.7; }
bar() { for i in 1 2 3; do w taskkill /f /im RustyBar-test.exe >/dev/null; sleep .5; done; printf 'rustybar design 1\nlabels=0\ngroup=1\n%s\n' "$1" > "$CFG/design.txt"; app build/RustyBar-test.exe --quiet; sleep 1.5; }
fg() { p list | grep -a ' fg' | cut -d'|' -f2 | tr -d '\r'; }
of() { p list | grep -a "$1" | cut -d'|' -f3; }
pv() { of RustyBar.Preview; }; full() { of RustyBar.FullSize; }
part() { import -window root -crop $1 -depth 8 rgb:- | md5sum; }
orange() { import -window root -crop 1x1+$1+$2 -depth 8 txt:- | grep -c '#FFC800'; }
over() { p move 900 300; sleep .3; p move 74 776; sleep 1; IFS=, read l t r b < <(pv); y=$((t+90)); a=$((l+(r-l)/4)); z=$((l+(r-l)*3/4)); }   # the preview of both windows; a and z are on their pictures
rm -f "$CFG/log.txt"; quit; settings; bar; app 'C:\t\solo.exe' Other 1500 150; app 'C:\t\left.exe' One 100 100; app 'C:\t\left.exe' Two 300 150; p click 900 600; was=$(fg)
one=$(of 'TestApp|One|'); two=$(of 'TestApp|Two|'); beside=1280x740+1280+0; before=$(part $beside)
over; check "the preview alone shows nothing in full size" "$(full)" ""
p move $a $y; check "nor does the mouse on its way" "$(full)" ""
sleep .8; check "a rest on a picture shows its window at its place" "$(full) $(orange 110 300)" "$one 1"; shot $PFX/fs_one.png
check "the other monitor stays as it is" "$(part $beside)" "$before"
check "the preview stays in front of it" "$(orange $a $y)" 0
p move $z $y; sleep .4; check "the next picture follows at once" "$(full)" "$two"
p move $((z-20)) $((y+5)); sleep .8; check "it stays while the mouse moves on the picture" "$(full)" "$two"
p move 900 300; sleep .9; check "it ends when the mouse leaves" "$(full) $(pv | wc -l)" " 0"; check "no window came to the front" "$(fg)" "$was"
over; p move $a $y; sleep .9; p click $a $y; sleep .8; check "a click ends it and goes to the window" "$(full) $(fg)" " One"
over; p move $z $y; sleep .9; p click $((r-20)) $((t+18)); sleep .5; check "so does its X" "$(full) $(on Two)" " "
p move 900 300; sleep 1; app 'C:\t\left.exe' Big 300 150 max; over; p move $z $y; sleep .9
check "a maximized one fills its monitor and leaves the bar free" "$(full) $(orange 640 400) $(orange 900 790)" "0,0,1280,800 1 0"; shot $PFX/fs_max.png
p move 900 300; sleep .9; w taskkill /f /im left.exe >/dev/null; sleep .5; w taskkill /f /im left.exe >/dev/null; sleep .5; app 'C:\t\left.exe' One 100 100; app 'C:\t\left.exe' Two 300 150
for i in 0 1; do p reach RustyBar.Bar $i Start >/dev/null; sleep .4; p keys 27; done   # see keys.sh
p keys w84 38; sleep 1.2; check "the keys show it as well" "$(full)" "$one"; p keys 27; sleep .5; check "Escape ends it" "$(full)" ""; p keys 27
bar fullSize=0; over; check "switched off, the preview still comes" "$(pv | wc -l)" 1; p move $a $y; sleep 1; check "but nothing shows in full size" "$(full)" ""
w taskkill /f /im RustyBar-test.exe >/dev/null; closeall; finish
