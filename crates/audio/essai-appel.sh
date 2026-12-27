#!/usr/bin/env bash
# Appels réels entre deux `Appel`, sans aucun son sur la machine : PipeWire privé sans matériel et
# LiveKit jetable. usage : ./crates/audio/essai-appel.sh [filtre] ; les WAV vont dans target/essai-appel.
set -euo pipefail
cd "$(dirname "$0")/../.."
./outils/compiler.sh test --release -p audio --no-run
export ONDCORD_WAV="$PWD/target/essai-appel" ONDCORD_LIVEKIT=ondcord-test-audio
mkdir -p "$ONDCORD_WAV"

bac=$(mktemp -d --suffix=-ondcord-bac)
fils=()
nettoyer() {
  for fil in "${fils[@]}"; do kill "$fil" 2>/dev/null || true; done
  wait 2>/dev/null || true
  docker rm --force "$ONDCORD_LIVEKIT" >/dev/null 2>&1 || true
  rm -rf "$bac"
}
trap nettoyer EXIT
cat >"$bac/livekit.yaml" <<'YAML'
port: 17880
rtc: { udp_port: 17882, tcp_port: 17881, use_external_ip: false, node_ip: 127.0.0.1 }
keys: { essai: secret-d-essai-sans-valeur-0123456789 }
logging: { level: warn }
YAML
docker run --detach --name "$ONDCORD_LIVEKIT" --volume "$bac/livekit.yaml:/livekit.yaml:ro" \
  --publish 127.0.0.1:17880:17880 --publish 127.0.0.1:17881:17881 \
  --publish 127.0.0.1:17882:17882/udp livekit/livekit-server:v1.14.1 --config /livekit.yaml >/dev/null

# Le profil « policy » de WirePlumber n'ouvre aucun matériel.
compilation="${RUSTC_WRAPPER:-}"
isole=(env -u DBUS_SESSION_BUS_ADDRESS -u PIPEWIRE_REMOTE -u PULSE_SERVER XDG_RUNTIME_DIR="$bac"
  XDG_CONFIG_HOME="$bac/config" XDG_STATE_HOME="$bac/etat" RUSTC_WRAPPER="$compilation")
"${isole[@]}" pipewire >"$bac/pipewire.log" 2>&1 & fils+=($!)
export ONDCORD_PIPEWIRE=$!
until [[ -S "$bac/pipewire-0" ]]; do sleep 0.1; done
"${isole[@]}" wireplumber --profile policy >"$bac/wireplumber.log" 2>&1 & fils+=($!)
until curl --silent --fail --max-time 1 http://127.0.0.1:17880 >/dev/null; do sleep 0.2; done
"${isole[@]}" ./outils/compiler.sh test --release -p audio "${1:-appel_a_deux}" -- \
  --ignored --nocapture --test-threads 1
