#!/usr/bin/env bash
# Construit l'image du serveur et le dossier à copier sur le NAS : essais/ondcord-nas.tar.gz.
set -euo pipefail
cd "$(dirname "$0")/.."
# Un nom par version : l'ancienne image reste sur le NAS, pour revenir en arrière.
image=ondcord-serveur:$(git describe --always --dirty)
docker build --build-arg CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-5}" -f deploiement/Dockerfile -t "$image" .
# Pas dans /tmp : il est en mémoire vive.
mkdir -p essais
dossier=$(mktemp -d -p essais)
trap 'rm -rf -- "$dossier"' EXIT
mkdir "$dossier/ondcord-nas"
docker save "$image" | gzip >"$dossier/ondcord-nas/image.tar.gz"
cp deploiement/{compose.yaml,livekit.yaml,Caddyfile,diagnostic.sh,installer.sh,LISEZ-MOI.md} "$dossier/ondcord-nas/"
tar -czf essais/ondcord-nas.tar.gz -C "$dossier" ondcord-nas
echo "Prêt : essais/ondcord-nas.tar.gz ($image)"
