key() { xdotool "$@"; sleep 1; }
monitor() { echo "monitor=$(sed -n "$(($1+1))p" /tmp/monitors.txt)"; }
