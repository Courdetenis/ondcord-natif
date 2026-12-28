#!/usr/bin/env bash
# Lance cargo en limitant le nombre de compilations simultanees entre tous les agents.
# usage : ./outils/compiler.sh <check|build|test|clippy|run|...> [options cargo]
# ONDCORD_COMPILATIONS : compilations en parallele (3 par defaut)
# ONDCORD_TACHES       : processus par compilation (coeurs / compilations par defaut)
set -euo pipefail
max="${ONDCORD_COMPILATIONS:-3}"
taches="${ONDCORD_TACHES:-$(( ($(nproc 2>/dev/null || sysctl -n hw.ncpu) + max - 1) / max ))}"
verrous="${XDG_RUNTIME_DIR:-/tmp}/ondcord-verrous-$(id -u)"
mkdir -p "$verrous"

if command -v sccache >/dev/null 2>&1; then
  export RUSTC_WRAPPER="${RUSTC_WRAPPER:-sccache}"
  export CARGO_INCREMENTAL=0
fi
export CARGO_BUILD_JOBS="$taches"
# Sans cuda.h, le SDK LiveKit se compile sans NVENC ni decodage NVIDIA, avec un simple avertissement.
if [[ -z "${CUDA_HOME:-}" && -f /opt/cuda/include/cuda.h ]]; then export CUDA_HOME=/opt/cuda; fi

# Git Bash sous Windows et macOS n'ont pas flock : une seule personne y compile, sans file d'attente.
if ! command -v flock >/dev/null 2>&1; then exec "${CARGO:-cargo}" "$@"; fi

annonce=0
while true; do
  for ((i = 1; i <= max; i++)); do
    exec {fd}>"$verrous/place-$i"
    if flock -n "$fd"; then
      echo "[compiler] place $i sur $max, $taches processus" >&2
      code=0
      "${CARGO:-cargo}" "$@" {fd}>&- || code=$?
      exit "$code"
    fi
    exec {fd}>&-
  done
  if (( annonce == 0 )); then echo "[compiler] toutes les places sont prises, attente" >&2; annonce=1; fi
  sleep 2
done
