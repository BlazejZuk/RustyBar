# The tests written for Wine on a real Windows with two monitors of 1280x800 (Git Bash). test/env.sh and test/helpers.sh take what is here instead of their own.
export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'; PFX=/tmp/pfx; export PATH="$PWD/test/windows/bin:$PATH" PROBE="$PWD/test/probe.exe" PRESS="$PWD/test/press.exe"
w() { case "$1" in wineboot) taskkill /f /im testapp.exe >/dev/null 2>&1; return 0;; esac
[[ "$1" != *[/\\]* && -f "$1" ]] && set -- "./$1" "${@:2}"
${MBHOME:+env RUSTYBAR_HOME=$MBHOME} "$@" 2>&1; }
