#!/usr/bin/env bash
# Construit l'image du serveur et le dossier à copier sur le NAS : essais/ondcord-nas.tar.gz.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build --build-arg CARGO_BUILD_JOBS=5 -f prototypes/serveur/Dockerfile -t ondcord-serveur:proto .
dossier=$(mktemp -d)
trap 'rm -rf -- "$dossier"' EXIT
mkdir "$dossier/ondcord-nas"
docker save ondcord-serveur:proto | gzip >"$dossier/ondcord-nas/image.tar.gz"
cp deploiement/{compose.yaml,compose.prototype.yaml,livekit.yaml,Caddyfile,diagnostic.sh,installer.sh} "$dossier/ondcord-nas/"
mkdir -p essais
tar -czf essais/ondcord-nas.tar.gz -C "$dossier" ondcord-nas
echo "Prêt : essais/ondcord-nas.tar.gz"
