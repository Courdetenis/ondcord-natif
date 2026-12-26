#!/usr/bin/env bash
# Construit le logiciel des essais pour Linux, dans essais/linux.
set -euo pipefail
cd "$(dirname "$0")/.."
./outils/stereo.sh build --release -p proto-capture-linux
./outils/compiler.sh build --release --locked -p proto-audio
CARGO_TARGET_DIR="$PWD/target/rendu" ./outils/compiler.sh build --release --locked \
  --manifest-path prototypes/rendu-video/Cargo.toml
mkdir -p essais/linux
install target/release/proto-{audio,capture-linux} essais/linux/
install target/rendu/release/proto-rendu-video essais/linux/OndCord-Essais
echo "Prêt : essais/linux/OndCord-Essais"
