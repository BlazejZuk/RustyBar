#!/bin/bash
# Alt + Tab with several monitors: where it opens, what it lists and what its keys do. Same setup as run.sh, with build/RustyBar-test.exe.
# The keys come from the display, because Wine lets go of Alt by itself when the display does not know that it is held. Real Windows has test/windows/tabs.ps1.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
settings() { rm -f "$CFG"/{design,monitors,preview,language}.txt; { printf '%s\n' "labels=0" "seen=1"; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep 1.4; }
bar() { for i in 1 2 3; do w taskkill /f /im RustyBar-test.exe >/dev/null; sleep .3; done; printf 'rustybar design 1\nlabels=0\n%b' "$1" > "$CFG/design.txt"; app build/RustyBar-test.exe --quiet; sleep 1.2; }
x() { env DISPLAY=$DISPLAY xdotool "$@"; }
fg() { p list | grep -a ' fg' | cut -d'|' -f2 | tr -d '\r'; }
sw() { p list | grep -a RustyBar.Switch | sed 's/.*mon@//' | tr -d '\r'; }        # the monitor on which it is
has() { p access RustyBar.Switch | tr -d '\r' | awk -F'|' 'NR==1 {n=split($0, a, " at "); on=a[n]; next} {printf "%s%s%s", (NR>2 ? " " : ""), ($1==on ? "*" : ""), $4}'; }   # what it lists, the chosen one with a star
hold() { x keydown alt; sleep .05; x key Tab; sleep .7; }; go() { x keyup alt; sleep .6; }
cell() { p access RustyBar.Switch | tr -d '\r' | awk -F'|' -v n="$1" '$4==n {split($7, a, ","); print a[1], a[2], a[3], a[4]}'; }
rm -f "$CFG/log.txt"; quit; settings; bar
app 'C:\t\left.exe' One 50 100 w=400 h=300; app 'C:\t\solo.exe' Two 600 100 w=400 h=300; app 'C:\t\left.exe' Three 1330 100 w=400 h=300; app 'C:\t\solo.exe' Four 1880 100 w=400 h=300
order() { p click 200 300; p click 750 300; p click 1480 300; p click 2030 300; sleep .3; }   # Four was used last, then Three, Two, One
order; p move 200 600; hold
check "it opens where the mouse is, and lists all windows, the one used last first" "$(sw) $(has)" "0 Four *Three Two One"; shot $PFX/tab_left.png
x key Tab; sleep .2; check "Tab goes on" "$(has)" "Four Three *Two One"
x key Tab Tab; sleep .2; check "and round" "$(has)" "*Four Three Two One"
x key shift+Tab; sleep .2; check "with Shift back" "$(has)" "Four Three Two *One"
x key Left; sleep .2; check "so do the arrow keys" "$(has)" "Four Three *Two One"
go; check "letting go of Alt goes there" "$(sw)|$(fg)" "|Two"
p move 1500 600; hold; check "on the other monitor it opens there" "$(sw) $(has)" "1280 Two *Four Three One"; shot $PFX/tab_right.png
x key Escape; sleep .4; check "Escape ends it" "$(sw)|$(fg)" "|Two"; go; check "and nothing else happens" "$(fg)" Two
x keydown alt; x key Tab; x keyup alt; sleep .5; check "a quick tap goes to the window from before" "$(sw)|$(fg)" "|Four"
x keydown alt; x key Tab; x keyup alt; sleep .5; check "and back again" "$(fg)" Two
bar 'tabOne=1\n'; order; p move 1500 600; hold; check "only the windows of that monitor" "$(sw) $(has)" "1280 Four *Three"; go; check "and to one of them" "$(fg)" Three
p move 200 600; hold; check "without the window in use it begins with the one used last there" "$(sw) $(has)" "0 *Two One"; shot $PFX/tab_one.png; go; check "and goes to that" "$(fg)" Two
w taskkill /f /im RustyBar-test.exe >/dev/null; closeall; finish
