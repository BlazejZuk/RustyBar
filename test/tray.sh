#!/bin/bash
# Tray icons and the windows that are only there until something else is used: Windows' own panels and menus of programs. Same setup as run.sh;
# test/windows/trays.ps1 tries it with the real ones.
cd "$(dirname "$0")/.."; . test/env.sh; . test/helpers.sh
app() { (w "$@" >/dev/null &); sleep 1.7; }
front() { p list | tr -d '\r' | grep -a ' fg' | cut -d'|' -f2; }
ours() { p list | grep -ac "RustyBar.$1"; }
there() { p list | grep -ac '|Panel|'; }
panel() { app 'C:\t\jumpy.exe' Panel 700 100 w=300 h=300 cls=Windows.UI.Core.CoreWindow passes; }   # stands in for Windows' notifications
nth() { [ $1 = Bar ] && p access RustyBar.Bar 0 | grep -aq right && echo $((1-$2)) || echo $2; }   # of the left bar (0) or the right one (1): their order changes when one comes to the front
place() { p access RustyBar.$1 $(nth $1 $2) | tr -d '\r' | grep -a "|$3|" | head -1 | sed 's/.*|//' | awk -F, '{print $1","$2","$1+$3","$2+$4}'; }   # of a button, as left,top,right,bottom
middle() { echo "$1" | awk -F, '{print int(($1+$3)/2), int(($2+$4)/2)}'; }
quit; rm -f "$CFG"/{design,log}.txt; { echo labels=0; echo seen=1; for n in 0 1; do monitor $n; done; } > "$CFG/settings.txt"
closeall; (w RustyBar.exe --quiet >/dev/null &); sleep 3
l=0; r=1; arrowL=$(place Bar $l 'Show hidden tray icons'); arrowR=$(place Bar $r 'Show hidden tray icons')
app 'C:\t\left.exe' Trayed 100 100 tray; app 'C:\t\solo.exe' One 200 200
# where a program hears that its icon is
check "an icon that nobody has seen yet is at the arrow of the main bar" "$(p where Trayed | tr -d '\r')" "$arrowL"
for b in R L; do a=arrow$b; p click $(middle ${!a}); sleep .7; check "with the others open it is where it is drawn ($b)" "$(p where Trayed | tr -d '\r')" "$(place Tray 0 'Tray tip')"; p click $(middle ${!a}); sleep .7; done
# what is only there until something else is used
check "a window with a button keeps the front when the tray is used" "$(front)" One
for b in L R; do a=arrow$b; panel; was=$(front); p click $(middle ${!a}); sleep .9; check "a panel of Windows goes when the tray opens ($b)" "$was $(there) $(ours Tray) $(front)" "Panel 0 1 One"; p click $(middle ${!a}); sleep .5; done
panel; p click 1900 776; sleep .7; check "also with a click on an empty bar" "$(there) $(front)" "0 One"
panel; p click 1900 776 r; sleep .7; p keys 27; check "and with a menu, which gives the front back to the window from before" "$(there) $(front)" "0 One"
clock=$(p access RustyBar.Bar $(nth Bar $r) | tr -d '\r' | grep -aE '\|[0-9]+:[0-9]+ [^|]*\|' | head -1 | sed 's/.*|//' | awk -F, '{print int($1+$3/2), int($2+$4/2)}')
panel; p click $clock; sleep .9; check "our calendar sends it away" "$(there) $(ours Panel) $(front)" "0 1 One"; p click $clock; sleep .5
closeall
# an icon that stays on the bars is on both
w reg add 'HKCU\Control Panel\NotifyIconSettings\1' /v ExecutablePath /d 'C:\t\left.exe' /f >/dev/null; w reg add 'HKCU\Control Panel\NotifyIconSettings\1' /v IsPromoted /t REG_DWORD /d 1 /f >/dev/null
sleep 3; w taskkill /f /im left.exe >/dev/null; app 'C:\t\left.exe' Trayed 100 100 tray; sleep 1
L=$(place Bar $l 'Tray tip'); R=$(place Bar $r 'Tray tip'); check "an icon on the bars is on the main one at first" "$(p where Trayed | tr -d '\r')" "$L"
p click $(middle $R); sleep .7; app 'C:\t\solo.exe' One 200 200; check "after a click on the other bar it is there" "$(p where Heard\ L\ S | tr -d '\r')" "$R"
p click $(middle $L); sleep .7; check "and back" "$(p where Heard\ L\ S\ L\ S | tr -d '\r')" "$L"
w reg delete 'HKCU\Control Panel\NotifyIconSettings\1' /f >/dev/null; closeall; finish
