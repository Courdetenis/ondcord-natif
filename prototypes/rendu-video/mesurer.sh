#!/usr/bin/env bash
# Mesure les pistes l'une après l'autre sous Linux, avec une carte NVIDIA et KDE.
# usage : ./prototypes/rendu-video/mesurer.sh [secondes par essai, 60 par défaut]
# Compiler d'abord : ./outils/compiler.sh build --release --manifest-path prototypes/rendu-video/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/../.."
programme="${CARGO_TARGET_DIR:-prototypes/rendu-video/target}/release/proto-rendu-video"
duree="${1:-60}"
kwin="$(pgrep -x kwin_wayland | head -1)"
coups="$(getconf CLK_TCK)"

cpu_kwin() { awk '{print $14 + $15}' "/proc/$kwin/stat"; }

# Moyennes sur $2 secondes : usage du GPU par le processus $1 et par KWin, fréquence et puissance
# de la carte. Le pourcentage seul trompe : il monte quand la carte baisse sa fréquence.
gpu() {
  local carte
  carte="$(mktemp)"
  timeout "$2" nvidia-smi --query-gpu=clocks.gr,power.draw --format=csv,noheader,nounits -l 1 \
    >"$carte" &
  nvidia-smi pmon -s um -c "$2" | awk -v p="$1" -v k="$kwin" '
    $2 == p { if ($4 != "-") u += $4; m = $10; n++ }
    $2 == k { if ($4 != "-") v += $4; o++ }
    END { printf "GPU %.1f %%, KWin %.1f %%, mémoire vidéo %s Mo", u / (n ? n : 1), v / (o ? o : 1), m }'
  wait $! || true
  awk -F, '{ f += $1; w += $2 } END { printf ", %.0f MHz, %.1f W\n", f / NR, w / NR }' "$carte"
  rm "$carte"
}

# Carte graphique et CPU de KWin pendant $2 secondes, pour le processus $1.
suivre() {
  local avant
  avant="$(cpu_kwin)"
  gpu "$1" "$2"
  awk -v d="$(($(cpu_kwin) - avant))" -v c="$coups" -v s="$2" -v n="$(nproc)" \
    'BEGIN { printf "CPU de KWin %.2f %% de la machine\n", d / c / s / n * 100 }'
}

essai() {
  echo
  echo "=== $*"
  echo "charge avant : $(cut -d' ' -f1-3 /proc/loadavg)"
  "$programme" "$@" --duree "$duree" --releve "${RELEVE:-$duree}" &
  local pid=$!
  sleep 3
  suivre "$pid" "$((duree - 5))"
  wait "$pid"
}

if [[ $# -gt 1 ]]; then
  essai "${@:2}"
  exit
fi

echo "Sans la fenêtre, pour comparer :"
suivre 0 10
essai --piste image
essai --piste texture --format cpu
essai --piste texture --format nv12
essai --piste texture --format bgra
essai --piste native --format nv12
