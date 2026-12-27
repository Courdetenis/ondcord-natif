#!/usr/bin/env bash
# Vrais salons vidéo avec une mire, sur un LiveKit jetable. Aucune capture, aucun son, aucune fenêtre.
# usage : ./crates/video/essai-video.sh [filtre]
set -euo pipefail
cd "$(dirname "$0")/../.."
./outils/compiler.sh test --release -p video --no-run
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
./outils/compiler.sh test --release -p video "${1:-appel_filme}" -- \
  --ignored --nocapture --test-threads 1
