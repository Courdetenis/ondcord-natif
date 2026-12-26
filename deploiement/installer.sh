#!/usr/bin/env bash
# Installe ou met à jour le serveur OndCord sur le NAS Debian 13.
# usage : sudo bash installer.sh        (dans le dossier décompressé)
# Peut se relancer sans risque : les réponses et les secrets déjà choisis sont gardés.
set -euo pipefail
umask 077
source_="$(cd "$(dirname "$0")" && pwd)"
cible=/opt/ondcord

dire() { printf '\n== %s\n' "$*"; }
arret() { printf '\nARRÊT : %s\n' "$*" >&2; exit 1; }
# demander VARIABLE "question" "expression régulière" [cache]
demander() {
  local reponse
  while true; do
    if [[ ${4:-} == cache ]]; then read -rsp "$2 : " reponse; echo; else read -rp "$2 : " reponse; fi
    if [[ $reponse =~ ^$3$ ]]; then printf -v "$1" %s "$reponse"; return; fi
    echo "  Réponse non valide, recommence."
  done
}
lire_env() { [[ -f $cible/.env ]] && sed -n "s/^$1=//p" "$cible/.env" | tail -1 || true; }

[[ $EUID == 0 ]] || arret "lance : sudo bash installer.sh"
[[ $(uname -m) == x86_64 ]] || arret "ce serveur est prévu pour un processeur Intel ou AMD 64 bits"
[[ -f $source_/image.tar.gz ]] || arret "image.tar.gz manque : décompresse tout le dossier"

dire "Outils"
manque=()
docker compose version >/dev/null 2>&1 || manque+=(docker.io docker-cli docker-compose)
command -v curl >/dev/null || manque+=(curl ca-certificates)
command -v ss >/dev/null || manque+=(iproute2)
command -v openssl >/dev/null || manque+=(openssl)
[[ -d /etc/cron.d ]] || manque+=(cron)
if ((${#manque[@]})); then
  echo "À installer : ${manque[*]}"
  apt-get update -q
  apt-get install -y -q "${manque[@]}"
fi
docker info >/dev/null 2>&1 || arret "Docker ne tourne pas : systemctl status docker"

dire "Adresse du serveur"
profil=$(lire_env COMPOSE_PROFILES)
api=$(lire_env DOMAINE_API) voix=$(lire_env DOMAINE_VOIX)
tunnel=$(lire_env TUNNEL_TOKEN)
if [[ -z $profil || -z $api ]]; then
  echo "1. DuckDNS : gratuit, sans nom de domaine. Il faut ouvrir 80 et 443 sur la box."
  echo "2. Cloudflare : si tu as déjà un nom de domaine chez eux."
  demander choix "Ton choix (1 ou 2)" '[12]'
  if [[ $choix == 1 ]]; then
    profil=caddy
    demander nom "Nom créé sur duckdns.org, sans « .duckdns.org »" '[a-z0-9-]+'
    demander jeton "Jeton DuckDNS (il ne s'affiche pas)" '[a-f0-9-]{36}' cache
    api=$nom.duckdns.org voix=voix.$nom.duckdns.org
  else
    profil=tunnel
    demander api "Adresse du serveur, par exemple ondcord.mondomaine.fr" '[a-z0-9-]+(\.[a-z0-9-]+)+'
    demander voix "Adresse de la voix, par exemple voix.mondomaine.fr" '[a-z0-9-]+(\.[a-z0-9-]+)+'
    demander tunnel "Jeton du tunnel (il ne s'affiche pas)" '[A-Za-z0-9+/=_-]{40,}' cache
  fi
fi
echo "Serveur : https://$api"

dire "Ports"
if [[ -z $(docker ps -q --filter label=com.docker.compose.project=ondcord) ]]; then
  ports=(7880 7881 7882 8080)
  if [[ $profil == caddy ]]; then ports+=(80 443); fi
  for port in "${ports[@]}"; do
    if ss -Hlntu | awk '{print $5}' | grep -qE ":$port$"; then
      ss -Hlntup | grep -E ":$port " >&2 || true
      arret "le port $port est déjà pris par le programme ci-dessus. Si c'est 80 ou 443, change le port de l'interface du NAS, ou choisis Cloudflare."
    fi
  done
fi
echo "Libres ou déjà à OndCord."

dire "Fichiers"
install -d -m 755 "$cible"
if [[ $source_ != "$cible" ]]; then
  install -m 644 "$source_"/{compose.yaml,compose.prototype.yaml,livekit.yaml,Caddyfile} "$cible/"
  install -m 755 "$source_/diagnostic.sh" "$cible/"
fi
install -d -o 10001 -g 10001 -m 700 "$cible/donnees"
secret=$(lire_env LIVEKIT_SECRET) code=$(lire_env ONDCORD_CODE_ACCES)
cat >"$cible/.env" <<FIN
COMPOSE_FILE=compose.yaml:compose.prototype.yaml
COMPOSE_PROFILES=$profil
ONDCORD_IMAGE=ondcord-serveur:proto
DOMAINE_API=$api
DOMAINE_VOIX=$voix
LIVEKIT_SECRET=${secret:-$(openssl rand -hex 32)}
ONDCORD_CODE_ACCES=${code:-$(openssl rand -hex 8)}
TUNNEL_TOKEN=$tunnel
FIN
# Tampons réseau : ceux de Debian sont trop petits pour la vidéo.
printf 'net.core.rmem_max=5000000\nnet.core.wmem_max=5000000\n' >/etc/sysctl.d/90-ondcord.conf
chmod 644 /etc/sysctl.d/90-ondcord.conf
sysctl -q -p /etc/sysctl.d/90-ondcord.conf || echo "Tampons réseau non réglés : la vidéo peut saccader."

if [[ -n ${jeton:-} ]]; then
  printf 'url = "https://www.duckdns.org/update?domains=%s&token=%s&ip="\n' "$nom" "$jeton" >"$cible/duckdns.conf"
fi
if [[ -f $cible/duckdns.conf ]]; then
  [[ $(curl -sS --max-time 20 -K "$cible/duckdns.conf") == OK ]] || {
    rm "$cible/duckdns.conf" "$cible/.env"
    arret "DuckDNS refuse ce nom ou ce jeton. Relance le script."
  }
  echo "*/5 * * * * root curl -s -o /dev/null -K $cible/duckdns.conf" >/etc/cron.d/ondcord-duckdns
  chmod 644 /etc/cron.d/ondcord-duckdns
fi

dire "Démarrage"
gzip -dc "$source_/image.tar.gz" | docker load
cd "$cible"
docker compose up -d
for _ in {1..60}; do
  if [[ $(curl -fsS --max-time 3 http://127.0.0.1:8080/sante 2>/dev/null) == ok &&
        $(curl -fsS --max-time 3 http://127.0.0.1:7880/ 2>/dev/null) == OK ]]; then pret=1; break; fi
  sleep 1
done
[[ -n ${pret:-} ]] || { docker compose logs --tail 20; arret "les services ne répondent pas, voir ci-dessus"; }
locale=$(ip -4 route get 1.1.1.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p')

cat <<FIN

== Installé

Sur la box, redirige vers ${locale:-le NAS} :
   7881 en TCP
   7882 en UDP
FIN
if [[ $profil == caddy ]]; then printf '   80 en TCP\n   443 en TCP\n'; fi
cat <<FIN

Dans le logiciel :
   Adresse       $api
   Code d'accès  $(lire_env ONDCORD_CODE_ACCES)

Une fois la box réglée, contrôle avec l'adresse IPv4 publique de la box :
   cd $cible && sudo ./diagnostic.sh ADRESSE_IPV4
FIN
