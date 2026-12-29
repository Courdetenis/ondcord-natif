# OndCord

Alternative à Discord pour 10 personnes au plus. Client natif Rust (GPUI), Linux et Windows 11. Serveur Axum, SQLite et LiveKit dans Docker, sur un NAS Debian 13. Budget 0 €.

## Règles

- Tout en Rust. Les liaisons vers des bibliothèques système sont permises. Pas de webview, d'Electron ni de Tauri.
- Linux et Windows avancent ensemble. Le code propre à un système reste derrière les traits de `crates/media-api`.
- Les maquettes et la démo de `reference/` font foi. Le vert sert à la présence et aux confirmations, jamais de couleur d'interface.
- L'application est vivante : tout le corps des bonshommes bouge, les pièces et l'interface aussi. Voir `docs/09-animation.md`.
- Aucun service payant.
- Français dans l'interface, la documentation et les commits.

## Performances

- L'interface ne se redessine que si quelque chose change. La scène 3D a son propre rythme et s'arrête quand on ne la voit pas.
- Fil audio temps réel : aucune allocation, aucun verrou bloquant, aucun journal.
- Un changement sur le média ou le rendu donne ses mesures avant et après.

## Code

- Compiler avec `./outils/compiler.sh <check|test|clippy|build> -p <crate>`. Il limite les compilations simultanées. Définir `ONDCORD_AGENT=<nom>` pour avoir son propre dossier de compilation.
- `cargo fmt`, Clippy sans avertissement. `unwrap()` et `expect()` réservés aux tests et au démarrage. `unsafe` commenté `SAFETY:`, dans les crates de plateforme et de rendu.
- Lancer les tests, l'application et les captures d'écran est toujours autorisé.
- Aucun secret dans le dépôt ni dans les journaux.

## À plusieurs

Chacun ses dossiers : tableau dans `docs/03-architecture.md`. Seul le chef de projet touche à git, aux contrats et au `Cargo.toml` racine.

## Où trouver quoi

Lis ce qui concerne ta tâche.

- Fonctions : `docs/01-produit.md`, menus et raccourcis : `docs/08-details.md`
- Design : `docs/02-design.md`, `maquettes/`, valeurs exactes : `maquettes/html/style.css`
- Animation, bonshommes, pièces : `docs/09-animation.md`, `reference/`
- Architecture : `docs/03-architecture.md`. Audio et vidéo : `docs/04-media.md`. Serveur : `docs/05-serveur.md`
- Phases et portes : `docs/06-plan.md`. Pièges vérifiés : `docs/07-faits-verifies.md`
- État du projet : `docs/etat.md`
