# Architecture

## Stack

| Besoin | Choix | Remarque |
|---|---|---|
| Interface | GPUI 0.3.0 et GPUI Kit 1.1.0 | versions vérifiées le 25/12/2026, à épingler |
| Voix et vidéo | LiveKit, SDK Rust `livekit` 0.15.0 | ne pas réécrire WebRTC |
| Bonshommes et pièces | `wgpu`, rendu hors écran, crate `scene3d` | portage de `reference/`, voir `09-animation.md` |
| Exécution asynchrone | Tokio | GPUI a son propre exécuteur : un pont unique entre les deux |
| Serveur | Axum, SQLx, SQLite en mode WAL | PostgreSQL inutile pour 10 personnes |
| Serveur média | `livekit/livekit-server` v1.14.1 | image Docker épinglée |
| Audio | WASAPI et PipeWire natifs, APM de WebRTC | voir `04-media.md` |
| Réduction de bruit | celle de WebRTC, puis RNNoise (`nnnoiseless`) | les deux à la suite, en « douce » et en « forte » |
| Capture Windows | Windows Graphics Capture, Media Foundation | crate `windows` |
| Capture macOS | ScreenCaptureKit, VideoToolbox, AVFoundation, Core Audio | crates `objc2-*` |
| Capture Linux | portail ScreenCast, PipeWire | crates `ashpd` et `pipewire` |
| Mises à jour | GitHub Releases, archive signée | gratuit |

Le SDK LiveKit et GPUI Kit peuvent demander des versions de Rust différentes. Vérifier la plus haute des deux et l'épingler dans `rust-toolchain.toml` en phase 0.

## Découpage

```text
crates/
  protocole/         types partagés client et serveur, événements, erreurs
  media-api/         traits : capture, encodage, rendu vidéo, audio, raccourcis
  audio/             chaîne micro, anti-écho, bruit, mixage, soundboard locale
  capture-linux/     écran, son du système, webcam, raccourcis globaux
  capture-windows/   idem pour Windows 11
  capture-macos/     idem pour macOS 14 et suivants
  video/             encodage, publication LiveKit, réception, mesures
  rendu-video/       affichage des images vidéo dans GPUI
  scene3d/           moteur des bonshommes : formes, matières, pièces, particules, animation. Aucune dépendance à GPUI
  salon/             scène 3D dans GPUI : vue Salon, portraits, petits avatars
  interface/         écrans, composants, thèmes, navigation
  client-reseau/     API HTTP, WebSocket, cache local, reprise
  ondcord/           binaire du client, assemblage, configuration, mise à jour
  serveur/           binaire du serveur, API, WebSocket, base, fichiers
prototypes/          essais jetables de la phase 1
deploiement/         Docker, LiveKit, sauvegarde
```

## Propriété des dossiers

Un agent ne modifie que ses dossiers. C'est ce qui rend le travail en parallèle possible.

| Agent | Dossiers |
|---|---|
| chef de projet | `crates/protocole`, `crates/media-api`, `crates/ondcord`, `Cargo.toml` racine, `.github/` |
| audio | `crates/audio` |
| capture-linux | `crates/capture-linux` |
| capture-windows | `crates/capture-windows` |
| video | `crates/video` |
| rendu-video | `crates/rendu-video` |
| interface | `crates/interface` |
| bonhommes | `crates/scene3d`, `crates/salon` |
| client-reseau | `crates/client-reseau` |
| serveur | `crates/serveur`, `deploiement/` |
| qa-perf | `tests/`, `bancs/`, rapports |
| relecteur | aucun, lecture seule |

En phase 1, chaque agent a aussi son dossier `prototypes/<nom>`.

L'agent `interface` peut se dédoubler : un par groupe d'écrans, chacun dans un sous-dossier de `crates/interface/src/ecrans/`. Les composants communs sont faits avant.

## Contrats

À écrire en phase 0, avec une implémentation factice pour chacun. L'interface avance ainsi sans attendre le média.

- `CaptureEcran` : lister les sources, démarrer, arrêter, recevoir des images GPU ou des images encodées
- `CaptureSonSysteme` : modes « tout sauf OndCord » et « cette application seulement »
- `Encodeur` : configurer, encoder, demander une image clé, changer le débit
- `SurfaceVideo` : afficher une piste distante dans une zone de l'interface
- `Scene` : entrer, sortir, changer une recette, un état, un volume de voix, une pièce, jouer un geste, avancer, dessiner, donner la position des noms
- `MoteurAudio` : périphériques, profil casque ou enceintes, bruit, niveaux, volumes
- `RaccourcisGlobaux` : enregistrer, appui et relâchement
- `Notifications`

## Échanges client et serveur

- HTTP et JSON pour les actions, WebSocket pour les événements. Types dans `crates/protocole`, avec une version de protocole.
- Chaque événement a un numéro croissant. À la reconnexion, le client annonce le dernier reçu et le serveur renvoie la suite.
- Rejoindre un vocal : le client demande, le serveur vérifie les droits et rend un jeton LiveKit de courte durée.
- Présence en vocal : webhooks LiveKit vers le serveur, puis diffusion.
- Soundboard : le serveur diffuse « tel son, joué par untel ». Chaque client le joue depuis son cache et lance la réaction associée.
- Vie : le serveur diffuse les gestes, les états (muet, sourd, absent, écrit, partage), les recettes et la pièce du vocal. Un geste par seconde et par personne. Tout le reste se calcule sur chaque client : le mouvement de la bouche et des mains vient du volume audio reçu, jamais du réseau.

## Objectifs de performances

Ce sont des objectifs à mesurer, pas des résultats. Machine de référence : Ryzen 7 5700X, RTX 3060 Ti, 32 Go de RAM.

| Situation | RAM | CPU |
|---|---|---|
| Au repos, fenêtre visible | 150 Mo | moins de 0,5 % |
| Vocal à 5, vue Salon animée | 350 Mo | moins de 3 % |
| Vocal à 10, vue Salon animée | 400 Mo | moins de 4 % |
| Vocal à 5, en arrière-plan | 200 Mo | moins de 1,5 % |
| Partage 1080p60 émis | 350 Mo | moins de 5 % |
| Partage 1080p60 regardé | 350 Mo | moins de 8 % |

Carte graphique, vue Salon à 5 en 1440 × 900 : 60 images par seconde pour moins de 15 % de la RTX 3060 Ti. Sur une carte intégrée récente : 30 images par seconde.

Pourcentages de la machine entière. Démarrage en moins d'une seconde jusqu'à l'interface. Perte d'images par seconde dans un jeu pendant un partage : moins de 5 %.

Si un objectif n'est pas atteignable, donner la mesure et la raison plutôt que de le contourner.

## Construire pour macOS

- Le paquet se construit sur un Mac avec Xcode : `./outils/application-macos.sh`, ou par la CI `macOS` (artefact `ondcord-macos`).
- D'un autre système, seule la crate de capture se vérifie : `cargo clippy -p capture-macos --all-targets --target aarch64-apple-darwin`. Le reste demande le SDK d'Apple.
- macOS 14 au minimum : l'aperçu des fenêtres en a besoin.


## Construire pour Windows depuis Linux

1. **GitHub Actions**, exécuteur `windows-latest` : référence pour la compilation, les tests et l'installeur. Gratuit pour un dépôt public, quota mensuel pour un dépôt privé.
2. **`cargo-xwin`** en local, pour vérifier vite. À essayer en phase 0 : WebRTC peut l'empêcher. Dans ce cas, garder `cargo check` sur les crates sans WebRTC.
3. **Machine virtuelle Windows 11** : interface, installation, audio de base.
4. **Windows 11 sur la vraie machine** : indispensable pour l'encodage matériel, le partage en jeu et l'anti-écho. Une machine virtuelle sans carte graphique dédiée n'a pas accès à NVENC.
