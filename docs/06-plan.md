# Plan

Quatre phases, trois portes. À une porte, Alexis teste sur du vrai matériel et décide. Cinq agents au plus en même temps, jamais plus d'un niveau : un agent n'en lance pas d'autres.

Si le dépôt contient déjà du code, garder ce qui marche. Comparer d'abord l'existant à ce plan, écrire l'écart dans `docs/etat.md`, puis reprendre à la bonne phase. L'ancien système d'images assemblées (`crates/bonhomme`, `assets/bonhommes`, `assets/decors`) est remplacé par `scene3d` : le retirer quand la nouvelle vue Salon fonctionne.

## Phase 0. Fondations (chef de projet, seul)

- Dépôt git, espace de travail Cargo, crates vides, versions épinglées
- `crates/protocole` et `crates/media-api`, avec une implémentation factice par contrat
- Intégration continue Linux et Windows
- Premier commit sur `main`

Fini quand le dépôt compile sous Linux et sous Windows dans l'intégration continue.

## Phase 1. Prototypes (4 agents)

Code jetable. Le but est une réponse mesurée.

| Agent | Question | Livrable |
|---|---|---|
| `scene3d` | Le rendu de référence tient-il en Rust ? | fenêtre `wgpu` seule : le salon, 5 bonshommes de 5 familles (dont poils et farceur), vivants, avec particules et mesures |
| `media` | Texture GPU dans GPUI, puis 1080p60 sans les voix, puis anti-écho sur enceintes ? | trois petits outils, dans cet ordre |
| `serveur` | LiveKit derrière la box et le tunnel ? | `docker compose` minimal qui délivre des jetons |
| `interface` | Thèmes et composants de l'image 10, avec leurs animations ? | page de démonstration dans GPUI |

### Porte 1

Alexis regarde le prototype 3D à côté de `reference/index.html`, teste l'anti-écho avec l'ami sur enceintes, partage un jeu en 1080p60 sous Linux et Windows 11, et se connecte de l'extérieur. Un « non » change le plan avant d'aller plus loin.

Replis : chaîne audio maison avec référence système ; fenêtre vidéo séparée ; GStreamer pour l'encodage Windows. Pour la 3D : baisser les coques de fourrure et la résolution, garder les mouvements.

## Phase 2. Construction

**Vague A (4 agents).** `scene3d` : 11 familles, toutes les options, 5 pièces, gestes, réactions. `media` : crates propres derrière les contrats. `serveur` : API, WebSocket, fichiers, événements de vie. `interface` : discussions, vocal, menus communs.

**Vague B (4 agents).** `interface` : parcours et créateur, réglages, serveurs, amis, puis les détails P1 de `08-details.md`. `scene3d` : niveaux de qualité, avatars animés, stickers. `media` : webcam, raccourcis globaux. `serveur` : recherche, notifications, sauvegarde.

**Vague C.** `verif` relit et mesure, chaque agent corrige son dossier.

### Porte 2

Une soirée avec un ami. Alexis valide les écrans sans maquette et le rythme des animations.

## Phase 3. Finition

Performances, clavier et accessibilité, détails P2, AppImage et Flatpak, installeur Windows, mise à jour signée, installation et restauration du serveur sur Debian 13.

### Porte 3

Une semaine d'usage réel par le groupe à la place de Discord.

## Suivi

- `docs/etat.md` après chaque vague : fait, en cours, bloqué, prochaine étape. Une nouvelle session reprend avec ce seul fichier.
- `docs/decisions.md` : une ligne par choix réversible.
