#!/usr/bin/env bash
# Montre la fin utile d'un journal dans les annotations de GitHub, lisibles sans compte.
# usage : ./outils/annoter.sh <journal>
set -euo pipefail
sed $'s/\x1b\\[[0-9;]*m//g' "$1" | grep -nE -A7 '^(error|Undefined symbols)|panicked at|FAILED|ld: |fatal error|error:' |
    head -c 24000 | split -b 3500 - morceau- || true
for morceau in morceau-*; do
    [[ -e $morceau ]] || { echo "::error::$(tail -c 3000 "$1" | perl -0pe 's/%/%25/g; s/\n/%0A/g')"; break; }
    echo "::error::$(perl -0pe 's/%/%25/g; s/\r//g; s/\n/%0A/g' "$morceau")"
done
