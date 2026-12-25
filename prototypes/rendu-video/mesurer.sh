#!/usr/bin/env bash
# Mesure les pistes l'une après l'autre sous Linux, avec une carte NVIDIA et KDE.
# usage : ./prototypes/rendu-video/mesurer.sh [secondes par essai, 60 par défaut]
# Compiler d'abord : ./outils/compiler.sh build --release --manifest-path prototypes/rendu-video/Cargo.toml
set -euo pipefail
cd "$(dirname "$0")/../.."
programme="${CARGO_TARGET_DIR:-prototypes/rendu-video/target}/release/proto-rendu-video"
duree="${1:-60}"
if [[ ! "$duree" =~ ^[1-9][0-9]*$ ]] || (( duree < 6 )); then
  echo "Durée attendue en secondes entières, 6 au minimum." >&2
  exit 2
fi
[[ -x "$programme" ]] || { echo "Compiler d'abord $programme" >&2; exit 1; }
kwin="${ONDCORD_KWIN:-$(pgrep -u "$(id -u)" -x -o kwin_wayland)}" || { echo "KWin Wayland absent" >&2; exit 1; }
[[ "$kwin" =~ ^[0-9]+$ ]] || { echo "PID KWin manquant" >&2; exit 1; }
coups="$(getconf CLK_TCK)"
carte="$(mktemp)"
trap 'rm -f -- "$carte"' EXIT

cpu_kwin() { awk '{print $14 + $15}' "/proc/$kwin/stat"; }

# Moyennes sur $2 secondes : usage du GPU par le processus $1 et par KWin, fréquence et puissance
# de la carte. Le pourcentage seul trompe : il monte quand la carte baisse sa fréquence.
gpu() {
  timeout "$2" nvidia-smi --query-gpu=clocks.gr,power.draw --format=csv,noheader,nounits -l 1 \
    >"$carte" &
  local suivi=$!
  nvidia-smi pmon -s um -c "$2" | awk -v p="$1" -v k="$kwin" '
    $2 == p { if ($4 != "-") u += $4; m = $10; n++ }
    $2 == k { if ($4 != "-") v += $4; o++ }
    END {
      if (p && !n) { print "Processus absent des mesures GPU" > "/dev/stderr"; exit 1 }
      if (p) printf "GPU %.1f %%, mémoire vidéo %s Mo, ", u / n, m
      if (o) printf "KWin %.1f %%", v / o
    }'
  wait "$suivi" || [[ $? == 124 ]]
  awk -F, '{ f += $1; w += $2 } END { if (!NR) exit 1; printf ", %.0f MHz, %.1f W\n", f / NR, w / NR }' "$carte"
}

# Carte graphique et CPU de KWin pendant $2 secondes, pour le processus $1.
suivre() {
  local avant debut
  avant="$(cpu_kwin)"
  debut="$(cut -d' ' -f1 /proc/uptime)"
  gpu "$1" "$2"
  awk -v d="$(($(cpu_kwin) - avant))" -v c="$coups" -v debut="$debut" -v n="$(nproc)" \
    '{ printf "CPU de KWin %.2f %% de la machine\n", d / c / ($1 - debut) / n * 100 }' /proc/uptime
}

essai() {
  echo
  echo "=== $*"
  echo "charge avant : $(cut -d' ' -f1-3 /proc/loadavg)"
  "$programme" "$@" --duree "$duree" --releve "${RELEVE:-$duree}" &
  local pid=$!
  sleep 3
  if ! kill -0 "$pid" 2>/dev/null; then
    wait "$pid"
    echo "Essai interrompu avant les mesures" >&2
    exit 1
  fi
  suivre "$pid" "$((duree - 5))"
  wait "$pid"
}

if [[ $# -gt 1 ]]; then
  essai "${@:2}"
  exit
fi

echo "Sans la fenêtre, pour comparer :"
suivre 0 10
essai --piste native --format nv12
essai --piste texture --format nv12
essai --piste image --format nv12
essai --piste texture --format cpu
essai --piste texture --format bgra
