#!/usr/bin/env bash
# Construit OndCord pour Linux, dans essais/OndCord-Linux. Pour Windows : artefact ondcord-windows de la CI.
set -euo pipefail
cd "$(dirname "$0")/.."
./outils/compiler.sh build --release --locked -p ondcord
mkdir -p essais/OndCord-Linux
install target/release/ondcord essais/OndCord-Linux/OndCord
echo "Prêt : essais/OndCord-Linux/OndCord"
