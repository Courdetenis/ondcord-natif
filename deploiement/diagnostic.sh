#!/usr/bin/env bash
# A lancer sur le NAS, dans le dossier d'installation.
# usage : ./diagnostic.sh <IPv4 publique affichee par la box>
set -uo pipefail
cd "$(dirname "$0")" || exit 1
box="${1:-}"
if [[ ! $box =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]]; then
  echo "usage : ./diagnostic.sh <IPv4 publique affichee par la box>" >&2
  exit 2
fi

probleme=0
bon() { echo "[ok]       $*"; }
mauvais() { echo "[PROBLEME] $*"; probleme=1; }

echo "--- Adresse publique"
internet=$(curl -4 -fsS --max-time 10 https://www.cloudflare.com/cdn-cgi/trace | sed -n 's/^ip=//p')
if [[ -z $internet ]]; then
  mauvais "pas de reponse d'Internet en IPv4"
elif [[ $box =~ ^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.|100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.) ]]; then
  mauvais "$box est une adresse privee ou partagee (CGNAT) : aucun port ne peut s'ouvrir."
  echo "           Demander une IPv4 publique a l'operateur."
elif [[ $box != "$internet" ]]; then
  mauvais "la box affiche $box, Internet voit $internet : CGNAT ou VPN."
else
  bon "la box et Internet donnent la meme adresse"
fi

echo "--- Services"
if [[ $(curl -fsS --max-time 5 http://127.0.0.1:8080/sante) == ok ]]; then
  bon "serveur OndCord"
else
  mauvais "serveur OndCord : docker compose logs ondcord"
fi
if [[ $(curl -fsS --max-time 5 http://127.0.0.1:7880/) == OK ]]; then
  bon "LiveKit"
else
  mauvais "LiveKit : docker compose logs livekit"
fi
ecoutes=$(ss -Hlntu)
for port in tcp:7881 udp:7882; do
  if grep -qE "^${port%:*} .*:${port#*:} " <<<"$ecoutes"; then
    bon "LiveKit ecoute sur ${port#*:}/${port%:*}"
  else
    mauvais "personne n'ecoute sur ${port#*:}/${port%:*}"
  fi
done
if grep -E ':(7880|8080) ' <<<"$ecoutes" | grep -qvE '127\.0\.0\.1:(7880|8080) '; then
  mauvais "7880 ou 8080 ecoute ailleurs que sur 127.0.0.1"
else
  bon "7880 et 8080 restent sur 127.0.0.1"
fi

echo "--- Sauvegarde"
derniere=$(find donnees/sauvegardes -mindepth 1 -maxdepth 1 -type d -name '2*' -mtime -2 2>/dev/null | sort | tail -1)
if [[ -n $derniere ]]; then
  bon "derniere : ${derniere##*/} (UTC)"
else
  mauvais "aucune depuis deux jours : sudo docker compose exec ondcord /ondcord-serveur sauvegarder"
fi

echo "--- Adresses annoncees par LiveKit (publique/locale)"
# Le Compose de Debian 13 ajoute un code d'effacement devant chaque ligne.
journal=$(docker compose logs --no-log-prefix livekit 2>/dev/null | sed 's/\x1b\[2K//')
annonce=$(grep -oE 'using external IPs.*|using explicit node IP.*|no external IPs found.*' <<<"$journal" | tail -1)
echo "${annonce:-rien dans le journal}"
if [[ -n $internet && $annonce != *"$internet"* ]]; then
  mauvais "l'adresse publique a change : docker compose restart livekit"
fi

echo "--- Dernieres connexions vocales (heure UTC, protocole)"
grep 'participant active' <<<"$journal" | tail -5 \
  | sed -E 's/^([^[:space:]]+).*"connectionType": "([^"]+)".*/\1  \2/' | grep . || echo "aucune"

exit $probleme
