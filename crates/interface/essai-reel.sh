#!/usr/bin/env bash
# Parcours complet de l'application contre un vrai serveur et un vrai LiveKit, sans fenêtre, sans micro
# et sans aucun son : PipeWire privé sans matériel. usage : ./crates/interface/essai-reel.sh <ondcord-serveur>
set -euo pipefail
export ONDCORD_SERVEUR=$(realpath "${1:?chemin du binaire ondcord-serveur}")
cd "$(dirname "$0")/../.."
./outils/compiler.sh test -p interface --no-run

bac=$(mktemp -d --suffix=-ondcord-reel)
fils=()
nettoyer() {
  for fil in "${fils[@]}"; do kill "$fil" 2>/dev/null || true; done
  wait 2>/dev/null || true
  docker rm --force ondcord-essai-interface >/dev/null 2>&1 || true
  rm -rf "$bac"
}
trap nettoyer EXIT

export LIVEKIT_CLE=essai LIVEKIT_SECRET=secret-d-essai-sans-valeur-0123456789
export LIVEKIT_URL_PUBLIQUE=ws://127.0.0.1:18880 LIVEKIT_URL_INTERNE=http://127.0.0.1:18880
export ONDCORD_DONNEES="$bac/donnees" ONDCORD_ECOUTE=127.0.0.1:18080
export ONDCORD_ESSAI=http://127.0.0.1:18080 ONDCORD_ESSAI_SECRET="essai-sans-valeur-$RANDOM"
mkdir "$ONDCORD_DONNEES"
echo "$ONDCORD_ESSAI_SECRET" | "$ONDCORD_SERVEUR" admin creer Premier

cat >"$bac/livekit.yaml" <<YAML
port: 18880
bind_addresses: ["127.0.0.1"]
rtc: { udp_port: 18882, tcp_port: 18881, use_external_ip: false, node_ip: 127.0.0.1 }
keys: { $LIVEKIT_CLE: $LIVEKIT_SECRET }
webhook: { api_key: $LIVEKIT_CLE, urls: ["$ONDCORD_ESSAI/webhooks/livekit"] }
logging: { level: warn }
YAML
# Réseau de la machine : LiveKit doit joindre le serveur pour annoncer les arrivées.
docker run --detach --name ondcord-essai-interface --network host \
  --volume "$bac/livekit.yaml:/livekit.yaml:ro" \
  livekit/livekit-server:v1.14.1 --config /livekit.yaml >/dev/null

# Le profil « policy » de WirePlumber n'ouvre aucun matériel.
isole=(env -u DBUS_SESSION_BUS_ADDRESS -u PIPEWIRE_REMOTE -u PULSE_SERVER XDG_RUNTIME_DIR="$bac"
  XDG_CONFIG_HOME="$bac/config" XDG_STATE_HOME="$bac/etat")
"${isole[@]}" pipewire >"$bac/pipewire.log" 2>&1 & fils+=($!)
until [[ -S "$bac/pipewire-0" ]]; do sleep 0.1; done
"${isole[@]}" wireplumber --profile policy >"$bac/wireplumber.log" 2>&1 & fils+=($!)
until curl --silent --fail --max-time 1 http://127.0.0.1:18880 >/dev/null; do sleep 0.2; done
"${isole[@]}" ./outils/compiler.sh test -p interface parcours -- --ignored --nocapture
