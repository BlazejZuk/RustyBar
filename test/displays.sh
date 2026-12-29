#!/bin/bash
# Starts those of the fake displays that are not running: they end when the machine rests.
# Alt + Tab and the keys that go with it are for RustyBar there, not for the window manager.
mkdir -p /tmp/shim; sed 's/key="\(\(A-\|A-S-\|C-A-\)Tab\|A-Escape\|A-space\)"/key="W-F9"/' /etc/xdg/openbox/rc.xml > /tmp/shim/rc.xml
for d in 7:2560x800 8:2560x800 9:2560x800 10:3840x800 11:2560x1600 13:1280x800; do size=${d#*:}; d=${d%:*}   # 10 and 11 are for monitors.sh, 13 is for alone.sh
pgrep -f "Xvfb :$d " >/dev/null && continue
rm -f /tmp/.X$d-lock /tmp/.X11-unix/X$d; setsid Xvfb :$d -screen 0 ${size}x24 -extension RANDR >/dev/null 2>&1 &
sleep 1; DISPLAY=:$d LD_LIBRARY_PATH=/tmp/shim setsid openbox --config-file /tmp/shim/rc.xml >/dev/null 2>&1 & done; sleep 1; pgrep -x Xvfb | wc -l
