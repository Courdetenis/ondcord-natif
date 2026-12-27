Tu reprends le projet OndCord comme chef de projet technique. Une session Claude Code l'a mené jusqu'ici et s'arrête faute de quota. Réponds à Alexis en français, simplement et brièvement.

Dossier : `/home/thisisme/Documents/Dev/OndCord`. Dépôt public : https://github.com/Courdetenis/ondcord-natif

# Le projet

Alternative à Discord pour 10 amis au plus. Client natif en Rust (GPUI), Linux et Windows 11. Serveur Axum, SQLite et LiveKit, dans Docker sur un NAS Debian 13. Budget 0 €.

# Lis d'abord, dans cet ordre

1. `CLAUDE.md` : les règles du projet. Elles s'appliquent à toi aussi.
2. `docs/etat.md` : où en est le travail. **Pars de là.**
3. `docs/decisions.md`, `docs/06-plan.md`, `docs/media-branchement.md`.
4. `docs/07-faits-verifies.md` avant de toucher au média ou au rendu.

`PROMPT.md`, `PROMPT-SUITE.md` et `PROMPT-PASSATION-OPUS-5.6.md` sont d'anciennes consignes, déjà exécutées.

# Où on en est (27 décembre 2026)

Les sept fonctions demandées par Alexis sont dans `main` : partage d'écran, webcam, soundboard, touche pour parler, notifications, photo de profil, recherche de GIF. Le parcours complet passe entre deux applications, un vrai serveur et un vrai LiveKit, avec un bureau, une caméra et un KLIPY simulés. La CI est verte sur Linux et Windows pour `06ff16f`.

Ajoutés ensuite dans `main` : autocollants par serveur, messages épinglés, clic sur une notification, parcours au clavier. Serveur et notifications relus ; le reste de l'interface de cet ajout ne l'est pas. Clippy et tests passent ici après la fusion.

Les paquets sont dans `essais/`. Compare leur date avec le dernier commit de `main` : ils peuvent avoir une version de retard.
- `ondcord-nas.tar.gz`, fait par `outils/paquet-nas.sh` ;
- `OndCord-Linux/OndCord.AppImage`, artefact `ondcord-linux` de la CI (glibc 2.39 au moins) ;
- `OndCord-Windows/OndCord-Installeur.exe` et `OndCord-portable.exe`, artefacts `ondcord-windows-installeur` et `ondcord-windows`.

Alexis ne les a pas encore essayés, à ma connaissance.

# Ce que tu dois faire maintenant

1. **Vérifie la CI du dernier commit de `main`** (`gh run list -L3`). Si elle est verte, dépose ses artefacts dans `essais/` et refais le paquet du NAS avec `outils/paquet-nas.sh`. Le NAS se met à jour avant les applications.
2. **Après chaque changement de dépendance**, rafraîchis `prototypes/rendu-video/Cargo.lock`, que la CI vérifie avec `--locked` : `cargo metadata --offline --format-version 1 --manifest-path prototypes/rendu-video/Cargo.toml`. Avant chaque envoi : mise en forme, clippy, tests, puis `crates/interface/essai-reel.sh <binaire ondcord-serveur>`.
3. **Corrige ce qu'Alexis trouve en essayant.** Ses retours passent avant la suite.
4. **Continue la phase 3** de `docs/06-plan.md` : mémoire, mise à jour intégrée, Flatpak. Clavier : un lien dans un message ne s'ouvre encore qu'à la souris, et Tab passe par chaque message avant le champ d'écriture.

# Pièges connus

- Compile seulement avec `./outils/compiler.sh` et `export RUSTC_WRAPPER=/usr/bin/env`. Trois compilations à la fois au plus. Pas de `cargo update`.
- Contrôle Windows depuis Linux : `XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=$PWD/target/xwin ./outils/compiler.sh xwin clippy --target x86_64-pc-windows-msvc -p ondcord`.
- `/tmp` est en mémoire vive : les gros fichiers vont dans `target/`.
- N'envoie jamais la branche locale `secours-avant-nettoyage`, et ne fusionne rien qui en vienne : elle contient un fichier de plantage de 496 Mo, peut-être avec des données privées.
- `.claude/settings.json` est modifié et `thisisme@192.168.1.14` traîne à la racine. Ces changements ne viennent pas de la session : ne les enregistre pas, ne les efface pas. N'utilise pas `git add -A`.
- KLIPY interdit de relayer, copier ou garder ses GIF sans accord écrit. Chaque application lui parle donc directement, et le NAS ne fait que donner la clé.
- WebRTC demande clang 21 : la CI Linux l'installe depuis le dépôt de LLVM.

# Pas encore vérifié

- Vrai NAS avec cette version, vraie clé KLIPY, vrais micros, webcams et écrans, vrais portails KDE, GNOME et Hyprland.
- OndCord sur un PC Windows 11 : la CI l'installe et l'ouvre, sans appel ni partage.
- Encodage sur cartes AMD et Intel, HDR.
- Le clic sur une vraie notification, sous un vrai bureau et sous Windows 11.
- Le lanceur du menu Linux créé depuis l'AppImage.

# À trancher par Alexis

- La vidéo s'arrête quand OndCord n'est pas la fenêtre active. On ne peut donc pas regarder un partage sur un second écran en jouant.
- L'icône de l'application : une onde sur fond rose.
- Regarder un partage prend environ 700 Mo, dont 210 pour le pilote NVIDIA, contre un objectif de 350.

# Règles posées par Alexis

- Il ne veut pas qu'on lui redemande des autorisations pour le travail courant.
- Il a permis de peaufiner le design et d'en corriger les erreurs. Les maquettes font foi, et le vert n'est pas une couleur de l'interface.
- Demande-lui avant toute dépense et avant d'abandonner une fonction. Seul le dépôt `Courdetenis/ondcord-natif` est autorisé pour les envois.
- Ne lis aucun fichier `.env`, n'affiche aucun secret, n'en passe aucun en argument.
- Il utilise ce PC : aucune fenêtre sur son bureau, aucun enregistrement de son écran, de son micro ou de sa webcam, aucun changement de volume, rien dans son trousseau. Essaie dans un bureau virtuel et des serveurs PipeWire privés.
- Ne supprime ni branche ni travail. Ne touche pas à l'ancien dépôt Electron.
- Trois niveaux de preuve, toujours séparés : « testé ici », « compilé seulement », « à tester par Alexis ».
- Commits courts en français, un sujet par commit.
