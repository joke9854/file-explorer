#!/bin/bash
# Builds and runs the program on Linux with Wine, for quick checks by screenshot.
#   scripts/wine.sh setup            install what is needed (once per machine, about 2 minutes)
#   scripts/wine.sh build            build the Windows program
#   scripts/wine.sh start [folder]   open a window of 1000x700 on an invisible screen. With LOOK=light or
#                                    LOOK=contrast in other colours, with SIZE=1280x720 in another size, and with
#                                    WALL=<picture> as wallpaper for the frosted themes.
#                                    With SAYS=it in Italian.
#                                    With REGISTRY='Software\Test' the page Windows of the settings works below that key
#                                    With BIN='V:\' the Recycle Bin is that of this drive of Wine
#                                    With SLOW=20 everything that moves takes 20 times as long
#   scripts/wine.sh do <xdotool...>  send input, e.g. `do key Down` or `do mousemove 80 90 click 1`
#   scripts/wine.sh shot <file.png>  take a picture of the screen
#   scripts/wine.sh stop             close it
# Speed and memory measured here mean nothing: Wine draws in software.
set -euo pipefail
cd "$(dirname "$0")/.."
work=${WINE_WORK:-/tmp/file-explorer-wine}
exe=$PWD/target/x86_64-pc-windows-gnu/release/comet.exe
mkdir -p "$work/home"
# Wine crashes at start with some variables cloud containers set, so it gets a clean environment.
clean() {
    env -i HOME="$work/home" PATH=/usr/bin:/bin DISPLAY=:77 LANG=C.UTF-8 LC_ALL=C.UTF-8 \
        WINEARCH=win64 WINEPREFIX="$work/prefix" WINEDEBUG="${WINEDEBUG:--all}" \
        FILE_EXPLORER_LOOK="${LOOK:-dark}" ${WALL:+"FILE_EXPLORER_TEST_WALLPAPER=Z:$(realpath "$WALL")"} \
        ${SAYS:+"FILE_EXPLORER_TEST_LANGUAGE=$SAYS"} \
        ${REGISTRY:+"FILE_EXPLORER_TEST_REGISTRY=$REGISTRY"} \
        ${BIN:+"FILE_EXPLORER_TEST_BIN=$BIN"} \
        ${SLOW:+"FILE_EXPLORER_TEST_SLOW_MOVES=$SLOW"} "$@"
}
case ${1:-} in
setup)
    rustup target add x86_64-pc-windows-gnu
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq gcc-mingw-w64-x86-64 wine wine64 \
        xvfb xdotool imagemagick fonts-dejavu-core >"$work/apt.log" 2>&1
    # Otherwise Wine leaves the title bar, which the program draws itself, to Linux.
    clean /usr/lib/wine/wine64 reg add 'HKCU\Software\Wine\X11 Driver' /v Decorated /d N /f
    ;;
build)
    # Less optimised than the real release, which takes four times as long to build.
    CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
        CARGO_PROFILE_RELEASE_INCREMENTAL=true cargo build --release --target x86_64-pc-windows-gnu
    ;;
start)
    # After a restart of the machine a stale lock may be left without a screen.
    pgrep -f 'Xvfb :77' >/dev/null || rm -f /tmp/.X77-lock /tmp/.X11-unix/X77
    [ -e /tmp/.X77-lock ] || { setsid Xvfb :77 -screen 0 1400x900x24 >/dev/null 2>&1 & sleep 1; }
    size=${SIZE:-1000x700}
    folder=${2:+$(realpath "$2")}
    title=$(basename "${folder:-${TITLE:-Home}}")
    # With KEEP=1 it starts with the tabs of the last time.
    [ -n "${KEEP:-}" ] || rm -f "$work/settings.txt"
    clean /usr/lib/wine/wine64 "$exe" --settings "Z:$work/settings.txt" ${folder:+"Z:$folder"} >"$work/run.log" 2>&1 &
    echo $! >"$work/pid"
    for _ in $(seq 40); do
        sleep 0.25
        window=$(clean xdotool search --onlyvisible --name "^$title - Comet\$" 2>/dev/null | tail -1) || true
        [ -n "$window" ] && break
    done
    [ -n "$window" ] || { echo "no window appeared, see $work/run.log"; exit 1; }
    clean xdotool windowmove "$window" 0 0 windowsize "$window" "${size%x*}" "${size#*x}" windowfocus "$window"
    sleep 0.5
    # The program places its window itself just after it appears, which may come last.
    clean xdotool windowmove "$window" 0 0 windowsize "$window" "${size%x*}" "${size#*x}"
    sleep 0.5
    ;;
do) shift; clean xdotool "$@"; sleep ${PAUSE:-0.4} ;;
shot) clean import -window root -crop "${SIZE:-1000x700}+0+0" +repage "$(realpath -m "$2")" ;;
stop) pkill -P "$(cat "$work/pid")" 2>/dev/null || true ;;
*) sed -n '2,12p' "$0" ;;
esac
