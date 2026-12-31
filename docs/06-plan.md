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

### Vague D : retours du premier essai à deux (27 décembre 2026)

L'essai a validé la connexion, la voix, le partage et le second écran. Il reste à essayer avec l'ami sur enceintes. Contrat commun : `crates/protocole` version 2 ; menu commun : `crates/interface/src/composants/menu.rs`. Cinq agents au plus, chacun dans ses fichiers.

| Lot | Contenu | Images |
|---|---|---|
| D1 serveur | inscription par pseudo, mot de passe et e-mail confirmé, sans code de serveur ; catégories, salons privés, places ; appels privés ; discussion dans les salons vocaux ; notifications par serveur et par salon ; bannir, donner la propriété ; `@tous` et `@ici` ; volume et qualité des sons ajoutés | 38, 39, 40 |
| D2 serveurs et salons | menu du serveur, menu d'un salon, catégories repliables et « + » pour créer un salon, infobulle du rail, inviter, membres et rôles | 21, 36 à 40 |
| D3 discussion | « @ » qui propose les membres, menu et barre d'un message, émojis, stickers fournis, types de messages, qui a réagi, filtres de recherche, discussion du salon vocal | 22 à 26, 33, 45, 46, 48 |
| D4 vocal | icône de casque quand on se rend sourd, rejoindre un partage depuis la vue Salon, regarder tous les partages avec un volume chacun, menus du micro et du casque, clic droit sur une personne, appels privés, volume d'un son avant son envoi | 29, 30, 31 |
| D5 son et compte | voix abîmée pendant un partage avec le son du système, sons de l'application, écrans d'inscription avec confirmation et reprise à la même étape, taille du texte, contraste, statut, carte de profil | 11, 27, 28 |

### Vague E : fin des détails P1

En premier : les écarts de [maquettes-v8.md](maquettes-v8.md) (tuiles de la Grille, bandeau des nouveaux messages, réponse et pièces dans un seul cadre, recherche dans l'en-tête), la soundboard en stéréo et le bouton d'appel de la page Amis. Puis : Aller à (35), notifications et zone de notification (41), coupure du réseau (43), planche des états (44), notes de la carte de profil, brouillons par salon, glisser-déposer des salons et des serveurs.

### Vague V8 : nouvelle direction artistique (à partir du 29 décembre 2026)

Consigne complète : [PROMPT-CLAUDE-V8.md](../PROMPT-CLAUDE-V8.md). Portage du moteur : [10-portage-3d.md](10-portage-3d.md).

1. Le vrai salon 3D dans le vrai client.
2. Les 11 familles, les 5 pièces, les gestes, la recette dans le protocole version 3, tous les écrans.
3. La vie du reste de l'application, tableau de [09-animation.md](09-animation.md).
4. Retrait de l'ancien système d'images, mesures, Alpha 0.6.

### Porte 2

Alexis utilise l'application avec un ami pendant une soirée. Liste des essais : [porte-2.md](porte-2.md). Il valide aussi les écrans qui n'avaient pas de maquette.

## Phase 3. Finition (6 agents en parallèle)

- Performances : atteindre les objectifs, chasser les fuites
- Accessibilité et clavier
- Paquets : AppImage et Flatpak pour Linux, installeur et version portable pour Windows
- Mise à jour intégrée, signature des archives
- Installation, sauvegarde et restauration du serveur sur Debian 13
- Détails P2 et P3 de `08-details.md` : sondages, messages vocaux, boîte de réception (34), qualité de la connexion (32), raccourcis (42), réponse directe dans une notification, dossiers de serveurs (47)
- Mémoire en regardant un partage : 711 Mio pour un objectif de 350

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
