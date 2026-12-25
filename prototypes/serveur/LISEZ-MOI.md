# Prototype serveur : installation sur le NAS

But : savoir si la voix passe, de l'extérieur et de la maison. Durée : le temps de régler la box et le nom de domaine.

Les commandes notées **PC** se lancent à la racine du dépôt, sur ton ordinateur. Celles notées **NAS** se lancent sur le NAS Debian 13. Remplace `utilisateur@nas` par ton accès SSH.

## 0. Avant tout : l'adresse de la box

1. Dans l'interface de la box, note l'**IPv4 publique** (ou « IPv4 WAN »).
2. **NAS** :

```bash
curl -4 https://www.cloudflare.com/cdn-cgi/trace | grep ^ip=
```

**Vérification :** les deux adresses sont identiques.

- Différentes, ou adresse de box en `100.64` à `100.127` : tu es derrière un CGNAT. Aucun port ne s'ouvrira. Demande une IPv4 publique à ton opérateur avant de continuer.
- Chez Free, les adresses peuvent être identiques et l'IPv4 quand même partagée entre abonnés. La box n'accepte alors qu'une plage de ports, sans 7881 ni 7882. Demande l'« IP fixe V4 full-stack » dans ton espace abonné.

## 1. Construire l'image

**PC** :

```bash
docker build --build-arg CARGO_BUILD_JOBS=5 -f prototypes/serveur/Dockerfile -t ondcord-serveur:proto .
docker images ondcord-serveur
```

**Vérification :** une image `ondcord-serveur:proto` de moins de 10 Mo.

## 2. Installer Docker sur le NAS

**NAS** (inutile si `docker compose version` répond déjà) :

```bash
sudo apt update
sudo apt install -y docker.io docker-cli docker-compose curl iproute2 openssl
```

**Vérification :**

```bash
sudo docker compose version
sudo docker run --rm hello-world
```

Agrandis aussi les tampons réseau. Ceux de Debian sont trop petits pour la vidéo, et LiveKit le signale au démarrage :

```bash
printf 'net.core.rmem_max=5000000\nnet.core.wmem_max=5000000\n' | sudo tee /etc/sysctl.d/90-ondcord.conf
sudo sysctl --system
```

**Vérification :** `sysctl net.core.rmem_max` affiche `5000000`.

## 3. Copier l'image et la configuration, sans registre

**NAS** :

```bash
sudo install -d -o "$USER" /opt/ondcord
```

**PC** :

```bash
docker save -o /tmp/ondcord-serveur.tar ondcord-serveur:proto
scp /tmp/ondcord-serveur.tar deploiement/{compose.yaml,compose.prototype.yaml,livekit.yaml,Caddyfile,.env.exemple,diagnostic.sh} utilisateur@nas:/opt/ondcord/
```

**NAS** :

```bash
cd /opt/ondcord
sudo docker load -i ondcord-serveur.tar && rm ondcord-serveur.tar
chmod 644 livekit.yaml Caddyfile
sudo install -d -o 10001 -g 10001 donnees
```

Le `chmod` compte : LiveKit et Caddy tournent sans droits particuliers et doivent pouvoir lire ces fichiers.

**Vérification :** `sudo docker images ondcord-serveur` montre l'image.

## 4. Remplir `.env`

**NAS**, dans `/opt/ondcord` :

```bash
cp .env.exemple .env
chmod 600 .env
sed -i "s/^LIVEKIT_SECRET=.*/LIVEKIT_SECRET=$(openssl rand -hex 32)/; s/^ONDCORD_CODE_ACCES=.*/ONDCORD_CODE_ACCES=$(openssl rand -hex 8)/" .env
nano .env
```

Renseigne `COMPOSE_PROFILES`, `DOMAINE_API` et `DOMAINE_VOIX`. Le jeton du tunnel vient à l'étape 6A. `ONDCORD_CODE_ACCES` est le code à taper dans la page de diagnostic.

**Vérification :** `sudo docker compose config --quiet` n'affiche rien.

## 5. Régler la box

1. Bail DHCP fixe pour le NAS, pour que son adresse locale ne change pas.
2. Deux redirections vers le NAS :

| Port externe | Port interne | Protocole |
|---|---|---|
| 7881 | 7881 | TCP |
| 7882 | 7882 | UDP |

Ne redirige jamais 7880 ni 8080.

Si le NAS a un pare-feu `ufw` actif : `sudo ufw allow 7881/tcp && sudo ufw allow 7882/udp`.

**Vérification :** à l'étape 8, une fois LiveKit démarré.

## 6A. Profil `tunnel` : un domaine déjà géré par Cloudflare

Dans le tableau de bord Cloudflare, Zero Trust, crée un tunnel de type « Cloudflared ». Copie seulement le jeton (la longue suite après `--token`) dans `TUNNEL_TOKEN` du `.env`. N'exécute pas la commande proposée.

Ajoute deux noms publics au tunnel :

| Nom | Chemin | Service |
|---|---|---|
| `ondcord.ton-domaine.fr` | vide | `http://127.0.0.1:8080` |
| `voix.ton-domaine.fr` | `^/rtc` | `http://127.0.0.1:7880` |

Le chemin `^/rtc` laisse fermée l'API d'administration de LiveKit. Reste sur un seul niveau de sous-domaine : le certificat gratuit ne couvre pas `voix.ondcord.ton-domaine.fr`.

## 6B. Profil `caddy` : DuckDNS, sans domaine

1. Sur duckdns.org, crée un nom. `DOMAINE_API=nom.duckdns.org` et `DOMAINE_VOIX=voix.nom.duckdns.org` : DuckDNS répond aussi pour les sous-domaines.
2. Ajoute sur la box les redirections **80/TCP** et **443/TCP** vers le NAS.
3. Si l'adresse de la box peut changer, tiens DuckDNS à jour. Crée `/opt/ondcord/duckdns.conf` avec cette ligne, puis protège-le :

```text
url = "https://www.duckdns.org/update?domains=nom&token=TON_JETON&ip="
```

```bash
chmod 600 /opt/ondcord/duckdns.conf
curl -K /opt/ondcord/duckdns.conf
(crontab -l 2>/dev/null; echo '*/5 * * * * curl -s -o /dev/null -K /opt/ondcord/duckdns.conf') | crontab -
```

**Vérification :** `curl` répond `OK`, et `getent hosts voix.nom.duckdns.org` donne l'adresse de la box.

## 7. Démarrer

**NAS**, dans `/opt/ondcord` :

```bash
sudo docker compose up -d
sudo docker compose ps
```

**Vérification :** après 40 secondes, `ondcord` et `livekit` sont `healthy`, et `tunnel` ou `caddy` est `Up`.

```bash
sudo ./diagnostic.sh IPV4_DE_LA_BOX
curl https://DOMAINE_API/sante
```

**Vérification :** aucune ligne `[PROBLEME]`, puis `ok`.

En cas d'échec : `sudo docker compose logs --tail 50`.

- `ONDCORD_CODE_ACCES est vide` : revoir l'étape 4.
- `could not resolve external IP` : le NAS n'a pas Internet. LiveKit réessaie seul.
- Caddy ne reçoit pas de certificat : 80 et 443 ne sont pas redirigés, ou le nom ne pointe pas vers la box.

## 8. Tester la voix

Ouvre `https://DOMAINE_API/`, tape le code et lance le test. Fais-le dans cet ordre :

1. **En 4G/5G, Wi-Fi coupé.** Attendu : `UDP : passe`, vers l'adresse publique, et `TCP de secours : passe`.
2. **À la maison, sur le PC.** Attendu : `UDP : passe`, vers l'adresse **locale** du NAS.
3. **Chez un ami**, si possible sous Windows.

| Résultat | Sens |
|---|---|
| UDP passe | Tout va bien. |
| UDP bloqué, TCP passe, en 4G | Redirection 7882/udp absente, ou en TCP par erreur. |
| UDP passe, TCP ne passe pas | Redirection 7881/tcp absente. |
| Rien ne passe en 4G, tout passe à la maison | Redirections absentes, ou CGNAT. |
| Rien ne passe à la maison | Voir l'étape 9. |

`sudo ./diagnostic.sh IPV4_DE_LA_BOX` montre aussi les dernières connexions vues par LiveKit, avec `udp` ou `tcp`.

## 9. Si la maison ne passe pas

Dans l'ordre :

1. `advertise_internal_ip: true` : déjà réglé. `diagnostic.sh` doit montrer l'adresse publique, une barre, puis l'adresse locale du NAS. Si l'adresse locale est fausse (VPN, seconde carte réseau), remplace dans `livekit.yaml` le bloc `ips` par `ips: { includes: ["192.168.1.0/24"] }`, avec ton réseau.
2. Vérifie que le PC et le NAS sont sur le même réseau : un Wi-Fi « invité » les sépare.
3. Si STUN donne une mauvaise adresse et que ton IPv4 est fixe : `use_external_ip: false`, `node_ip: IPV4_DE_LA_BOX`, et retire `skip_external_ip_validation`.
4. Active la « boucle NAT » (ou « loopback », « hairpinning ») de la box, si elle existe.

Après chaque changement : `sudo docker compose restart livekit`.

TURN ne sert à rien ici : il passerait par la même adresse publique. Il n'aiderait qu'un ami dont le réseau ne laisse sortir que le port 443.

**Profil `caddy` seulement :** la page elle-même passe par l'adresse publique. Si elle ne s'ouvre pas à la maison, ajoute cette ligne sur le PC, dans `/etc/hosts` (Linux) ou `C:\Windows\System32\drivers\etc\hosts` (Windows, éditeur lancé en administrateur). Le certificat reste valable. Retire-la sur un portable qui sort de la maison.

```text
192.168.1.10 nom.duckdns.org voix.nom.duckdns.org
```

## 10. Après le test

- L'adresse de la box a changé : `sudo docker compose restart livekit`. LiveKit ne la lit qu'au démarrage.
- Redémarre le NAS une fois : `sudo docker compose ps` doit tout montrer `Up` sans rien faire.
- Arrêter : `sudo docker compose down`. Tout effacer : ajoute `--volumes`, puis supprime `/opt/ondcord` et les redirections de la box.

## Pour les développeurs

```bash
./outils/compiler.sh test -p proto-serveur
```

L'essai de la box rejoue, dans un conteneur sans réseau, une box avec et sans boucle NAT, un ami dehors, un PC à la maison, un UDP bloqué et des ports fermés :

```bash
docker build -f prototypes/serveur/essai-box/Dockerfile -t ondcord-essai-box .
docker run --rm --network none --privileged ondcord-essai-box
```
