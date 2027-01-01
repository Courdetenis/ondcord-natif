#!/usr/bin/env bash
# Deux applications contre un vrai serveur et un vrai LiveKit, dans Docker. Sous Windows, Linux et
# macOS ; aucun micro, aucun haut-parleur, aucune fenêtre. Les images vont dans <dossier>.
# usage : ./crates/interface/essai-a-deux.sh <image du serveur> <dossier des images> [a_deux | jeux::jeux]
set -euo pipefail
image=${1:?image du serveur, par exemple ondcord-serveur:essai}
mkdir -p "${2:?dossier des images}"
images=$(cd "$2" && { pwd -W 2>/dev/null || pwd; })
cd "$(dirname "$0")/../.."
nom=ondcord-essai-a-deux-$$
nettoyer() {
  docker rm --force "$nom-serveur" "$nom-livekit" >/dev/null 2>&1 || true
  docker network rm "$nom" >/dev/null 2>&1 || true
}
trap nettoyer EXIT
# Sans quoi Git Bash traduit les chemins des conteneurs.
export MSYS_NO_PATHCONV=1
secret=$(openssl rand -hex 32)
export LIVEKIT_KEYS="essai: $secret" LIVEKIT_SECRET=$secret
export ONDCORD_ESSAI=http://127.0.0.1:18080 ONDCORD_ESSAI_SECRET ONDCORD_IMAGES=$images
ONDCORD_ESSAI_SECRET=essai-$(openssl rand -hex 8)
docker network create "$nom" >/dev/null
docker run --detach --name "$nom-livekit" --network "$nom" --network-alias livekit --env LIVEKIT_KEYS \
  --publish 127.0.0.1:18880:18880 --publish 127.0.0.1:18881:18881 --publish 127.0.0.1:18882:18882/udp \
  --env LIVEKIT_CONFIG="
port: 18880
rtc: { udp_port: 18882, tcp_port: 18881, use_external_ip: false, node_ip: 127.0.0.1 }
webhook: { api_key: essai, urls: ['http://serveur:8080/webhooks/livekit'] }
logging: { level: warn }
" livekit/livekit-server:v1.14.1 >/dev/null
docker run --detach --init --name "$nom-serveur" --network "$nom" --network-alias serveur \
  --publish 127.0.0.1:18080:8080 --tmpfs /donnees:uid=10001,gid=10001 --env ONDCORD_ECOUTE=0.0.0.0:8080 \
  --env ONDCORD_DONNEES=/donnees --env LIVEKIT_URL_PUBLIQUE=ws://127.0.0.1:18880 \
  --env LIVEKIT_URL_INTERNE=http://livekit:18880 --env LIVEKIT_CLE=essai --env LIVEKIT_SECRET \
  "$image" >/dev/null
curl --silent --fail --max-time 2 --retry 30 --retry-all-errors --retry-delay 1 "$ONDCORD_ESSAI/sante" >/dev/null
echo "$ONDCORD_ESSAI_SECRET" | docker exec --interactive "$nom-serveur" /ondcord-serveur admin creer Premier
# Un seul essai : troisième mot.
for essai in ${3:-a_deux jeux::jeux}; do
  ./outils/compiler.sh test -p interface --lib a_deux -- --ignored --exact "essai_reel::a_deux::$essai" --nocapture ||
  { docker logs --tail 20 "$nom-serveur"; docker logs --tail 20 "$nom-livekit"; exit 1; }
done
