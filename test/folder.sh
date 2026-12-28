#!/bin/bash
# PARTS: folder, anywhere or twins, all without it. What a folder window opens, or a program started from it, such as the window for extracting a zip, belongs on the monitor of that folder. Stand-ins have the names and classes of Explorer's.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
for e in explorer rundll32 cmd winword; do cp test/testapp.exe $PFX/drive_c/t/$e.exe; done
settings() { rm -f "$CFG/design.txt" "$CFG/monitors.txt" "$CFG/last.txt"; echo other=${OTHER:-6} > "$CFG/rules.txt"; { printf '%s\n' "labels=0" "seen=1"; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"; }
app() { (w "$@" >/dev/null &); sleep ${S:-1.7}; }
at() { p list | grep -a "|$1|" | sed 's/.*mon@//' | tr -d '\r'; }
shut() { for c in Wizard CabinetWClass TestApp; do for i in 1 2 3; do p post $c 16 0 0 | grep -q '^sent' || break; sleep .2; done; done; sleep .5; }
folder() { app 'C:\t\explorer.exe' "$1" $2 100 cls=CabinetWClass; }
wizard() { app "C:\\t\\${E:-explorer}.exe" Extract ${X:-200} 200 cls=Wizard dialog "$@"; }
bar() { w taskkill /f /im RustyBar.exe >/dev/null; app RustyBar.exe --quiet; sleep 1; }
rm -f "$CFG/log.txt"; settings; bar
PARTS=${PARTS:-folder anywhere twins}
if [[ $PARTS == *folder* ]]; then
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
# what is started from a folder by mouse or keyboard, whichever program shows the window
settings; bar; app 'C:\t\left.exe' Before 100 500; folder Folder 1500
p click 1700 250; app 'C:\t\left.exe' Mine 100 100; check "a program started from a folder opens on its monitor" "$(at Mine)" 1280
app 'C:\t\solo.exe' Later 100 100; check "but only that one" "$(at Later)" 0; check "and what was open stays" "$(at Before)" 0; shut
folder Folder 1500; p click 1700 250; app 'C:\t\cmd.exe' Console 100 100; app 'C:\t\left.exe' Mine 100 200; check "the window of a .bat file and what it starts" "$(at Console) $(at Mine)" "1280 1280"; shut
folder Folder 1500; p click 1700 250; S=9.5 app 'C:\t\left.exe' Mine 100 100 delay=7500; check "a program that needs long for its window" "$(at Mine)" 1280; shut
folder Folder 1500; p click 1700 250; app 'C:\t\explorer.exe' Menu 1400 420 cls=Menu w=1000 h=100; sleep 6; p click 1500 450; app 'C:\t\left.exe' Mine 100 100; check "from the menu of a folder, which was open for a while" "$(at Mine)" 1280; p post Menu 16 0 0 >/dev/null; shut
folder Folder 1500; key search --name '^Folder$' key Return; app 'C:\t\left.exe' Mine 100 100; check "with the Enter key" "$(at Mine)" 1280; shut
folder Folder 1500; app 'C:\t\solo.exe' Other 100 400; p click 1700 250; p click 300 550; app 'C:\t\left.exe' Mine 100 100; check "not after a click in another window" "$(at Mine)" 0; shut
# an app that is there already: one that stayed loaded and shows its window again, one that is open, and one that goes back late
player() { app 'C:\t\left.exe' Player 100 100 single "$@"; }
player keeps; p post TestApp 16 0 0 >/dev/null; sleep .5; folder Folder 1500; p click 1700 250; player; check "an app that stayed loaded shows its window here" "$(at Player)" 1280; w taskkill /f /im left.exe >/dev/null; shut
player; folder Folder 1500; p click 1700 250; player; check "an app that is open comes along" "$(at Player)" 1280
app 'C:\t\explorer.exe' Second 100 400 cls=CabinetWClass; p click 300 550; player; check "and to the next folder as well" "$(at Player)" 0; shut; shut
player; folder Folder 1500; p click 1700 250; p post CabinetWClass 16 0 0 >/dev/null; sleep .5; key search --name '^Player$' windowactivate --sync; check "but not when the folder was closed" "$(at Player)" 0; shut
folder Folder 1500; p click 1700 250; S=6.5 app 'C:\t\left.exe' Late 100 100 jump=4000; check "one that goes back after four seconds comes here again" "$(at Late)" 1280; shut
folder Folder 1500; p click 1700 250; S=4.5 app 'C:\t\left.exe' Moved 100 100; xdotool keydown ctrl; sleep .4; xdotool keyup ctrl; key search --name '^Moved$' windowmove 200 200; sleep 1; check "one that the person moved stays there" "$(at Moved)" 0; shut
# without a flash: moved before it is shown, and while the button that opened it is still down
folder Folder 1500; p click 1700 250; app 'C:\t\left.exe' Mine 100 100 hides=300; check "a window that is made first and shown later is never seen on the other monitor" "$(at 'Mine right')" 1280; shut
app 'C:\t\left.exe' Mine 100 100 hides=300; check "but one that nobody opened from a folder stays" "$(at 'Mine left')" 0; shut
folder Folder 1500; xdotool mousemove 1700 250 mousedown 1; app 'C:\t\left.exe' Mine 100 100; check "one that comes before the button is up" "$(at Mine)" 1280; xdotool mouseup 1; shut
player keeps; p post TestApp 16 0 0 >/dev/null; sleep .5; folder Folder 1500; xdotool mousemove 1700 250 mousedown 1; sleep .4; xdotool mousemove 1800 350; player; check "but not when something is dragged" "$(at Player)" 0; xdotool mouseup 1; w taskkill /f /im left.exe >/dev/null; shut
folder Folder 1500; p click 1700 250; app 'C:\t\left.exe' Mine 100 100 max; check "a maximized one comes here maximized" "$(p list | grep -a '|Mine|' | cut -d'|' -f4 | sed 's/ fg//' | tr -d '\r') $(at Mine)" "max 1280"; shut
fi
if [[ $PARTS == *anywhere* ]]; then
# what is opened with a click or a key in any other window, and messages
OTHER=0 settings; bar; app 'C:\t\solo.exe' Other 1500 400; p click 1700 550; app 'C:\t\left.exe' Mine 100 100; check "what is opened from any window comes to the monitor of that" "$(at Mine)" 1280
sleep 3; app 'C:\t\jumpy.exe' Own 100 400; check "but not what comes by itself later" "$(at Own)" 0; shut; shut
app 'C:\t\solo.exe' Other 1500 400; key search --name '^Other$' key ctrl+n; app 'C:\t\left.exe' Mine 100 100; check "and what is opened with a key" "$(at Mine)" 1280; shut
app 'C:\t\solo.exe' Asks 1500 100 asks; sleep 2; check "a message comes beside its window" "$(at Question)" 1280; key search --name '^Question$' key Escape; shut
app 'C:\t\solo.exe' Main 1500 100 asks=tools; sleep 2; check "a window with tools stays where its program puts it" "$(at Tools)" 0; shut
S=.8 app 'C:\t\solo.exe' Main 1500 100 asks=tools; p click 1700 350; sleep 2.2; check "but comes beside its window when a click there opened it" "$(at Tools)" 1280; shut
folder Folder 1500; xdotool mousemove 1700 250 mousedown 1; sleep .2; xdotool mousemove 1650 260; sleep .1; xdotool mousemove 300 500; sleep .2; xdotool mouseup 1; app 'C:\t\left.exe' Mine 1500 100; check "what is dragged opens where it is let go" "$(at Mine)" 0; shut
folder Folder 1500; p click 100 600; app 'C:\t\left.exe' Mine 1500 100 front; check "a window that stays in front of all others keeps its place" "$(at Mine)" 1280; shut
folder Folder 1500; p click 1700 250; app 'C:\t\left.exe' Show 0 0 grows hides=300; check "a slide show stays on the monitor that its program chose" "$(at 'Show left')" 0; shut
folder Folder 1500; p click 1700 250; S=1.1 app 'C:\t\left.exe' Mine 100 100 splash; check "the picture that a program starts with comes here too" "$(at Splash)" 1280; sleep 1.5; check "and its window" "$(at Mine)" 1280; shut
fi
if [[ $PARTS == *twins* ]]; then
# an app with a window on each monitor shows what is opened in the one that was used last. It has to be the one where it is opened, and nothing moves.
# A minimized one is tried on real Windows (test/windows/flash.ps1 -Set twins): in Wine nobody can tell on which monitor it was.
A=left; settings; bar
two() { [ -n "$QUIET" ] || p click 640 776; S=1 app "C:\\t\\$A.exe" Left 100 100 tabs; S=1 app "C:\\t\\$A.exe" Right 1500 ${1:-500} tabs new; }
hand() { app "C:\\t\\$A.exe" "$1" 0 0 tabs delay=${D:-120}; }
back() { key search --name '^Left$' windowactivate --sync; sleep .3; }
two; back; folder Folder 1500; p click 1700 250; hand File; check "what a folder opens is shown in the window on its monitor" "$(at Left) $(at File) $(at Right)" "0 1280 "; shut; shut
two; back; folder Folder 1500; key search --name '^Folder$' key Return; hand File; check "with the Enter key as well" "$(at Left) $(at File)" "0 1280"; shut; shut
two; folder Folder 100; p click 300 250; hand File; check "and on the other one" "$(at File) $(at Right)" "0 1280"; shut; shut
A=winword; two; back; folder Folder 1500; p click 1700 250; hand File; check "an app that shows each file in a window of its own has that window come along" "$(at Left) $(at File) $(at Right)" " 1280 1280"; A=left; shut; shut
p click 640 776; app 'C:\t\solo.exe' One 100 100; app 'C:\t\solo.exe' Two 1500 500; key search --name '^Two$' windowminimize; folder Folder 1500; p click 1700 250; app 'C:\t\solo.exe' Three 100 300; check "an app with a program for each window is left alone" "$(p list | grep -a '|Two|' | cut -d'|' -f4 | tr -d '\r') $(at Three)" "min 1280"; shut; shut
p click 640 776; app 'C:\t\left.exe' Left 100 100 tabs; folder Folder 1500; p click 1700 250; hand File; check "with one window it comes along" "$(at File)" 1280; shut; shut
app test/testapp.exe Desk 1500 100 cls=Progman; two 420; back; p click 1700 300; hand File; check "what the desktop opens is shown in the window on its monitor" "$(at Left) $(at File)" "0 1280"; w taskkill /f /im testapp.exe >/dev/null; shut; shut
settings; for n in 0 1; do sed -i "/000$n&/a pin=Tabs\tC:\\\\t\\\\left.exe\tFile 0 0 tabs delay=120\t\tC:\\\\t" "$CFG/settings.txt"; done; bar
two; back; xdotool mousemove 1354 776 click 2; sleep 2; check "and what a bar opens" "$(at Left) $(at File)" "0 1280"; shut; shut
OTHER=0 settings; bar; QUIET=1 two; app 'C:\t\solo.exe' Other 1500 100; back; p click 1700 300; hand File; check "and so is what is opened from any window" "$(at Left) $(at File)" "0 1280"; shut; shut
fi
settings; echo "desktop=2" > "$CFG/rules.txt"; bar; folder Folder 1500; p click 1700 250; app 'C:\t\left.exe' Mine 100 100; check "and where the app likes if that is the rule" "$(at Mine)" 0; shut
settings; finish
