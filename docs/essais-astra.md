# Astra, porte 1 — média et connexion

## Vérification locale sous Windows

| Suite | Tests réussis | Durée des tests |
|---|---:|---:|
| Banc de rendu, mire, mesures et interface de test | 5 | 0,26 s |
| Audio, dont écho simulé, double parole et dérive des horloges | 25 | 58,18 s |
| Prototype audio | 6 | 11,57 s |
| Prototype Windows, calculs et flux H.264 | 15 | < 0,01 s |
| Serveur, accès vocal | 1 | 10,49 s |

Le test serveur vérifie la signature avec le SDK LiveKit, la salle attribuée, la validité de dix minutes et les droits des deux identités d’essai. Il vérifie aussi le refus du salon zéro. Docker Compose accepte la configuration. Le moteur Docker est indisponible ici. Le test Rust seul ne mesure pas la traversée de la box.

Pour rejouer ces tests dans Git Bash, installer les outils Rust MSVC, le SDK Windows et CMake pour Opus. Ici CMake 4.5.2 a été installé localement dans `target/serveur-astra/outils`.

```bash
./outils/compiler.sh test --locked -p ondcord-serveur essais::vocal -- --exact
./outils/compiler.sh test --locked -p proto-audio -p proto-capture-windows -p audio
CARGO_TARGET_DIR="$PWD/target" ./outils/compiler.sh test --locked --manifest-path prototypes/rendu-video/Cargo.toml
```

## Préparer les essais à deux

Le dossier `essais` local ne contient pas les exécutables annoncés dans [le guide de la porte 1](porte-1.md). Depuis la racine, sous Windows 11 dans Git Bash avec Python 3 et les outils de la CI, construire les trois programmes ensemble. Le script stéréo prépare une copie locale du SDK pour le son du partage.

```bash
set -e
./outils/stereo.sh build --release -p proto-capture-windows
./outils/compiler.sh build --release --locked -p proto-audio
CARGO_TARGET_DIR="$PWD/target" ./outils/compiler.sh build --release --locked --manifest-path prototypes/rendu-video/Cargo.toml
mkdir -p essais/windows
cp target/release/proto-{capture-windows,audio}.exe essais/windows/
cp target/release/proto-rendu-video.exe essais/windows/OndCord-Essais.exe
essais/windows/OndCord-Essais.exe --piste texture --format nv12 --duree 1800 --releve 60
essais/windows/OndCord-Essais.exe
```

Sous Linux avec NVIDIA, CUDA et PipeWire, le script de construction assemble déjà les trois programmes.

```bash
./outils/essais-linux.sh
essais/linux/OndCord-Essais --piste texture --format nv12 --duree 1800 --releve 60
essais/linux/OndCord-Essais
```

## À relever sur le matériel du groupe

1. **Rendu.** Pendant les 30 minutes de mire, relever CPU, GPU, mémoire et cadence chaque minute. Réduire puis restaurer la fenêtre. Comparer les résultats au [banc des textures](../prototypes/rendu-video/LISEZ-MOI.md). Vérifier que la mémoire se stabilise.
2. **Connexion.** Suivre le [guide du NAS](../deploiement/LISEZ-MOI.md). Vérifier le passage en UDP à domicile et à l’extérieur, y compris sur le réseau mobile. Garder les jetons et le code d’accès hors des journaux.
3. **Partage.** Faire émettre chaque système à son tour. Vérifier 1920 × 1080 à 60 images/s, débit, pertes et encodeur. Le spectateur doit entendre le jeu sans retour de sa propre voix ni de sa soundboard. Viser 350 Mo par poste, moins de 5 % du CPU total à l’émission, 8 % à la réception et moins de 5 % de perte de cadence du jeu.
4. **Voix.** Le banc enregistre le micro et la sortie système. Obtenir l’accord des participants avant de démarrer et garder les enregistrements locaux. Comparer les WAV brut et traité dans les [six situations de la recette audio](04-media.md). Utiliser [le banc audio](../prototypes/audio/LISEZ-MOI.md) pour comparer les deux traitements si l’écho persiste.

Les mesures des anciens bancs restent historiques. À l’intégration 3D, la crête lissée de chaque voix est déjà atomique dans `crates/audio/src/salon.rs`. La recherche par identifiant de `niveau_personne` prend encore un verrou dans `crates/audio/src/lib.rs`. Éviter cette recherche dans le fil audio temps réel.
