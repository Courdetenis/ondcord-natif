# Plan

Quatre phases, trois portes. À une porte, Alexis teste sur du vrai matériel et décide.

## Phase 0. Fondations (chef de projet, seul)

Courte, mais tout le parallélisme en dépend.

- Dépôt git, espace de travail Cargo, crates vides, versions épinglées
- `crates/protocole` et `crates/media-api` avec leurs implémentations factices
- `outils/compiler.sh`, `sccache`, intégration continue Linux et Windows
- Essai de `cargo-xwin`
- Premier commit sur `main`

Fini quand : le dépôt compile sous Linux et sous Windows dans l'intégration continue.

## Phase 1. Prototypes (5 agents en parallèle)

Code jetable, dans `prototypes/`. Le but est une réponse mesurée, pas du beau code.

| Agent | Question | Livrable |
|---|---|---|
| audio | L'anti-écho tient-il sur enceintes ? | outil en ligne de commande : deux personnes en vocal, enregistrements WAV avant et après |
| capture-linux | 1080p60 encodé par le GPU, avec le son du système sans OndCord ? | outil qui publie un écran dans LiveKit, avec mesures |
| capture-windows | La même chose sous Windows 11 ? | exécutable produit par l'intégration continue |
| rendu-video | Afficher 1080p60 dans GPUI sans passer par le CPU ? | fenêtre GPUI avec vidéo et un bouton par-dessus, sous les deux systèmes |
| serveur | LiveKit derrière la box et le tunnel ? | `docker compose` minimal qui délivre des jetons |

En même temps, sans attendre : `interface` monte les thèmes et les composants de l'image 10, et `bonhommes` compose la vue Salon avec les calques fournis. Ces deux chantiers ne dépendent d'aucun prototype.

Soit 7 agents.

### Porte 1

Alexis teste :

1. Vocal avec l'ami sur enceintes
2. Partage d'un jeu en 1080p60, sous Linux puis sous Windows 11 sur la vraie machine
3. Un ami regarde le partage : CPU de son PC
4. Connexion depuis l'extérieur et depuis la maison

Pour chaque question : oui, non, ou oui avec réserve. **Un non change le plan avant d'aller plus loin.** Solutions de repli :

- Anti-écho insuffisant : chaîne maison avec référence système
- Rendu vidéo impossible dans GPUI : fenêtre vidéo séparée
- Encodage Windows trop long à écrire : GStreamer pour la première version

## Phase 2. Construction (8 à 10 agents en parallèle)

### Vague A

`audio`, `capture-linux`, `capture-windows`, `video`, `rendu-video`, `interface`, `bonhommes`, `client-reseau`, `serveur`

Chacun transforme son prototype en crate propre et testée, derrière les contrats. L'interface travaille avec les implémentations factices.

### Vague B

L'interface se dédouble par groupes d'écrans, une fois les composants communs fusionnés :

1. Discussions et recherche (01)
2. Vocal, soundboard, ajout de son (02, 03, 09, 18, 19)
3. Partage d'écran (04, 05)
4. Amis, messages privés, profil (06)
5. Parcours de bienvenue et créateur (11 à 17)
6. Serveurs et réglages (07, 08, 20)

Pendant ce temps, `serveur` termine l'API et `video` ajoute la webcam.

### Vague C

`relecteur` et `qa-perf` en parallèle, puis corrections.

### Porte 2

Alexis utilise l'application avec un ami pendant une soirée. Il valide aussi les écrans qui n'avaient pas de maquette.

## Phase 3. Finition (6 agents en parallèle)

- Performances : atteindre les objectifs, chasser les fuites
- Accessibilité et clavier
- Paquets : AppImage et Flatpak pour Linux, installeur et version portable pour Windows
- Mise à jour intégrée, signature des archives
- Installation, sauvegarde et restauration du serveur sur Debian 13
- Animations des décors, sons d'interface, états vides et erreurs

### Porte 3

Une semaine d'usage réel par le groupe à la place de Discord.

## Règles d'orchestration

- **Jusqu'à 10 agents à la fois, 3 compilations à la fois.** Le goulot est la RAM, pas le nombre d'agents. Régler `ONDCORD_COMPILATIONS` si la machine le permet.
- Une vague se lance en un seul message.
- Un agent qui termine tôt reçoit la tâche suivante de son dossier.
- Fusion par le chef de projet : d'abord les crates sans dépendance, puis média, réseau, salon, interface, binaire. Tests après chaque fusion.
- Les branches restent courtes. Au-delà d'une journée de travail, découper.
- Après chaque vague, mettre à jour `docs/etat.md` : fait, en cours, bloqué, prochaine étape. Une nouvelle session doit pouvoir reprendre avec ce seul fichier.

## Avec plusieurs terminaux

Pour aller plus loin qu'une session, lancer des sessions de fond depuis la racine du dépôt, après la phase 0. Chacune crée son worktree avant d'écrire :

```bash
claude --bg --agent audio           --name audio     "Phase 1 : ton prototype dans docs/06-plan.md"
claude --bg --agent capture-linux   --name cap-linux "Phase 1 : ton prototype dans docs/06-plan.md"
claude --bg --agent capture-windows --name cap-win   "Phase 1 : ton prototype dans docs/06-plan.md"
claude --bg --agent rendu-video     --name rendu     "Phase 1 : ton prototype dans docs/06-plan.md"
claude --bg --agent serveur         --name serveur   "Phase 1 : ton prototype dans docs/06-plan.md"
claude agents
```

`claude agents` montre l'état de chaque session. Choisir une méthode ou l'autre pour une même vague, jamais les deux : deux agents feraient le même travail.
