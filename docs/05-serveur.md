# Serveur

Machine : NAS maison, i5-3470 (4 cœurs, pas d'AVX2), 16 Go de DDR3, Debian 13, Docker, câble Ethernet, fibre.

L'i5-3470 n'a pas AVX2 : ne jamais compiler le serveur avec `target-cpu=native` sur un autre PC. Cible `x86-64-v2` au plus. Aucune compilation sur le NAS : l'image est construite ailleurs.

## Services

| Service | Rôle | Exposition |
|---|---|---|
| `ondcord` | API, WebSocket, fichiers, SQLite | par le tunnel, HTTPS |
| `livekit` | voix et vidéo, sans réencodage | signalisation par le tunnel, média en direct |
| `cloudflared` | tunnel Cloudflare | sortant seulement |

Cloudflare Tunnel transporte le HTTP et le WebSocket, pas le média WebRTC en UDP. **Deux ports s'ouvrent donc sur la box, vers le NAS :**

- `7882/udp` : média
- `7881/tcp` : secours si l'UDP est bloqué

Il faut un nom de domaine déjà géré par Cloudflare. Sinon, profil `caddy` : nom DuckDNS gratuit, HTTPS par Caddy, avec les ports 80 et 443 à ouvrir aussi.

À vérifier avant tout : une vraie IPv4 publique. Avec une IP partagée (CGNAT), les ports ne s'ouvrent pas. Comparer l'adresse affichée par la box avec celle vue depuis Internet.

## Depuis la maison

Alexis est sur le même réseau que le NAS. LiveKit annonce l'adresse publique, et toutes les box ne savent pas renvoyer ce trafic vers l'intérieur. À tester en phase 1. Solutions, dans l'ordre : boucle NAT de la box, adresse locale annoncée en plus si la version de LiveKit le permet, seconde configuration pour le réseau local.

## Débit montant

LiveKit envoie une copie par spectateur.

| Situation | Montant |
|---|---|
| Vocal à 5 | moins de 2 Mb/s |
| 1 partage à 8 Mb/s, 4 spectateurs | 32 Mb/s |
| 3 partages à 8 Mb/s, 9 spectateurs chacun | 216 Mb/s |
| 5 webcams à 2 Mb/s, tout le monde regarde | 40 Mb/s |

## API

- Comptes, sessions, invitations, profils, bonshommes
- Serveurs, catégories, salons, rôles, bannis, messages, réactions, lecture
- Recherche par auteur, personne appelée, contenu, dates, salon et messages épinglés
- Réglages de notification, statut, présence à durée, notes privées
- Amis, messages privés, blocages, présence
- Appels entre deux amis, ou deux personnes d'un même serveur, dans leur conversation privée
- Soundboard : envoi, contrôle, conversion en Opus (192 kb/s en mono, 320 kb/s en stéréo), volume normalisé côté serveur
- Jetons LiveKit limités à un salon, valables 10 minutes pour la connexion
- Webhooks LiveKit avec signature vérifiée
- `GET /sante` pour Docker

Base SQLite en mode WAL, migrations versionnées, un seul écrivain. Fichiers sur disque, nommés par leur empreinte.

### Versions

Toute demande porte l'en-tête `OndCord-Protocole`, avec le numéro de `protocole::VERSION`. Absent ou différent, le serveur répond 426 `version_incompatible` avant tout autre contrôle, avec l'adresse du téléchargement si l'application est la plus ancienne. L'Alpha 0.5 n'envoie pas cet en-tête : sans ce refus, elle recevrait un état illisible et afficherait « Connexion perdue » sans fin. Deux routes contrôlent la version elles-mêmes : `/ws`, dans son `Bonjour`, et `/salons/{id}/vocal`, seulement avec une session, car le logiciel d'essais n'a que son code d'accès.

### Bonhommes, gestes et réactions

- Un bonhomme est une `Recette`, refusée si une valeur est inconnue ou un curseur hors bornes.
- Au démarrage, `base::convertir_bonshommes` convertit ceux d'avant la V8 et pose la marque `bonhomme_converti`. Enregistrer sa recette l'efface. La migration 0008 vide les événements gardés : chaque application redemande l'état complet, les messages restent dans leur table.
- Un geste va aux personnes du salon vocal de son auteur, lui compris, un par seconde et par personne. Hors d'un salon vocal, il est refusé.
- Un son garde sa réaction, ou aucune. Ceux d'avant la V8 reçoivent danse au-delà de 3 secondes, sursaut sinon.

### Salon privé

Un salon peut être réservé à des membres choisis (`reserve_a`). Le propriétaire et les administrateurs voient toujours tous les salons. Pour les autres, un salon privé n'existe pas : ni son nom, ni ses messages, ni qui y parle, et toute demande répond « introuvable ». Le nom des catégories, lui, est visible de tout le serveur.

Une seule règle décide partout : la vue `acces` de `crates/serveur/src/vues.sql`. Un événement qui porte un salon est vérifié au moment de l'envoi, pas au moment de l'écriture. Chaque serveur garde au moins un salon de discussion ouvert à tous.

### Bannis

Bannir quelqu'un l'exclut, ferme tous les codes d'invitation du serveur, et refuse les suivants à ce compte.

## Administration

En ligne de commande dans le conteneur, sans interface web :

```text
docker compose exec ondcord ondcord-serveur admin creer <pseudo>
docker compose exec ondcord ondcord-serveur invitation creer --utilisations 5 --jours 7
docker compose exec ondcord ondcord-serveur motdepasse reinitialiser <pseudo>
docker compose exec ondcord ondcord-serveur sauvegarder
```

Le premier compte se crée par cette commande. L'administrateur réinitialise les mots de passe oubliés.

## Courriel d'inscription

Le serveur peut envoyer un code à 6 chiffres pour confirmer l'adresse d'un nouveau compte. Il lui faut une boîte d'envoi ordinaire, réglée dans `/opt/ondcord/.env` :

| Réglage | Rôle | Exemple avec Gmail |
|---|---|---|
| `SMTP_HOTE` | serveur d'envoi | `smtp.gmail.com` |
| `SMTP_PORT` | 465 si vide ; 587 pour STARTTLS | vide |
| `SMTP_UTILISATEUR` | adresse de la boîte | `ton.adresse@gmail.com` |
| `SMTP_MOT_DE_PASSE` | mot de passe d'application | 16 lettres, sans espaces |
| `SMTP_EXPEDITEUR` | adresse affichée ; comme l'utilisateur si vide | vide |

Google refuse le mot de passe habituel. Il faut activer la validation en deux étapes, puis créer un **mot de passe d'application** sur myaccount.google.com/apppasswords. Les commandes et la vérification sont dans `deploiement/LISEZ-MOI.md`, « Inscription par courriel ».

| | Avec courriel | Sans |
|---|---|---|
| S'inscrire | pseudo, mot de passe, adresse, puis le code reçu | invitation obligatoire, adresse facultative |
| Invitation | facultative : fait aussi rejoindre un serveur | obligatoire |
| Compte créé | seulement quand le code est juste | tout de suite |
| Comptes sans adresse | se connectent comme avant | se connectent comme avant |

Un code sert une fois, pendant une heure, avec 5 essais. L'inscription attend à part : mot de passe haché, code et jeton gardés sous forme d'empreinte, effacés à l'expiration. Limites : 5 courriels par heure et par adresse, 100 par jour pour tout le serveur, 20 demandes par 5 minutes et par adresse IP, 50 comptes. Une adresse déjà prise reçoit un courriel qui le dit ; l'application, elle, montre la même réponse que pour une adresse libre. Le journal ne contient ni adresse, ni code.

## Image Docker

- Construction en plusieurs étapes, image finale minimale, utilisateur sans privilèges, système de fichiers en lecture seule sauf `/donnees`
- Publiée sur le registre GitHub (gratuit), ou construite sur le PC puis copiée avec `docker save` et `ssh`
- Versions épinglées, pas de mise à jour automatique

## Sauvegarde

Chaque nuit : `VACUUM INTO` pour la base, copie des fichiers, 14 jours gardés. La restauration est testée, pas seulement la sauvegarde.

## Sécurité

- Seuls 7881 et 7882 sont ouverts avec le tunnel. L'API de LiveKit (7880) n'est jamais exposée directement.
- Limites de requêtes sur la connexion, l'inscription, l'envoi de fichiers et la soundboard
- Contrôle du type réel des fichiers, images réencodées, noms d'origine jamais utilisés comme chemin
- Les amis peuvent voir l'IP publique du NAS : normal pour ce montage, à écrire dans la page Confidentialité

## Critères d'acceptation

- `docker compose up -d` sur une Debian 13 neuve, avec un `.env` rempli, donne un serveur utilisable
- Redémarrage du NAS : tout revient seul, sans perte de message
- Au repos : moins de 200 Mo de RAM pour l'ensemble
- Simulation à 10 participants et 3 partages avec l'outil `lk` de LiveKit : CPU du NAS sous 50 %
