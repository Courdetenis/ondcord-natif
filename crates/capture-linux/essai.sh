#!/usr/bin/env bash
# Essais de la capture sans rien prendre de la machine : PipeWire et D-Bus privés, dossiers jetables,
# vrai xdg-desktop-portal, et un faux bureau qui répond à la place de la personne.
# usage : ./crates/capture-linux/essai.sh [filtre]
# Demande pipewire, wireplumber, dbus-run-session, xdg-desktop-portal, python-dbus et python-gobject.
set -euo pipefail
cd "$(dirname "$0")/../.."
./outils/compiler.sh test --release -p capture-linux --no-run
bac=$(mktemp -d --suffix=-ondcord-bac)
trap 'rm -rf "$bac"' EXIT
mkdir -p "$bac"/{config,donnees,etat,cache,portails}
cat >"$bac/portails/essai.portal" <<'INI'
[portal]
DBusName=org.freedesktop.impl.portal.desktop.essai
Interfaces=org.freedesktop.impl.portal.ScreenCast;org.freedesktop.impl.portal.GlobalShortcuts;
INI
printf '[preferred]\ndefault=essai\n' >"$bac/portails/portals.conf"
# Aucun service du système ne démarre sur ce bus.
cat >"$bac/bus.conf" <<XML
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:dir=$bac</listen>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/>
<allow own="*"/></policy></busconfig>
XML
trouve() { for p in /usr/lib /usr/libexec; do [[ -x "$p/$1" ]] && { echo "$p/$1"; return; }; done; echo "$1 introuvable" >&2; exit 1; }
export PORTAIL_ESSAI PERMISSIONS_ESSAI
PORTAIL_ESSAI=$(trouve xdg-desktop-portal) PERMISSIONS_ESSAI=$(trouve xdg-permission-store)
env -u PIPEWIRE_REMOTE -u PULSE_SERVER -u WAYLAND_DISPLAY -u DISPLAY -u SESSION_MANAGER \
  HOME="$bac" PIPEWIRE_RUNTIME_DIR="$bac" XDG_RUNTIME_DIR="$bac" XDG_CONFIG_HOME="$bac/config" XDG_DATA_HOME="$bac/donnees" \
  XDG_STATE_HOME="$bac/etat" XDG_CACHE_HOME="$bac/cache" XDG_CURRENT_DESKTOP=essai \
  XDG_DESKTOP_PORTAL_DIR="$bac/portails" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
  RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
  dbus-run-session --config-file="$bac/bus.conf" -- bash -euo pipefail -c '
  fils=()
  finir() { kill "${fils[@]}" 2>/dev/null || true; wait 2>/dev/null || true; }
  trap finir EXIT
  lancer() { local nom=$1; shift; "$@" >"$XDG_RUNTIME_DIR/$nom.log" 2>&1 & fils+=($!); }
  lancer pipewire pipewire
  export ONDCORD_PIPEWIRE=$!
  until [[ -S "$XDG_RUNTIME_DIR/pipewire-0" ]]; do sleep 0.1; done
  # Le profil « policy » de WirePlumber n ouvre aucun matériel.
  lancer wireplumber wireplumber --profile policy
  # Une sortie sans appareil : elle fait avancer le son sans rien jouer.
  sleep 0.5
  pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=ondcord-essai-sortie
    media.class=Audio/Sink object.linger=true audio.position=[FL FR] }" >/dev/null
  lancer permissions "$PERMISSIONS_ESSAI"
  lancer bureau python3 crates/capture-linux/essai.py
  sleep 0.5
  lancer portail "$PORTAIL_ESSAI" --verbose
  export ONDCORD_PORTAIL=$!
  sleep 1
  code=0
  ./outils/compiler.sh test --release -p capture-linux "$1" -- --ignored --nocapture --test-threads 1 || code=$?
  if (( code )) || [[ -n "${ONDCORD_JOURNAUX:-}" ]]; then tail -n 25 "$XDG_RUNTIME_DIR"/{bureau,portail,wireplumber,pipewire,kwin,qml}.log 2>/dev/null || true; fi
  exit "$code"
' bash "${1:-}"
