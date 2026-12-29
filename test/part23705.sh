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
# our panel for sound and network, with the pretend speakers; it opens at 2216,377
endbar; settings; printf 'rustybar design 1\nlabels=0\npanel=2\n' > "$CFG/design.txt"; bar
panel() { p list | grep -a RustyBar.Panel | cut -d'|' -f3; }
orders() { grep -a 'pretend sound' "$CFG/log.txt" | tail -1 | tr -d '\r' | sed 's/.*order //'; }
p click 2418 776; sleep 1; check "the panel opens on the bar's monitor" "$(panel)" 2216,377,2556,742
p drag 2408 409 2330 409; sleep .8; check "its slider changes the volume" "$(orders)" "0, value 25"
p click 2245 456; sleep .5; check "an app's icon mutes it" "$(orders)" "3, value 1"
p click 2300 601; sleep .8; check "other speakers can be chosen" "$(orders)" "4, value 0"; shot $PFX/f_panel.png
p click 1700 300; sleep .5; check "a click elsewhere closes it" "$(panel)" ""
p click 2418 776; sleep .8; p click 2418 776; sleep .5; check "and so does its button" "$(panel)" ""
p click 2470 776; sleep .8; shot $PFX/f_calendar.png; check "the clock of the other monitor opens a calendar there" "$(panel | cut -d, -f1,3)" "2256,2556"
p click 2470 776; sleep .5; check "and closes it" "$(panel)" ""
# another design from the bar's menu, which keeps what clicks do and the own parts
endbar; settings; printf 'rustybar design 1\nlabels=0\nclick=1\nown1=Mine\n' > "$CFG/design.txt"; bar
p click 1900 776 r; sleep .6; shot $PFX/f_menu.png; p click 1960 611; sleep .8; shot $PFX/f_looks.png; r=$(p list | grep -a '^#32768' | cut -d'|' -f3 | sort -t, -n | tail -1); IFS=, read _ top _ bottom <<< "$r"
p click 2225 $((bottom - 3 - (bottom - top - 6) * 9 / 76)); sleep 1.5; shot $PFX/f_look.png   # Neon, the fifth from the end of 38
check "the bar's menu changes the design" "$(tr -d '\r' < "$CFG/design.txt" | grep -c '^click=1$\|^own1=Mine$\|^back=#FF0B1026$')" 3
endbar
# icons people chose; the middle of the first pin is at 74 and 1354
colour() { convert "$1" -crop 1x1+$2+$3 -format '%[hex:u]' info: | cut -c1-6; }
settings; rm -f "$CFG/design.txt"; convert -size 64x64 xc:'#FF3366' $PFX/drive_c/t/pic.png
bar; p click 74 776 r; sleep .6; shot $PFX/f_icon0.png; p click 120 741; sleep 3; key mousemove 200 723 click 1; env DISPLAY=$DISPLAY xdotool type 'C:\t\pic.png'; key key Return; sleep 1; app 'C:\t\left.exe' One 100 100; shot $PFX/f_icon.png
check "an app gets the chosen icon on both bars" "$(colour $PFX/f_icon.png 74 776) $(colour $PFX/f_icon.png 1354 776)" "FF3366 FF3366"
endbar; bar; sleep .5; shot $PFX/f_icon.png; check "and keeps it" "$(colour $PFX/f_icon.png 1354 776)" FF3366
check "in our own format" "$(ls "$CFG/icons" | grep -c 'mbpic$') $(tr -d '\r' < "$CFG/icons.txt" | grep -c 'mbpic$')" "1 1"
endbar; cp $PFX/drive_c/t/pic.png "$CFG/icons/7.png"; sed -i 's/[^\\]*mbpic/7.png/' "$CFG/icons.txt"; bar; sleep 1; shot $PFX/f_icon.png # as it was kept up to 0.15
check "an older one is taken over" "$(colour $PFX/f_icon.png 1354 776) $(ls "$CFG/icons" | grep -c 'mbpic$') $(ls "$CFG/icons" | grep -c png)" "FF3366 1 0"
closeall; endbar; rm -rf "$CFG/icons.txt" "$CFG/icons"
# a web app of a browser: its window comes with the icon of the browser. The test build gives webapp.exe an ID like Chrome's, whose picture is plain red.
cp test/testapp.exe $PFX/drive_c/t/webapp.exe; settings; printf 'pin=Music\t%swebapp.exe\t\tChrome._crx_test\tC:\\t\n' "$B" >> "$CFG/settings.txt"; bar; shot $PFX/f_web0.png
app 'C:\t\webapp.exe' Music 1500 200; p move 1546 776; sleep 1.2; shot $PFX/f_web.png; IFS=, read l t r b < <(pv)
check "a web app keeps its icon while it is open" "$(colour $PFX/f_web0.png 1546 776) $(colour $PFX/f_web.png 1546 776)" "FF0033 FF0033"
check "also in the preview" "$(convert $PFX/f_web.png -crop 60x40+$l+$t +repage txt: | grep -c '#FF0033')" 256
p move 900 300; for i in 1 2 3; do w taskkill /f /im webapp.exe >/dev/null; done; endbar
# apps with a monitor of their own
settings; rm -f "$CFG/design.txt" "$CFG/monitors.txt"; bar
app 'C:\t\left.exe' Old 100 400; p click 1354 776 r; sleep .8; p click 1440 693; sleep .5
app 'C:\t\left.exe' Home 100 100; check "an app always opens on its monitor" "$(on Home) $(on Old)" "1280 0"
sleep 2; key search --name '^Home$' windowmove 100 100; sleep 1; check "but may be moved" "$(on Home)" 0; closeall
p click 74 776; sleep 2; check "a click on a bar still counts" "$(on Left)" 0; closeall; sleep 6
p click 1354 776 r; sleep .8; shot $PFX/f_home.png; p click 1440 693; sleep .5
app 'C:\t\left.exe' Free 100 100; check "and it can be switched off" "$(on Free)" 0
closeall; endbar; rm -f "$CFG/monitors.txt"
# windows return with their monitor; with RUSTYBAR_HOME a file off.txt pretends that the last one is off
settings; rm -f "$CFG/design.txt"; MBHOME='C:\users\root\AppData\Roaming\RustyBar'; bar; MBHOME=; where() { p list | grep -a "TestApp|$1|" | cut -d'|' -f3; }
app 'C:\t\left.exe' Back 1500 200; app 'C:\t\jumpy.exe' Stay 100 300; a=$(where Back); sleep 3; echo x > "$CFG/off.txt"; sleep 1
p put Back 200 150 1; sleep 1; rm "$CFG/off.txt"; sleep 2; check "nothing moves at once" "$(on Back)" 0
sleep 4; check "windows return with their monitor" "$(where Back) $(on Stay)" "$a 0"
closeall; endbar
# what the mouse does can be changed in the design; pins end at 196, then windows, 44 wide every 48
closeall; settings; printf 'rustybar design 1\nlabels=0\npreview=0\nclick=1\nmiddle=1\nwheel=2\ntwice=3\n' > "$CFG/design.txt"; bar
app 'C:\t\left.exe' One 100 100; app 'C:\t\solo.exe' Two 300 150
p click 74 776; sleep .5; check "a click shows a window" "$(fg)" One
p click 74 776; sleep .5; check "a second click may leave it as it is" "$(fg)" One
sleep .8; check "previews can be off" "$(pv | wc -l)" 0
key mousemove 700 776 click 5; check "the wheel goes to the next window" "$(fg)" Two
key mousemove 170 776 click 2; check "a middle click closes a window" "$(on Two)" ""
key mousemove 700 776 click --repeat 2 --delay 80 1; sleep 2; check "a double click opens the designer" "$(p list | grep -ac RustyBar.Designer)" 1
closeall; endbar
finish
