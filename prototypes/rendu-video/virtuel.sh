#!/usr/bin/env bash
# Mesure la mire dans un compositeur KDE distinct, sans ouvrir de fenêtre sur le bureau.
# Même syntaxe que mesurer.sh. Nécessite kwin_wayland, dbus-run-session et nvidia-smi.
set -euo pipefail
cd "$(dirname "$0")/../.."
dossier="$(mktemp -d /tmp/ondcord-test-rendu-XXXXXXXX)"
trap 'rm -rf -- "$dossier"' EXIT
export HOME="$dossier" XDG_RUNTIME_DIR="$dossier"
export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
export XDG_SESSION_TYPE=wayland
unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER

dbus-run-session -- bash -c '
  set -euo pipefail
  kwin_wayland --virtual --width 1920 --height 1080 --no-lockscreen --no-kactivities \
    --no-global-shortcuts --socket ondcord-test-rendu >"$HOME/kwin.log" 2>&1 &
  kwin=$!
  trap "kill $kwin 2>/dev/null || true; wait $kwin || true" EXIT
  export WAYLAND_DISPLAY=ondcord-test-rendu
  for i in {1..100}; do
    if [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then break; fi
    sleep 0.1
  done
  if ! [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
    tail "$HOME/kwin.log" >&2
    exit 1
  fi
  # La mire ne demande aucun portail et ne doit pas démarrer ceux de cette session.
  DBUS_SESSION_BUS_ADDRESS="unix:path=$HOME/bus-inactif" ONDCORD_KWIN="$kwin" \
    ./prototypes/rendu-video/mesurer.sh "$@"
' bash "$@"
