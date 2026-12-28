#!/usr/bin/env bash
# compiler.sh avec le son des partages en stéréo : le SDK LiveKit 0.15.0 le publie en mono.
# Corrige une copie du SDK dans target/, sans toucher au registre Cargo ni à Cargo.lock.
# Tout ce qui est livré passe par ici. usage : ./outils/stereo.sh build --release -p ondcord
set -euo pipefail
cd "$(dirname "$0")/.."
original=$(cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-gnu |
    python3 -c 'import json, pathlib, sys
p = next(p for p in json.load(sys.stdin)["packages"] if p["name"] == "livekit" and p["version"] == "0.15.0")
print(pathlib.Path(p["manifest_path"]).parent)')
mkdir -p target
travail=$(mktemp -d "$PWD/target/stereo.XXXXXX")
trap 'rm -rf -- "$travail"' EXIT
cp -R "$original" "$travail/livekit"
source_rs="$travail/livekit/src/room/participant/local_participant.rs"
# perl : le `sed` de macOS n'a pas la même écriture.
perl -i -pe 's/^(\s*)disable_dtx: !options\.dtx,\s*$/$&$1stereo: options.source == crate::prelude::TrackSource::ScreenshareAudio,\n/' "$source_rs"
grep -q 'stereo: options.source ==' "$source_rs"
# Chemin fixe, remplacé seulement s'il change : sinon Cargo recompile le SDK à chaque fois.
copie="$PWD/target/stereo"
if ! diff -rq "$travail" "$copie" >/dev/null 2>&1; then
    rm -rf -- "$copie"
    mv "$travail" "$copie"
fi
# Git Bash : cargo veut un chemin Windows.
if command -v cygpath >/dev/null 2>&1; then copie_cargo=$(cygpath -m "$copie"); else copie_cargo=$copie; fi
./outils/compiler.sh "$@" --locked --config "paths=['$copie_cargo/livekit']"
