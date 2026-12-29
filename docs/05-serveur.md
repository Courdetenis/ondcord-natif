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
- Serveurs, salons, rôles, messages, réactions, lecture
- Amis, messages privés, blocages, présence
- Soundboard : envoi, contrôle, conversion en Opus, volume normalisé côté serveur
- Jetons LiveKit limités à un salon, valables 10 minutes pour la connexion
- Webhooks LiveKit avec signature vérifiée
- `GET /sante` pour Docker

Base SQLite en mode WAL, migrations versionnées, un seul écrivain. Fichiers sur disque, nommés par leur empreinte.

## Administration

En ligne de commande dans le conteneur, sans interface web :

```text
docker compose exec ondcord ondcord-serveur admin creer <pseudo>
docker compose exec ondcord ondcord-serveur invitation creer --utilisations 5 --jours 7
docker compose exec ondcord ondcord-serveur motdepasse reinitialiser <pseudo>
docker compose exec ondcord ondcord-serveur sauvegarder
```

Le premier compte se crée par cette commande. Il n'y a pas de serveur de mail : l'administrateur réinitialise les mots de passe.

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
