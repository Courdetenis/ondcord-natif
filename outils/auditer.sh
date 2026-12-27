#!/usr/bin/env bash
# Vérifie les deux espaces Cargo. Les diagnostics détaillés restent hors des journaux publics.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
mkdir -p target/audit
outils="$PWD/target/outils/bin"
code=0
for espace in . prototypes/rendu-video; do
  nom=application
  if [[ "$espace" != . ]]; then nom=banc; fi
  options=()
  if [[ "$espace" != . ]]; then options+=(--no-fetch); fi
  if ! "$outils/cargo-audit" audit --file "$espace/Cargo.lock" "${options[@]}" --json \
      >"target/audit/avis-$nom.json" 2>"target/audit/avis-$nom.log"; then
    echo "$nom : contrôle RustSec en échec, relancer outils/auditer.sh localement." >&2
    code=1
  fi
  if ! "$outils/cargo-deny" --locked --config deny.toml --manifest-path "$espace/Cargo.toml" \
      check licenses >"target/audit/licences-$nom.log" 2>&1; then
    echo "$nom : contrôle des licences en échec, relancer outils/auditer.sh localement." >&2
    code=1
  fi
done
exit "$code"
