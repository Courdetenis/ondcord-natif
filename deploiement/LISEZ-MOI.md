# Serveur OndCord : installation sur le NAS

Les commandes notées **PC** se lancent à la racine du dépôt, sur ton ordinateur. Celles notées **NAS** se lancent sur le NAS Debian 13. Remplace `utilisateur@nas` par ton accès SSH.

## Tu as déjà le prototype : la mise à jour

L'adresse, le certificat, les réglages de la box et les secrets restent. Rien à refaire sur la box.

**PC** :

```bash
./outils/paquet-nas.sh
```

```bash
scp essais/ondcord-nas.tar.gz utilisateur@nas:
```

**NAS** :

```bash
tar xzf ondcord-nas.tar.gz
```

```bash
sudo bash ondcord-nas/installer.sh
```

Le script te demande une clé KLIPY pour les GIF (Entrée pour passer), puis ton pseudo et ton mot de passe s'il n'y a pas encore de compte. Il affiche ensuite ce qu'il faut taper dans OndCord.

**Vérification :** `https://TON-ADRESSE/sante` affiche `ok`, puis passe à « Première connexion ».

Les prochaines mises à jour se font avec les mêmes commandes. Le script sauvegarde la base avant de changer quoi que ce soit.

Si tu as modifié `livekit.yaml` ou `Caddyfile`, le script garde ta version et pose la nouvelle à côté, en `.nouveau`. Il le dit à la fin : compare les deux, reprends ce qui t'intéresse. `compose.yaml`, lui, est toujours remplacé, et ta version reste en `.ancien-…`. Pour qu'un changement y survive, mets-le dans un fichier à part et ajoute ce fichier à `COMPOSE_FILE` dans `.env` : `COMPOSE_FILE=compose.yaml:perso.yaml`.

## Passer à la V8 (Alpha 0.6)

L'Alpha 0.5 ne se connecte plus au serveur V8, et l'Alpha 0.6 ne se connecte pas à l'ancien. Fais donc les deux à la suite : publie l'application, puis mets le NAS à jour. Tes amis restés en 0.5 voient « Installe la dernière » ; sur la page de connexion, le message donne l'adresse du téléchargement.

Les comptes, serveurs, messages et sons restent. Chaque ancien bonhomme est converti au premier démarrage, et l'application propose de le refaire.

**1. Note l'image actuelle.** Elle sert au retour en arrière. **NAS :**

```bash
sudo grep ONDCORD_IMAGE /opt/ondcord/.env
```

**2. Prépare et copie le paquet. PC**, dans Git Bash sous Windows, avec Docker Desktop ouvert :

```bash
./outils/paquet-nas.sh
```

```bash
scp essais/ondcord-nas.tar.gz utilisateur@nas:
```

**Vérification :** la première commande finit par « Prêt ».

**3. Sauvegarde, juste avant d'installer.** Ce qui est écrit après elle serait perdu en cas de retour en arrière. **NAS :**

```bash
cd /opt/ondcord && sudo docker compose exec ondcord /ondcord-serveur sauvegarder
```

**Vérification :** « Sauvegarde 2026-12-31-101500 prête. » Note ce nom.

Le NAS efface ses sauvegardes après 14 jours : passé ce délai, le retour en arrière n'est possible qu'avec une copie ailleurs. Fais-la maintenant, avec le nom noté. **PC :**

```bash
ssh -t utilisateur@nas 'sudo tar czf ondcord-avant-v8.tar.gz -C /opt/ondcord/donnees sauvegardes/2026-12-31-101500 && sudo chown $USER ondcord-avant-v8.tar.gz'
```

```bash
scp utilisateur@nas:ondcord-avant-v8.tar.gz .
```

**Vérification :** `ondcord-avant-v8.tar.gz` est sur ton PC. Il contient les messages : garde-le pour toi.

**4. Installe. NAS :**

```bash
cd ~ && tar xzf ondcord-nas.tar.gz && sudo bash ondcord-nas/installer.sh
```

**Vérification :** « Installé », puis cette commande montre `protocole=3` :

```bash
cd /opt/ondcord && sudo docker compose logs ondcord | grep "serveur prêt"
```

Ouvre l'Alpha 0.6 : tes serveurs, tes messages et tes sons sont là.

### Revenir à l'ancienne version

L'ancien serveur ne sait pas lire la base V8 : il faut remettre l'ancienne image **et** la sauvegarde. Ce qui a été écrit depuis la mise à jour disparaît, chacun se reconnecte, et l'application doit revenir à l'Alpha 0.5.

Plus de 14 jours après, remets d'abord la copie gardée sur ton PC, et enchaîne sans attendre la nuit : la sauvegarde de 4 h 15 l'effacerait de nouveau. **PC**, puis **NAS** :

```bash
scp ondcord-avant-v8.tar.gz utilisateur@nas:
```

```bash
sudo tar xzf ~/ondcord-avant-v8.tar.gz -C /opt/ondcord/donnees && sudo chown -R 10001:10001 /opt/ondcord/donnees/sauvegardes
```

**NAS**, avec l'image notée à l'étape 1 et la sauvegarde de l'étape 3 :

```bash
cd /opt/ondcord && sudo docker compose stop ondcord
```

```bash
sudo sed -i 's/^ONDCORD_IMAGE=.*/ONDCORD_IMAGE=ondcord-serveur:ANCIENNE/' .env
```

```bash
sudo docker compose run --rm --no-deps ondcord restaurer 2026-12-31-101500
```

```bash
sudo docker compose up -d
```

**Vérification :** la commande `restaurer` dit « Sauvegarde … restaurée », et `sudo docker compose ps` montre `ondcord` en `healthy` après une minute. La base V8 reste dans `donnees/avant-restauration-…`.

# Première installation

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

Le script installe Docker s'il manque, pose quelques questions (Entrée pour passer celle des GIF), vérifie que les ports sont libres, crée les secrets, démarre tout, puis te demande un pseudo et un mot de passe.

**Vérification :** il finit par « Installé », avec l'adresse et le pseudo à taper dans OndCord. S'il écrit « ARRÊT », corrige ce qu'il dit et relance-le : il garde tout ce qui est déjà fait.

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

## 6. Première connexion

Dans OndCord, sur ton PC :

1. Tape l'adresse, ton pseudo et ton mot de passe.
2. Crée ton serveur. Il contient déjà un salon écrit et un salon vocal.
3. Entre dans le salon vocal.
4. Dans « Inviter », copie le code et envoie-le à un ami avec l'adresse. Il s'en sert pour créer son compte.

**Vérification :** ton ami apparaît dans la liste, vous voyez vos messages et vous vous entendez, lui depuis chez lui.

| Résultat | Sens |
|---|---|
| Ça marche en 4G et à la maison | Tout va bien. |
| Messages oui, voix non, en 4G | Redirections 7881/tcp ou 7882/udp absentes. |
| Messages oui, voix non, à la maison | Voir l'étape 7. |
| Rien ne répond | Refais l'étape 5. |

`sudo ./diagnostic.sh IPV4_DE_LA_BOX` montre aussi les dernières connexions vues par LiveKit, avec `udp` ou `tcp`.

## 7. Si la maison ne passe pas

Dans l'ordre :

1. `advertise_internal_ip: true` : déjà réglé. `diagnostic.sh` doit montrer l'adresse publique, une barre, puis l'adresse locale du NAS. Si l'adresse locale est fausse (VPN, seconde carte réseau), remplace dans `livekit.yaml` le bloc `ips` par `ips: { includes: ["192.168.1.0/24"] }`, avec ton réseau.
2. Vérifie que le PC et le NAS sont sur le même réseau : un Wi-Fi « invité » les sépare.
3. Si STUN donne une mauvaise adresse et que ton IPv4 est fixe : `use_external_ip: false`, `node_ip: IPV4_DE_LA_BOX`, et retire `skip_external_ip_validation`.
4. Active la « boucle NAT » (ou « loopback », « hairpinning ») de la box, si elle existe.

Après chaque changement : `sudo docker compose restart livekit`.

TURN ne sert à rien ici : il passerait par la même adresse publique. Il n'aiderait qu'un ami dont le réseau ne laisse sortir que le port 443.

**Profil `caddy` seulement :** l'application passe par l'adresse publique. Si elle ne se connecte pas à la maison, ajoute cette ligne sur le PC, dans `/etc/hosts` (Linux) ou `C:\Windows\System32\drivers\etc\hosts` (Windows, éditeur lancé en administrateur). Le certificat reste valable. Retire-la sur un portable qui sort de la maison.

```text
192.168.1.10 nom.duckdns.org voix.nom.duckdns.org
```

# Au quotidien

Toutes ces commandes se lancent sur le **NAS**, dans `/opt/ondcord` :

```bash
cd /opt/ondcord
```

## Quelqu'un a oublié son mot de passe

Remplace `pseudo`, tape le nouveau mot de passe, puis Entrée. Il s'affiche à l'écran.

```bash
sudo docker compose exec -T ondcord /ondcord-serveur motdepasse reinitialiser pseudo
```

**Vérification :** « Mot de passe changé ». La personne est déconnectée partout.

## Créer une invitation sans l'application

```bash
sudo docker compose exec ondcord /ondcord-serveur invitation creer --utilisations 1 --jours 7
```

**Vérification :** la commande affiche un code comme `ABCD-EFGH-JKLM`.

## Sauvegardes

Chaque nuit à 4 h 15, le NAS range une sauvegarde dans `/opt/ondcord/donnees/sauvegardes`. Il garde 14 jours. Pour en faire une tout de suite :

```bash
sudo docker compose exec ondcord /ondcord-serveur sauvegarder
```

**Vérification :** « Sauvegarde 2026-12-27-041500 prête. » L'heure est en UTC.

Ces sauvegardes sont sur le même disque que les données : une panne du disque emporte les deux. De temps en temps, copie-les ailleurs. **PC** :

```bash
ssh -t utilisateur@nas 'sudo tar czf ondcord-sauvegarde.tar.gz -C /opt/ondcord .env -C donnees sauvegardes && sudo chown $USER ondcord-sauvegarde.tar.gz'
```

```bash
scp utilisateur@nas:ondcord-sauvegarde.tar.gz .
```

Ce fichier contient les messages et les secrets : garde-le pour toi.

## Revenir à une sauvegarde

Tout ce qui a été écrit après la sauvegarde disparaît de l'application, et chacun doit se reconnecter.

```bash
sudo ls donnees/sauvegardes
```

```bash
sudo docker compose stop ondcord
```

Avec le nom choisi dans la liste :

```bash
sudo docker compose run --rm ondcord restaurer 2026-12-27-041500
```

```bash
sudo docker compose start ondcord
```

**Vérification :** `sudo ./diagnostic.sh IPV4_DE_LA_BOX` ne montre aucun `[PROBLEME]`, et tu retrouves tes messages dans OndCord. L'ancienne base reste dans `donnees/avant-restauration-…` : supprime ce dossier quand tout va bien.

Sur un NAS neuf : installe d'abord, puis remets les sauvegardes copiées avant de suivre les étapes ci-dessus.

```bash
sudo tar xzf ~/ondcord-sauvegarde.tar.gz -C donnees sauvegardes && sudo chown -R 10001:10001 donnees/sauvegardes
```

## Inscription par courriel

Facultatif. Avec un courriel réglé, tes amis s'inscrivent sans code : un pseudo, un mot de passe et leur adresse, puis un code à 6 chiffres reçu par courriel. Sans, rien ne change : il faut une invitation pour créer un compte.

Les comptes déjà créés sans adresse continuent de se connecter.

**1. Prépare un mot de passe d'application Gmail.** Une adresse Gmail faite pour OndCord est préférable à la tienne : son nom s'affiche dans les courriels.

1. Sur myaccount.google.com, « Sécurité », active la « Validation en deux étapes ». Google l'exige.
2. Ouvre myaccount.google.com/apppasswords, écris `OndCord`, puis « Créer ».
3. Google montre 16 lettres, une seule fois. C'est ce mot de passe qu'il faut, pas celui du compte.

**2. Remplis les réglages. NAS :**

```bash
sudo nano /opt/ondcord/.env
```

Ajoute à la fin, avec ton adresse et tes 16 lettres sans espaces :

```text
SMTP_HOTE=smtp.gmail.com
SMTP_UTILISATEUR=ton.adresse@gmail.com
SMTP_MOT_DE_PASSE=abcdefghijklmnop
```

Un autre fournisseur marche aussi. Ajoute `SMTP_PORT=587` s'il demande STARTTLS, et `SMTP_EXPEDITEUR=adresse@…` si l'adresse d'envoi n'est pas l'utilisateur. Un mot de passe qui contient `$`, `#` ou une espace se met entre apostrophes.

**3. Relance :**

```bash
cd /opt/ondcord && sudo docker compose up -d
```

**Vérification :**

```bash
sudo docker compose logs ondcord | grep courriel
```

La dernière ligne doit dire `le compte répond`. Sinon :

| Message | Quoi faire |
|---|---|
| `utilisateur ou mot de passe refusé (535)` | mot de passe d'application mal recopié, ou celui du compte |
| `serveur de courriel injoignable` | `SMTP_HOTE` ou `SMTP_PORT` faux, ou la box bloque ce port |
| `courriel non réglé` | `SMTP_HOTE` est vide |

Crée ensuite un compte d'essai avec une autre adresse à toi : le code arrive en quelques secondes. Regarde aussi les indésirables.

Pour revenir aux invitations obligatoires, efface ces lignes et relance. Le serveur envoie 100 courriels par jour au plus, et 5 par heure à une même adresse.

## Recherche de GIF

Facultative. Sans clé, tout le reste marche : on envoie toujours ses propres GIF comme des fichiers.

**À savoir avant.** Les GIF viennent de KLIPY. Ses règles interdisent de passer par un serveur : chaque OndCord lui parle directement, et ton NAS ne fait que confier la clé.

- KLIPY voit l'adresse IP de chaque ami qui cherche ou affiche un GIF, et le texte cherché. Il ne reçoit ni pseudo ni message.
- Les membres de ton serveur peuvent lire la clé. N'utilise pas une clé qui sert ailleurs.
- La clé de test est prévue pour les essais : 100 demandes par heure, pour tout le monde ensemble. La clé de production se demande dans le « Partner Panel » de KLIPY. Je n'ai pas vérifié si elle est gratuite : regarde avant d'accepter quoi que ce soit.

1. Ouvre klipy.com/developers, crée un compte, puis va dans « Partner Panel », « API Keys », et crée une plateforme. Copie la clé (« app key »).
2. **NAS** : relance l'installation et colle la clé quand il la demande. Elle ne s'affiche pas.

```bash
sudo bash ~/ondcord-nas/installer.sh
```

**Vérification :** dans OndCord, la recherche de GIF affiche des résultats. Sinon, le message affiché dit pourquoi :

- « La recherche de GIF n'est pas activée sur ce serveur » : la clé manque dans `.env`.
- « KLIPY refuse la clé de ce serveur » : la clé est fausse ou retirée.
- « Trop de recherches de GIF pour l'instant » : les 100 demandes de l'heure sont passées.

Les mises à jour gardent la clé. Pour la retirer ou en changer : dans `/opt/ondcord/.env`, vide la ligne `KLIPY_CLE=`, puis relance `installer.sh`. Un OndCord déjà ouvert garde l'ancienne clé jusqu'à sa fermeture ; pour qu'elle ne serve plus à personne, supprime-la aussi chez KLIPY.

## Limites

- 50 comptes, et 10 personnes par salon vocal.
- 32 sons par serveur, de 10 secondes au plus.
- 25 Mo par fichier et 2 Go par personne. Supprimer un message libère ses fichiers, un jour après l'envoi au plus tôt.
- Sous 5 Go libres sur le disque, le serveur refuse les nouveaux fichiers. Les messages passent toujours.
- Exclure ou bannir quelqu'un d'un serveur ferme tous les codes d'invitation de ce serveur : crées-en de nouveaux ensuite.

## Divers

- L'adresse de la box a changé : `sudo docker compose restart livekit`. LiveKit ne la lit qu'au démarrage.
- Un problème : `sudo docker compose logs --tail 50`. Les journaux ne contiennent ni messages ni mots de passe.
- Changer d'adresse : dans `/opt/ondcord/.env`, efface les lignes `COMPOSE_PROFILES`, `DOMAINE_API` et `DOMAINE_VOIX`, puis relance `installer.sh`. Les comptes restent.
- Retirer le code du logiciel d'essais : efface la ligne `ONDCORD_CODE_ACCES` du même fichier, puis `sudo docker compose up -d`.
- Redémarre le NAS une fois : `sudo docker compose ps` doit tout montrer `Up` sans rien faire.
- Arrêter : `sudo docker compose down`. Les données restent dans `/opt/ondcord/donnees`.

# Pour les développeurs

```bash
./outils/compiler.sh test -p ondcord-serveur
```

L'essai de la box rejoue, dans un conteneur sans réseau, une box avec et sans boucle NAT, un ami dehors, un PC à la maison, un UDP bloqué et des ports fermés :

```bash
docker build -f deploiement/essai-box/Dockerfile -t ondcord-essai-box .
docker run --rm --network none --privileged ondcord-essai-box
```
