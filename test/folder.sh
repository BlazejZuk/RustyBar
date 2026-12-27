#!/bin/bash
# What a folder window opens, such as the window for extracting a zip, belongs on the monitor of that folder. Stand-ins have the names and classes of Explorer's.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
for e in explorer rundll32; do cp test/testapp.exe $PFX/drive_c/t/$e.exe; done
settings() { rm -f "$CFG/design.txt" "$CFG/monitors.txt" "$CFG/rules.txt" "$CFG/last.txt"; { printf '%s\n' "labels=0" "seen=1"; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep ${S:-1.7}; }
at() { p list | grep -a "|$1|" | sed 's/.*mon@//' | tr -d '\r'; }
shut() { for c in Wizard CabinetWClass TestApp; do for i in 1 2 3; do p post $c 16 0 0 | grep -q '^sent' || break; sleep .2; done; done; sleep .5; }
folder() { app 'C:\t\explorer.exe' "$1" $2 100 cls=CabinetWClass; }
wizard() { app "C:\\t\\${E:-explorer}.exe" Extract ${X:-200} 200 cls=Wizard dialog "$@"; }
bar() { w taskkill /f /im RustyBar.exe >/dev/null; app RustyBar.exe --quiet; sleep 1; }
rm -f "$CFG/log.txt"; settings; bar
folder Folder 1500; check "a folder that nothing opened opens where it likes" "$(at Folder)" 1280; wizard; check "the window for extracting comes to the folder" "$(at Extract)" 1280; shut
folder Folder 1500; wizard owned; check "also when it belongs to a hidden window" "$(at Extract)" 1280; shut
folder Folder 1500; E=rundll32 wizard; check "and when a helper of Windows shows it" "$(at Extract)" 1280; shut
folder Folder 100; X=1500 wizard; check "on the main monitor as well" "$(at Extract)" 0; shut
folder Folder 1500; wizard jump=600; check "it does not jump back while it starts" "$(at Extract)" 1280
app 'C:\t\left.exe' Mine 100 100; check "a program that has nothing to do with it opens where it likes" "$(at Mine)" 0; wizard; shut
folder Folder 1500; app 'C:\t\left.exe' Mine 100 100; wizard; check "with another program in front it stays where it is" "$(at Extract)" 0; shut
folder Folder 1500; folder Other 100; check "folders that Explorer brings back stay in their places" "$(at Folder) $(at Other)" "1280 0"; shut
sleep 9; folder Folder 1500; sleep 9; folder Other 100; check "a folder that a folder opens later comes to it" "$(at Other)" 1280; shut
echo "other=3" > "$CFG/rules.txt"; bar; folder Folder 100; p list | grep -aq Folder; wizard; check "a rule of the person comes first" "$(at Extract)" 0; shut
settings; finish
