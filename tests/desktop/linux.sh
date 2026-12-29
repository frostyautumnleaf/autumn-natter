#!/bin/bash
# Starts a desktop without a screen and works on it: linux.sh sway|kwin|x11 TEST-PROGRAM
# Nothing of the desktop of whoever calls it is touched: it has a bus, a folder and a home of its own.
set -u
kind=$1; test=$(readlink -f "$2"); here=$(dirname "$(readlink -f "$0")")
export NATTER_DESKTOP_FILES=$here NATTER_DESKTOP_OUT=${NATTER_DESKTOP_OUT:-$PWD/desktop-out}
if [ -z "${INSIDE:-}" ]; then
  room=$(mktemp -d); chmod 700 "$room"; mkdir -p "$room/home/.config" "$NATTER_DESKTOP_OUT"
  unset DISPLAY WAYLAND_DISPLAY SWAYSOCK AT_SPI_BUS_ADDRESS NO_AT_BRIDGE
  export INSIDE=1 HOME=$room/home XDG_RUNTIME_DIR=$room XDG_CONFIG_HOME=$room/home/.config XDG_DATA_HOME=$room/home/.local/share ACCESSIBILITY_ENABLED=1 ATSPI_DBUS_IMPLEMENTATION=dbus-daemon
  # Firefox asks for the desktop's portals, which have nothing to offer here.
  mkdir -p "$room/dbus-1/services"; printf '[D-BUS Service]\nName=org.freedesktop.portal.Desktop\nExec=/bin/false\n' > "$room/dbus-1/services/org.freedesktop.portal.Desktop.service"
  dbus-run-session -- bash "$0" "$kind" "$test"; code=$?
  rm -rf "$room"; exit $code
fi
log=$NATTER_DESKTOP_OUT/$kind.log
case $kind in
  sway)
    printf 'xwayland enable\nfocus_follows_mouse no\noutput HEADLESS-1 resolution 1600x900 position 0,0\noutput HEADLESS-2 resolution 1920x1080 position 1600,-100 scale 1.5\nfocus output HEADLESS-1\n' > "$HOME/sway.conf"
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=sway
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 sway -c "$HOME/sway.conf" > "$log" 2>&1 & ;;
  kwin)
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE
    KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --output-count 2 --width 1600 --height 900 --no-lockscreen > "$log" 2>&1 & ;;
  x11)
    export XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=X DISPLAY=:77 GDK_BACKEND=x11
    Xvfb :77 -screen 0 2880x1024x24 > "$log" 2>&1 &
    for i in $(seq 50); do [ -e /tmp/.X11-unix/X77 ] && break; sleep .1; done; sleep .5
    xrandr --setmonitor left 1600/400x900/225+0+0 screen; xrandr --setmonitor right 1280/320x1024/256+1600+0 none
    openbox >> "$log" 2>&1 & ;;
esac
desk=$!
if [ "$kind" != x11 ]; then
  for i in $(seq 100); do w=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1); [ -n "$w" ] && break; sleep .1; done
  [ -n "$w" ] || { echo "$kind did not start:"; tail -30 "$log"; exit 3; }
  export WAYLAND_DISPLAY=$w; s=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock 2>/dev/null | head -1); [ -n "$s" ] && export SWAYSOCK=$s
fi
sleep 1.5
"$test"; code=$?
kill $desk 2>/dev/null; exit $code
