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

## 1. Choisir une adresse

**Sans nom de domaine : DuckDNS, gratuit.** Connecte-toi sur duckdns.org, crée un nom, garde la page ouverte : elle montre le jeton (`token`). Il faudra ouvrir 80 et 443 sur la box.

**Avec un domaine déjà géré par Cloudflare.** Dans Zero Trust, crée un tunnel de type « Cloudflared ». Garde seulement le jeton (la longue suite après `--token`), n'exécute pas la commande proposée. Ajoute deux noms publics au tunnel :

| Nom | Chemin | Service |
|---|---|---|
| `ondcord.ton-domaine.fr` | vide | `http://127.0.0.1:8080` |
| `voix.ton-domaine.fr` | `^/rtc` | `http://127.0.0.1:7880` |

Le chemin `^/rtc` laisse fermée l'API d'administration de LiveKit. Reste sur un seul niveau de sous-domaine : le certificat gratuit ne couvre pas `voix.ondcord.ton-domaine.fr`.

## 2. Copier le paquet sur le NAS

**PC**. Le paquet `essais/ondcord-nas.tar.gz` se refait avec `./outils/paquet-nas.sh`.

```bash
scp essais/ondcord-nas.tar.gz utilisateur@nas:
```

## 3. Installer

**NAS** :

```bash
tar xzf ondcord-nas.tar.gz
```

```bash
sudo bash ondcord-nas/installer.sh
```

Le script installe Docker s'il manque, pose deux ou trois questions, vérifie que les ports sont libres, crée les secrets, démarre tout, puis affiche **l'adresse et le code d'accès** à taper dans le logiciel. Le relancer ne perd rien : il garde les réponses et les secrets.

Pour changer d'adresse : supprimer `/opt/ondcord/.env`, puis relancer. Le code d'accès change aussi.

## 4. Régler la box

1. Bail DHCP fixe pour le NAS, pour que son adresse locale ne change pas.
2. Ces redirections vers le NAS :

| Port externe | Port interne | Protocole |
|---|---|---|
| 7881 | 7881 | TCP |
| 7882 | 7882 | UDP |
| 80 | 80 | TCP, avec DuckDNS seulement |
| 443 | 443 | TCP, avec DuckDNS seulement |

Ne redirige jamais 7880 ni 8080.

Si le NAS a un pare-feu `ufw` actif : `sudo ufw allow 7881/tcp && sudo ufw allow 7882/udp`.

## 5. Contrôler

**NAS**, dans `/opt/ondcord` :

```bash
sudo ./diagnostic.sh IPV4_DE_LA_BOX
```

**Vérification :** aucune ligne `[PROBLEME]`. Puis `https://ADRESSE/sante`, ouvert en 4G sur un téléphone, affiche `ok`.

En cas d'échec : `sudo docker compose logs --tail 50`.

- `could not resolve external IP` : le NAS n'a pas Internet. LiveKit réessaie seul.
- Caddy ne reçoit pas de certificat : 80 et 443 ne sont pas redirigés, ou le nom ne pointe pas vers la box.

## 6. Tester la voix

Ouvre `https://ADRESSE/`, tape le code et lance le test. Fais-le dans cet ordre :

1. **En 4G/5G, Wi-Fi coupé.** Attendu : `UDP : passe`, vers l'adresse publique, et `TCP de secours : passe`.
2. **À la maison, sur le PC.** Attendu : `UDP : passe`, vers l'adresse **locale** du NAS.
3. **Chez un ami**, si possible sous Windows.

| Résultat | Sens |
|---|---|
| UDP passe | Tout va bien. |
| UDP bloqué, TCP passe, en 4G | Redirection 7882/udp absente, ou en TCP par erreur. |
| UDP passe, TCP ne passe pas | Redirection 7881/tcp absente. |
| Rien ne passe en 4G, tout passe à la maison | Redirections absentes, ou CGNAT. |
| Rien ne passe à la maison | Voir l'étape 7. |

`sudo ./diagnostic.sh IPV4_DE_LA_BOX` montre aussi les dernières connexions vues par LiveKit, avec `udp` ou `tcp`.

## 7. Si la maison ne passe pas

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

## 8. Après le test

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
