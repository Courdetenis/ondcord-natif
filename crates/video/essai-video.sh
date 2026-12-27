#!/usr/bin/env bash
# Vrais salons vidéo avec une mire, sur un LiveKit jetable. Aucune capture, aucun son, aucune fenêtre.
# usage : ./crates/video/essai-video.sh [filtre]
#         ./crates/video/essai-video.sh mesurer [secondes, 50 par défaut] [partage ou webcam]
# `mesurer` passe par les vraies captures, dans le bac à sable de `capture-linux/essai.sh` : faux
# bureau, vrai portail, fausse webcam, et un compositeur KDE sans écran pour regarder.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ "${2:-50}" =~ ^[1-9][0-9]*$ ]] || { echo "Durée attendue en secondes entières." >&2; exit 2; }
if [[ "${1:-}" == mesurer ]]; then
  ./outils/compiler.sh build --release -p video --example appeler
  ./outils/compiler.sh build --release -p rendu-video --example regarder
else
  ./outils/compiler.sh test --release -p video --no-run
fi
nom=ondcord-test-video
# Le goulot de `voix_pendant_un_partage` prend le port annoncé, et LiveKit celui d'à côté.
udp=27882
[[ "${1:-}" == voix_pendant* ]] && udp=27892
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
  --publish "127.0.0.1:$udp:27882/udp" livekit/livekit-server:v1.14.1 --config /livekit.yaml >/dev/null
until curl --silent --fail --max-time 1 http://127.0.0.1:27880 >/dev/null; do sleep 0.2; done
if [[ "${1:-}" == mesurer ]]; then
  # Cargo passe le programme d'essai de `capture-linux` à ce lanceur, au lieu de l'exécuter.
  export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$PWD/crates/video/mesurer.sh"
  export EXEMPLES="${CARGO_TARGET_DIR:-$PWD/target}/release/examples" DUREE="${2:-50}" GENRE="${3:-partage}"
  ./crates/capture-linux/essai.sh bureau_a_part
else
  ./outils/compiler.sh test --release -p video "${1:-essais::}" -- \
    --ignored --nocapture --test-threads 1
fi
