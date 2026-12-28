# OndCord

Alternative à Discord pour 10 personnes maximum. Client natif en Rust (GPUI), Linux, Windows 11 et macOS 14. Serveur Axum, SQLite et LiveKit, dans Docker sur un NAS Debian 13. Budget 0 €.

## Règles qui ne se négocient pas

- **Tout en Rust.** Pas de webview, d'Electron ni de Tauri. Les liaisons vers des bibliothèques système (WebRTC, PipeWire, Media Foundation, NVENC, VAAPI, ScreenCaptureKit, VideoToolbox) sont permises.
- **Linux, Windows et macOS avancent ensemble.** Une fonction n'est finie que si les trois plateformes ont leur implémentation. Le code propre à un système reste derrière les traits de `crates/media-api`.
- **Le design est validé.** Les maquettes font foi. Pas de vert comme couleur de l'interface. Une différence visible se signale, elle ne se décide pas.
- **0 €.** Aucun service payant, aucune dépendance sous licence payante.
- **Français** dans l'interface, la documentation et les messages de commit.

## Performances

- Rien ne se redessine quand rien ne change. Aucune boucle de rendu permanente.
- Fenêtre réduite ou entièrement cachée : animations et décodage vidéo à l'arrêt, le son continue. Visible derrière un jeu ou sur un second écran, tout continue (décision d'Alexis, 27 décembre 2026).
- Aucune allocation, aucun verrou bloquant et aucun journal dans le fil audio temps réel.
- Une image vidéo ne repasse pas par le CPU sans mesure qui le justifie.
- Chaque changement sur le média ou le rendu donne ses mesures avant et après.

## Code

- `./outils/compiler.sh check`, `./outils/compiler.sh test`, `./outils/compiler.sh clippy` : jamais `cargo` directement pour compiler.
- `cargo fmt` avant chaque commit. Clippy sans avertissement.
- Pas de `unwrap()` ni de `expect()` hors des tests et du démarrage.
- `unsafe` seulement dans les crates de plateforme, avec un commentaire `SAFETY:`.
- Versions épinglées. Une mise à jour de GPUI, GPUI Kit ou LiveKit fait l'objet d'un commit séparé.
- Commits courts en français, un sujet par commit.

## Travail à plusieurs agents

- Reste dans les dossiers qui t'appartiennent (voir `docs/03-architecture.md`).
- `crates/protocole` et `crates/media-api` ne changent qu'avec l'accord du chef de projet.
- Ton compte rendu final tient en 30 lignes : ce qui est fait, ce qui est « testé ici », « compilé seulement » ou « à tester par Alexis », les mesures, les risques, la branche.
- Bloqué après deux approches différentes : arrête-toi et explique.

## Sécurité

- Aucun secret dans le dépôt ni dans les journaux. `.env` reste ignoré par git.
- Mots de passe hachés avec Argon2id. Jetons de session aléatoires, stockés hachés.
- Tout ce qui vient d'un client est validé côté serveur : taille, type réel du fichier, droits.

## Où trouver quoi

- Fonctions : `docs/01-produit.md`
- Design : `docs/02-design.md`, `maquettes/`, `maquettes/html/`
- Architecture : `docs/03-architecture.md`
- Audio et vidéo : `docs/04-media.md`
- Serveur : `docs/05-serveur.md`, `deploiement/`
- Plan et portes : `docs/06-plan.md`
- Pièges vérifiés : `docs/07-faits-verifies.md`
- Images, polices, icônes : `assets/`
- Scènes 3D : `blender/`
