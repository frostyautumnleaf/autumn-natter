#!/bin/bash
# Starts a desktop without a screen and works on it: linux.sh sway|kwin|x11|gnome TEST-PROGRAM
# Nothing of the desktop of whoever calls it is touched: it has a bus, a folder and a home of its own.
set -u
kind=$1; test=$(readlink -f "$2"); here=$(dirname "$(readlink -f "$0")")
export NATTER_DESKTOP_FILES=$here NATTER_DESKTOP_OUT=${NATTER_DESKTOP_OUT:-$PWD/desktop-out}
if [ -z "${INSIDE:-}" ]; then
  room=$(mktemp -d); chmod 700 "$room"; mkdir -p "$room/home/.config" "$NATTER_DESKTOP_OUT"
  unset DISPLAY WAYLAND_DISPLAY SWAYSOCK AT_SPI_BUS_ADDRESS NO_AT_BRIDGE
  export INSIDE=1 HOME=$room/home XDG_RUNTIME_DIR=$room XDG_CONFIG_HOME=$room/home/.config XDG_DATA_HOME=$room/home/.local/share ACCESSIBILITY_ENABLED=1 ATSPI_DBUS_IMPLEMENTATION=dbus-daemon
  # Firefox asks for the desktop's portals, which have nothing to offer here.
  if [ "$kind" != gnome ]; then
    mkdir -p "$room/dbus-1/services"; printf '[D-BUS Service]\nName=org.freedesktop.portal.Desktop\nExec=/bin/false\n' > "$room/dbus-1/services/org.freedesktop.portal.Desktop.service"
  fi
  dbus-run-session -- bash "$0" "$kind" "$test"; code=$?
  rm -rf "$room"; exit $code
fi
log=$NATTER_DESKTOP_OUT/$kind.log
# Desktops may ask for a better place in the queue of the system. Containers refuse programs with
# such a right; a copy has none.
bare() { mkdir -p "$XDG_RUNTIME_DIR/bare"; cp "$(readlink -f "$(command -v "$1")")" "$XDG_RUNTIME_DIR/bare/$1"; PATH=$XDG_RUNTIME_DIR/bare:$PATH; }
case $kind in
  sway)
    printf 'xwayland enable\nfocus_follows_mouse no\noutput HEADLESS-1 resolution 1600x900 position 0,0\noutput HEADLESS-2 resolution 1920x1080 position 1600,-100 scale 1.5\nfocus output HEADLESS-1\n' > "$HOME/sway.conf"
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=sway; bare sway
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 sway -c "$HOME/sway.conf" > "$log" 2>&1 & ;;
  kwin)
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE; bare kwin_wayland
    KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --output-count 2 --width 1600 --height 900 --no-lockscreen > "$log" 2>&1 & ;;
  gnome)
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME; bare gnome-shell
    # Else the portal is started without knowing the desktop, and then it has no screens to offer.
    dbus-update-activation-environment XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR
    [ -e /run/dbus/system_bus_socket ] || { mkdir -p /run/dbus; dbus-daemon --system --fork; }
    # GNOME Shell does not start without the service for logins; its own tests use this stand-in too.
    busctl --system status org.freedesktop.login1 > /dev/null 2>&1 || { python3 -m dbusmock --system --template logind > "$NATTER_DESKTOP_OUT/logind.log" 2>&1 & sleep 1.5; }
    gsettings set org.gnome.desktop.interface toolkit-accessibility true; gsettings set org.gnome.desktop.interface enable-animations false
    gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
    pipewire > "$NATTER_DESKTOP_OUT/pipewire.log" 2>&1 & sleep .3; wireplumber > "$NATTER_DESKTOP_OUT/wireplumber.log" 2>&1 &
    gnome-shell --headless --unsafe-mode --virtual-monitor 1600x900 --virtual-monitor 1280x1024 > "$log" 2>&1 & ;;
  x11)
    export XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=X DISPLAY=:77 GDK_BACKEND=x11
    # Without -noreset the two monitors are gone as soon as xrandr ends.
    Xvfb :77 -noreset -screen 0 2880x1024x24 > "$log" 2>&1 &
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
# Browsers shall not try a graphics card that only exists for KWin.
[ "$kind" = kwin ] && export LIBGL_ALWAYS_SOFTWARE=1
if [ "$kind" = gnome ]; then
  sleep 4; export DISPLAY=$(grep -oE 'X11 display :[0-9]+' "$log" | head -1 | grep -oE ':[0-9]+') XAUTHORITY=$(ls "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2>/dev/null | head -1)
  echo "X11 display: $DISPLAY"; dbus-update-activation-environment WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR
  p=$(gdbus call --session --dest org.freedesktop.DBus --object-path / --method org.freedesktop.DBus.GetConnectionUnixProcessID org.freedesktop.portal.Desktop 2>/dev/null | sed 's/uint32//' | tr -dc 0-9)
  [ -n "$p" ] && kill "$p" && echo "the portal starts anew"
  # A new session starts in the overview; people are out of it when they work.
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval 'Main.overview.hide()'
  python3 "$here/allow.py" > "$NATTER_DESKTOP_OUT/allow.txt" 2>&1 &
fi
if [ -n "${NATTER_DESKTOP_TREE:-}" ] && [ "$kind" = x11 ]; then
  # Does Qt 5 tell more when it is told to in its environment?
  gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.GetAll org.a11y.Status
  QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 QTWEBENGINE_DISABLE_SANDBOX=1 timeout 9 "${NATTER_BROWSER:-falkon}" --no-remote --private-browsing "file://$here/harbour.html" > /dev/null 2>&1 &
  sleep 5; echo "told to by its environment:"; timeout 3 python3 "$here/tree.py" | head -20; sleep 3
fi
[ -n "${NATTER_DESKTOP_TREE:-}" ] && { python3 "$here/tree.py" > "$NATTER_DESKTOP_OUT/tree.txt" 2>&1 & }
"$test"; code=$?
kill $desk 2>/dev/null; exit $code
