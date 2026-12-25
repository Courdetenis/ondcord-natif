#!/usr/bin/env bash
# Rejoue une box, un NAS, un PC à la maison et un ami dehors, dans des réseaux isolés à l'intérieur
# d'un seul conteneur sans accès à Internet. Le vrai LiveKit et le prototype tournent sur le « NAS »,
# la page de diagnostic s'ouvre dans Chromium sur les deux autres.
#   echo : la box renvoie (oui) ou non vers la maison le trafic destiné à sa propre IP publique
set -euo pipefail
cd /tmp
# Secrets jetables : ils ne sortent pas du conteneur.
export LIVEKIT_SECRET=secret-jetable-secret-jetable-secret LIVEKIT_CLE=ondcord
export LIVEKIT_KEYS="$LIVEKIT_CLE: $LIVEKIT_SECRET"
export ONDCORD_CODE_ACCES=code-jetable-code ONDCORD_ECOUTE=0.0.0.0:8080
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=cdn.jsdelivr.net \
  -keyout site.key -out site.crt 2>/dev/null

for r in internet box nas maison boxami ami; do
  ip netns add $r
  ip -n $r link set lo up
done
ip -n internet link add fai type bridge
ip -n internet link set fai up
ip -n internet addr add 203.0.113.2/24 dev fai
ip -n box link add lan type bridge
ip -n box link set lan up
ip -n box addr add 192.168.1.1/24 dev lan
cable() { # reseau interface adresse reseau_du_pont pont
  ip link add "$2" netns "$1" type veth peer name "v-$1" netns "$4"
  ip -n "$1" addr add "$3" dev "$2"
  ip -n "$1" link set "$2" up
  ip -n "$4" link set "v-$1" master "$5" up
}
cable box wan 203.0.113.1/24 internet fai
cable boxami wan 203.0.113.50/24 internet fai
cable nas eth0 192.168.1.10/24 box lan
cable maison eth0 192.168.1.20/24 box lan
ip link add eth0 netns ami type veth peer name lan netns boxami
ip -n ami addr add 10.0.0.20/24 dev eth0
ip -n ami link set eth0 up
ip -n boxami addr add 10.0.0.1/24 dev lan
ip -n boxami link set lan up
ip -n nas route add default via 192.168.1.1
ip -n maison route add default via 192.168.1.1
ip -n ami route add default via 10.0.0.1

dans() { ip netns exec "$@"; }
# Les ponts de Docker existent aussi sur le vrai NAS, et LiveKit les voit en réseau « host ».
for pont in docker0:172.17.0.1/16 br-compose:172.18.0.1/16; do
  ip -n nas link add "${pont%%:*}" type dummy
  ip -n nas addr add "${pont#*:}" dev "${pont%%:*}"
  ip -n nas link set "${pont%%:*}" up
done
dans nas iptables -t nat -A POSTROUTING -s 172.16.0.0/12 -o eth0 -j MASQUERADE
for r in box boxami; do dans $r sysctl -qw net.ipv4.ip_forward=1; done
dans boxami iptables -t nat -A POSTROUTING -o wan -j MASQUERADE --random-fully
# Pare-feu par défaut d'un PC : rien n'entre sans que le PC ait parlé le premier.
dans maison iptables -A INPUT ! -i lo -m conntrack ! --ctstate ESTABLISHED,RELATED -j DROP
ip netns exec internet python3 /essai/internet.py &
internet=$!
until dans boxami curl -ksfo /dev/null https://203.0.113.2/; do sleep 0.2; done

regler_box() { # echo ports
  dans box iptables -F
  dans box iptables -t nat -F
  dans box iptables -t nat -A POSTROUTING -o wan -j MASQUERADE --random-fully
  dans box iptables -A INPUT -j DROP
  # La box refuse ce qui arrive d'Internet sans redirection.
  dans box iptables -A FORWARD -i wan -m conntrack --ctstate ESTABLISHED,RELATED,DNAT -j ACCEPT
  dans box iptables -A FORWARD -i wan -j DROP
  # 7880 et 8080 tiennent ici le rôle du tunnel : la signalisation passe toujours.
  dans box iptables -t nat -A PREROUTING -i wan -p tcp -m multiport --dports 7880,8080 \
    -j DNAT --to 192.168.1.10
  local entree=(-i wan)
  if [[ $1 == oui ]]; then
    entree=(-d 203.0.113.1)
    dans box iptables -t nat -A POSTROUTING -s 192.168.1.0/24 -o lan -j MASQUERADE
  fi
  [[ $2 == ouverts ]] || return 0
  dans box iptables -t nat -A PREROUTING "${entree[@]}" -p tcp --dport 7881 -j DNAT --to 192.168.1.10
  dans box iptables -t nat -A PREROUTING "${entree[@]}" -p udp --dport 7882 -j DNAT --to 192.168.1.10
}

essayer() { # titre client adresse_du_nas
  echo "  -- $1"
  LIVEKIT_URL_PUBLIQUE="ws://$3:7880" ip netns exec nas ondcord-serveur >>proto.log 2>&1 &
  local proto=$!
  until dans nas ondcord-serveur sante 2>/dev/null; do sleep 0.2; done
  dans "$2" timeout 150 python3 /essai/navigateur.py "http://$3:8080/" 2>&1 | sed 's/^/     /' || true
  kill $proto
  wait $proto 2>/dev/null || true
}

serie() { # titre fichier_config
  # Seuls changements : signalisation joignable, STUN de l'essai.
  sed 's/^bind_addresses:.*/bind_addresses: ["0.0.0.0"]/
       s/^rtc:/rtc:\n  stun_servers: ["203.0.113.2:3478"]/' "$2" >livekit.yaml
  for renvoi in non oui; do
    regler_box $renvoi ouverts
    local debut=$SECONDS
    ip netns exec nas livekit-server --config livekit.yaml >livekit.log 2>&1 &
    local serveur=$!
    until dans nas curl -fs http://127.0.0.1:7880/ >/dev/null; do sleep 0.2; done
    echo "== $1, box avec echo : $renvoi, LiveKit pret en $((SECONDS - debut)) s"
    grep -oE 'using external IPs.*|no external IPs found.*' livekit.log || true
    essayer "ami dehors" ami 203.0.113.1
    essayer "PC a la maison" maison 192.168.1.10
    if [[ $1 == deploiement && $renvoi == non ]]; then
      dans ami iptables -A OUTPUT -p udp -j DROP
      essayer "ami, UDP bloque chez lui" ami 203.0.113.1
      dans ami iptables -F
      regler_box non fermes
      essayer "ami, ports de la box fermes" ami 203.0.113.1
    fi
    kill $serveur
    wait $serveur 2>/dev/null || true
  done
}

# La configuration de départ : l'adresse publique seulement.
grep -vE 'advertise_internal_ip|skip_external|^  ips:|excludes:' /essai/livekit.yaml >depart.yaml
serie depart depart.yaml
serie deploiement /essai/livekit.yaml
kill $internet
echo "== webhooks recus par le prototype"
grep -oE 'webhook.*|genre="[a-z_]*"' proto.log | sort | uniq -c || true
