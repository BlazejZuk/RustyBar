#!/bin/bash
# Grouping, dropping, media buttons, number keys, bell, centring and hiding. Same setup as run.sh.
# SQLite for the bell comes with Windows but not with Wine: put any 64-bit sqlite3.dll at
# $PFX/drive_c/windows/system32/winsqlite3.dll, or those checks are skipped.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
settings() { rm -f "$CFG/design.txt"; { printf '%s\n' "labels=0" "seen=1" "$@"; for n in 0 1; do monitor $n
printf 'pin=Left\t%sleft.exe\tLeft 100 100\t\tC:\\t\n' "$B"; printf 'pin=Jumpy\t%sjumpy.exe\tJumpy 100 200\t\tC:\\t\n' "$B"
printf 'pin=Solo\t%ssolo.exe\tSolo 150 250\t\tC:\\t\n' "$B"; printf 'pin=Mail\t\t\tMail_abc!App\t\n'; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep 1.7; }
bar() { export RUSTYBAR_FAKE_MEDIA=left.exe; app build/RustyBar-test.exe --quiet; sleep 1.5; }
endbar() { for i in 1 2 3; do w taskkill /f /im RustyBar-test.exe >/dev/null; sleep .5; done; }   # one kill can miss a copy
fg() { p list | grep -a ' fg' | cut -d'|' -f2 | tr -d '\r'; }
pv() { p list | grep -a RustyBar.Preview | cut -d'|' -f3; }
rm -f "$CFG/log.txt" "$CFG/monitors.txt"; echo hello > $PFX/drive_c/t/note.txt; cp test/testapp.exe $PFX/drive_c/t/extra.exe
N=$PFX/drive_c/users/root/AppData/Local/Microsoft/Windows/Notifications; mkdir -p $N; python3 -I test/fakenotes.py $N/wpndatabase.db
settings group=1; bar
# several windows behind one button
app 'C:\t\left.exe' One 100 100; app 'C:\t\left.exe' Two 300 150; app 'C:\t\left.exe' Far 1500 100
p click 900 300; p move 74 776; sleep 1.2; shot $PFX/f_group.png
IFS=, read l t r b < <(pv); check "one preview holds both windows" "$((r-l > 300))" 1
p click $((l+(r-l)/4)) $((t+90)); sleep .8; check "clicking a picture switches to that window" "$(fg)" One
p click 74 776; sleep .5; check "clicking the button shows the windows at once" "$(pv | wc -l)" 1
IFS=, read l t r b < <(pv); p click $(((l+r)/2)) $((b-20)); sleep .6
check "the play button reaches the player" "$(grep -ac 'pretend player: button 0' "$CFG/log.txt")" 1
shot $PFX/f_media.png
x=$((l+(r-l)/2-19)); p move $((x-30)) $((t+18)); p click $x $((t+18)); sleep 1; check "X closes one window and the preview stays" "$(on One) $(pv | wc -l)" " 1"
p move 900 300; sleep 1; check "and it leaves with the mouse" "$(pv | wc -l)" 0
# number keys
app 'C:\t\left.exe' One 100 100; key key super+1; check "Win+1 goes to the next window of the app" "$(fg)" Two
key key super+1; check "and on to the other" "$(fg)" One
key key super+3; sleep 1.5; check "Win+3 starts the third pin" "$(on Solo)" 0
key key super+3; check "again minimizes it" "$(st Solo)" min
p click 1600 300; sleep .5; p list >/tmp/state; key key super+3; sleep 1.5; check "on the other monitor it starts there" "$(on Solo | tr ' ' '\n' | sort -n | tr '\n' ' ')" "0 1280 "
check "none of this opened Start" "$(grep -ac 'start on' "$CFG/log.txt")" 0
# with Start open, Windows refuses to change the front window, so Start has to go first
cp test/testapp.exe "$PFX/drive_c/t/SearchHost.exe"; app 'C:\t\SearchHost.exe' Start 700 300 cls=Windows.UI.Core.CoreWindow
check "the pretend Start menu is in front" "$(fg)" Start
p click 1454 776; sleep 1.2; check "a click on a button closes Start and shows the window" "$(fg) $(grep -ac 'closing start to show' "$CFG/log.txt")" "Solo 1"
w taskkill /f /im SearchHost.exe >/dev/null
# dragging a group to the other bar
p drag 74 776 1700 776; sleep 1.5; check "dragging a group moves all its windows" "$(on One) $(on Two)" "1280 1280"
closeall
# things from other programs
app test/testapp.exe Files 500 300 'file=C:\t\note.txt'; p drag 600 450 1450 776; sleep 2.5
check "a dropped file opens with that app, on that monitor" "$(on 'C:\\t\\note.txt')" 1280; closeall
w taskkill /f /im testapp.exe >/dev/null; app test/testapp.exe Files 500 300 'file=C:\t\extra.exe'; p drag 600 450 1402 776; sleep 1.5
check "a dropped app is pinned where it was dropped" "$(grep -a '^pin' "$CFG/settings.txt" | cut -c5-9 | tr '\t\n' '  ' | tr -s ' ')" "Left Jumpy Solo Mail Left extra Jumpy Solo Mail "
w taskkill /f /im testapp.exe >/dev/null; p move 900 300; sleep 1; shot $PFX/f_bell.png
[ -f $PFX/drive_c/windows/system32/winsqlite3.dll ] && check "notifications and badges are read" "$(w test/extras.exe | grep -ao 'readable 1, waiting 2, badges 2 of 3')" "readable 1, waiting 2, badges 2 of 3"
check "an icon with nothing in it counts as none" "$(w test/extras.exe | grep -ao 'empty icon.*' | tr -d '\r')" "empty icon 0, real icon 1"
check "the texts of a notification are read" "$(w test/extras.exe | grep -ac 'texts .Fish & chips l|two lines. .Fish & chips l|two lines.')" 1
p click 2532 776; sleep 1; shot $PFX/f_seen.png; [ -f $PFX/drive_c/windows/system32/winsqlite3.dll ] && check "opening the bell is remembered" "$(grep -ac '^seen=1.$' "$CFG/settings.txt")" 0
[ -f $PFX/drive_c/windows/system32/winsqlite3.dll ] && check "the second monitor's bell opens the notifications there" "$(p list | grep -a RustyBar.Panel | sed 's/.*mon@//' | tr -d '\r')" 1280
p click 2532 776; sleep .7; check "and closes them again" "$(p list | grep -ac RustyBar.Panel)" 0
# the bar's own menu goes by its monitor too; the remembered place of Task Manager is corrected
T=$PFX/drive_c/users/root/AppData/Local/Microsoft/Windows/TaskManager; mkdir -p $T
printf '{"A":{"Left":5},"FullPosition":{"Left":200,"Top":100,"Right":800,"Bottom":600},"Z":[1,2]}' > $T/settings.json
p click 1900 776 r; sleep .6; p click 1960 668; sleep 2
check "Task Manager opens on the bar's monitor" "$(p list | grep -ai 'task manager' | sed 's/.*mon@//' | tr -d '\r' | head -1)" 1280
check "and only its place in its file changed" "$(tr -d ' ' < $T/settings.json | grep -c '^{"A":{"Left":5},"FullPosition":{"Left":1[4-9][0-9][0-9],"Top":[0-9]*,"Right":[0-9]*,"Bottom":[0-9]*},"Z":\[1,2\]}$')" 1
w taskkill /f /im taskmgr.exe >/dev/null
# quick settings come to the bar that was clicked; the status icon is at 2418
closeall; p click 2418 776; app 'C:\t\left.exe' Quick 900 100 cls=ControlCenterWindow
check "quick settings open on the bar's monitor" "$(p list | grep -a ControlCenterWindow | sed 's/.*mon@//' | tr -d '\r')" 1280; shot $PFX/f_quick.png; w taskkill /f /im left.exe >/dev/null
endbar
check "live values in own texts" "$(w test/own.exe | tail -1 | tr -d '\r')" "own parts: 24 right, 0 wrong"
settings; printf 'rustybar design 1\nleft=own1 start apps\nown1=Open\nownOpen1=C:\\t\\left.exe Mine 100 100\n' > "$CFG/design.txt"; bar
p click 1300 776; sleep 2; check "an own part opens its program on its monitor" "$(on Mine)" 1280; shot $PFX/f_own.png; closeall; endbar
# icons on the desktop: what opens after a click there belongs to that monitor
settings; bar; app test/testapp.exe Desk 1500 100 cls=Progman; p click 1700 300; app 'C:\t\left.exe' Icon 100 100
check "an app from the desktop opens where the click was" "$(on Icon)" 1280
app 'C:\t\left.exe' Later 100 100; check "but only that one" "$(on Later)" 0
p click 1700 300; p click 300 250; app 'C:\t\left.exe' Other 100 100; check "and not after a click elsewhere" "$(on Other)" 0
# a file that opens in a window that is already there brings that window along
p click 1850 350; key search --name '^Later$' windowactivate --sync; sleep 1; check "an open window comes to the desktop that was used" "$(on Later) $(on Other)" "1280 0"
w taskkill /f /im testapp.exe >/dev/null
jumps() { grep -ac 'left.exe went to the right monitor, last input' "$CFG/log.txt"; }; j=$(jumps)
key search --name '^Other$' windowmove 1500 200; sleep .6; check "the log tells which app changed monitors by itself" "$(($(jumps)-j))" 1
closeall
# the desktop in front of a game that Windows cannot minimize: the bar is there again
tops() { p list | grep -a RustyBar.Bar | grep -ac ' top'; }
app 'C:\t\solo.exe' Game 0 0 w=1280 h=800; a=$(tops); app test/testapp.exe Raised 0 0 cls=Progman w=1280 h=800; sleep 1; check "a game behind the desktop does not hide the bar" "$a $(tops)" "1 2"
w taskkill /f /im testapp.exe >/dev/null; sleep 1.5; check "but in front of it" "$(tops)" 1; closeall
finish
