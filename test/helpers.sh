# source me after env.sh: settings folder, reading the state of windows, counting results
mkdir -p $PFX/drive_c/users/root/AppData/Roaming/RustyBar; CFG=$PFX/drive_c/users/root/AppData/Roaming/RustyBar; B='C:\t\'
quit() { local i; for i in 1 2 3; do w taskkill /f /im RustyBar.exe | grep -q terminated || break; done; }   # Wine ends only one at a time
for f in monitors last; do : > "$CFG/$f.txt"; done; echo other=6 > "$CFG/rules.txt"   # another test can have left some; and what a test starts by itself opens where it likes
env DISPLAY=$DISPLAY xdotool keyup Escape   # a window that closes as the key goes down can leave it down on the fake display, and it then closes every question of the next test
w wineboot -k; pass=0; fail=0; p list >/dev/null; sleep 1.5   # Wine remembers the monitors of the last display at first
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; pass=$((pass+1)); else echo "FAIL  $1: got '$2', expected '$3'"; fail=$((fail+1)); fi; }
on() { p list | grep -a "TestApp|$1|" | sed 's/.*mon@//' | tr -d '\r' | tr '\n' ' ' | sed 's/ $//'; }
st() { p list | grep -a "TestApp|$1|" | cut -d'|' -f4 | tr -d '\r'; }
nth() { [ $1 = Bar ] && p access RustyBar.Bar 0 | grep -aq right && echo $((1-$2)) || echo $2; }   # of the left bar (0) or the right one (1): their order changes when one comes to the front
place() { p access RustyBar.$1 $(nth $1 $2) | tr -d '\r' | grep -a "|$3|" | head -1 | sed 's/.*|//' | awk -F, '{print $1","$2","$1+$3","$2+$4}'; }   # of a button, as left,top,right,bottom
middle() { echo "$1" | awk -F, '{print int(($1+$3)/2), int(($2+$4)/2)}'; }
bars() { p list | grep -ac 'RustyBar.Bar'; }
# Until all are gone: with several copies running, one kill can miss some.
closeall() { for i in 1 2 3 4; do for e in left jumpy solo; do w taskkill /f /im $e.exe >/dev/null; done; sleep .5; p list | grep -aq 'TestApp|' || break; done; sleep .5; }
key() { env DISPLAY=$DISPLAY xdotool "$@"; sleep 1; }
monitor() { echo "monitor=\\\\?\\DISPLAY#Default_Monitor#000$1&0000#{E6F07B5F-EE97-4A90-B076-33F57BF4EAA7}"; }
finish() { check "no value that the program shares is used by two at once" "$(cat "$CFG/log.txt" 2>/dev/null | grep -ac 'shared data')" 0; w taskkill /f /im RustyBar.exe >/dev/null; w taskkill /f /im RustyBar-test.exe >/dev/null; w taskkill /f /im testapp.exe >/dev/null
echo "$pass passed, $fail failed"; cat "$CFG/log.txt"; }
