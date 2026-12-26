#!/usr/bin/env bash
# Demande un jeton au serveur, puis lance un prototype avec ce jeton dans son environnement.
# usage : ./prototypes/jeton.sh https://DOMAINE_API programme [options]
# Le code d'accès se tape au clavier : ni lui ni le jeton n'apparaissent dans une commande.
# ONDCORD_SALON : numéro du salon, 1 par défaut. Le mot ADRESSE devient l'adresse du salon.
set -euo pipefail
if (( $# < 2 )); then sed -n '2,5s/^# //p' "$0" >&2; exit 2; fi
serveur="${1%/}"; shift
read -rsp "Code d'accès : " code </dev/tty; echo >&2
reponse=$(printf 'header = "Authorization: Bearer %s"\n' "$code" |
  curl --silent --show-error --fail-with-body --max-time 15 --config - --request POST \
    "$serveur/api/v1/salons/${ONDCORD_SALON:-1}/vocal") || { echo "Refusé : $reponse" >&2; exit 1; }
unset code
champ() { python3 -c 'import json, sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1" <<<"$reponse"; }
LIVEKIT_URL=$(champ url); LIVEKIT_JETON=$(champ jeton)
# Chaque prototype a son nom de variable.
export LIVEKIT_URL LIVEKIT_JETON LIVEKIT_TOKEN="$LIVEKIT_JETON" ONDCORD_JETON="$LIVEKIT_JETON"
commande=()
for mot in "$@"; do
  if [[ "$mot" == ADRESSE ]]; then mot="$LIVEKIT_URL"; fi
  commande+=("$mot")
done
exec "${commande[@]}"
