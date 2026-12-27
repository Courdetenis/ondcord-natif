#!/usr/bin/env bash
# Vrais salons vidéo avec une mire, sur un LiveKit jetable. Aucune capture, aucun son, aucune fenêtre.
# usage : ./crates/video/essai-video.sh [filtre]
#         ./crates/video/essai-video.sh mesurer [secondes, 60 par défaut]
# `mesurer` partage la mire en 1080p60 et la regarde dans un compositeur KDE sans écran.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ "${2:-60}" =~ ^[1-9][0-9]*$ ]] || { echo "Durée attendue en secondes entières." >&2; exit 2; }
compilation="$(./outils/compiler.sh test --release -p video --no-run 2>&1)" || {
  echo "$compilation" >&2
  exit 1
}
envoi="$(sed -n 's/.*Executable unittests.*(\(.*\))/\1/p' <<<"$compilation")"
if [[ "${1:-}" == mesurer ]]; then
  ./outils/compiler.sh build --release -p rendu-video --example regarder
fi
nom=ondcord-test-video
bac=$(mktemp -d)
nettoyer() {
  docker rm --force "$nom" >/dev/null 2>&1 || true
  rm -rf "$bac"
}
trap nettoyer EXIT
cat >"$bac/livekit.yaml" <<'YAML'
port: 27880
rtc: { udp_port: 27882, tcp_port: 27881, use_external_ip: false, node_ip: 127.0.0.1 }
keys: { essai: secret-d-essai-sans-valeur-0123456789 }
logging: { level: warn }
YAML
docker run --detach --name "$nom" --volume "$bac/livekit.yaml:/livekit.yaml:ro" \
  --publish 127.0.0.1:27880:27880 --publish 127.0.0.1:27881:27881 \
  --publish 127.0.0.1:27882:27882/udp livekit/livekit-server:v1.14.1 --config /livekit.yaml >/dev/null
until curl --silent --fail --max-time 1 http://127.0.0.1:27880 >/dev/null; do sleep 0.2; done
if [[ "${1:-}" != mesurer ]]; then
  "$envoi" "essais::${1:-}" --ignored --nocapture --test-threads 1
  exit
fi

# Rien du bureau n'est visible des programmes mesurés : ni ses dossiers, ni son D-Bus, ni son écran.
env --unset=DISPLAY --unset=WAYLAND_DISPLAY --unset=DBUS_SESSION_BUS_ADDRESS \
  --unset=SESSION_MANAGER HOME="$bac" XDG_RUNTIME_DIR="$bac" XDG_CONFIG_HOME="$bac/.config" \
  XDG_CACHE_HOME="$bac/.cache" XDG_DATA_HOME="$bac/.local/share" XDG_SESSION_TYPE=wayland \
  ENVOI="$envoi" REGARDER="${CARGO_TARGET_DIR:-target}/release/examples/regarder" \
  ONDCORD_DUREE="${2:-60}" dbus-run-session -- bash -c '
  set -euo pipefail
  trap "kill \$(jobs -p) 2>/dev/null || true; wait || true" EXIT
  export WAYLAND_DISPLAY=ondcord-test-video
  kwin_wayland --virtual --width 1920 --height 1080 --no-lockscreen --no-kactivities \
    --no-global-shortcuts --socket "$WAYLAND_DISPLAY" >"$HOME/kwin.log" 2>&1 &
  for _ in {1..100}; do [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]] && break; sleep 0.1; done
  # Aucun portail ne doit démarrer.
  export DBUS_SESSION_BUS_ADDRESS="unix:path=$HOME/bus-inactif"
  ONDCORD_DUREE=$((ONDCORD_DUREE + 10)) "$ENVOI" essais::banc_envoi --ignored --nocapture &
  a=$!
  sleep 2
  "$REGARDER" "$ONDCORD_DUREE" &
  b=$!
  sleep 5
  coups() { awk "{print \$14 + \$15}" "/proc/$1/stat"; }
  memoire() { awk "/^VmRSS|^RssAnon/ {printf \"%s %.0f Mo  \", \$1, \$2 / 1024}" "/proc/$1/status"; }
  avant=("$(coups $a)" "$(coups $b)" "$SECONDS")
  while sleep 10 && kill -0 $b 2>/dev/null; do
    ecoule=$(((SECONDS - avant[2]) * $(getconf CLK_TCK) * $(nproc)))
    [[ -r /proc/$a/stat && -r /proc/$b/stat ]] || break
    ca=$(($(coups $a) - avant[0])) cb=$(($(coups $b) - avant[1]))
    awk -v a=$ca -v b=$cb -v e=$ecoule -v ma="$(memoire $a)" -v mb="$(memoire $b)" -v s=$SECONDS \
      "BEGIN {printf \"%d s : envoi %.2f %% de la machine, %s; regard %.2f %%, %s\n\", s, a/e*100, ma, b/e*100, mb}"
  done
'
