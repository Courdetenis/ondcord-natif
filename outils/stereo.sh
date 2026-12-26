#!/usr/bin/env bash
# Correctif local au prototype, sans modifier le registre Cargo ni Cargo.lock.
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
sed -i '/disable_dtx: !options.dtx,/a\        stereo: options.source == crate::prelude::TrackSource::ScreenshareAudio,' "$source_rs"
grep -q 'stereo: options.source ==' "$source_rs"
# Git Bash : cargo veut un chemin Windows.
if command -v cygpath >/dev/null 2>&1; then travail_cargo=$(cygpath -m "$travail"); else travail_cargo=$travail; fi
./outils/compiler.sh "$@" --locked --config "paths=['$travail_cargo/livekit']"
