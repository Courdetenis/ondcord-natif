# Banc de rendu 1080p60

Sans option, ce programme ouvre le logiciel des essais de la porte 1. `regarder` affiche le partage d'un salon. Les options ci-dessous, avec ou sans le mot `banc`, lancent la mire.

Le banc génère une mire animée 1920 × 1080 à 60 images/s. La fenêtre initiale de 1280 × 720 comporte un panneau de discussion et un bouton superposé à la vidéo. Aucune capture du bureau, aucune piste sonore, aucun réseau. Les chiffres mesurent le rendu et la génération de la mire. Le décodage et la réception LiveKit restent à mesurer chez l'ami qui regarde un vrai partage.

## Recommandation

Essayer la **texture** sur Windows 11 avant toute intégration du correctif à l'application. Sous Wayland, cette piste donne la meilleure régularité des trois sur l'essai court. Elle permet à GPUI de dessiner directement le bouton et les coins. La surface native est la plus économe en CPU sous Wayland mais demande un autre moteur sous Windows. Garder la piste image comme secours si l'import GPU échoue. Elle entre dans le budget de 8 % de CPU sur cette machine, avec moins de marge pour le décodage.

Le banc est un espace Cargo indépendant. Seul son manifeste applique le correctif à `gpui_renderer_wgpu` et `gpui_renderer_d3d11` 0.3.0. Les sources sont dans `correctif/`, la différence avec les versions publiées dans `correctif/texture-externe.patch`. Le reste d'OndCord utilise les paquets publiés. Les commandes ci-dessous partent de la racine du dépôt.

## Testé ici

KDE Wayland, Ryzen 7 5700X, RTX 3060 Ti, profil release. Essais de 20 secondes en série, le 25 décembre 2026. La mire NV12 est générée sur le GPU pour les deux premières pistes, en mémoire centrale pour la dernière. Le CPU est exprimé en pourcentage de la machine entière, génération comprise. GPU désigne l'occupation SM du processus lue par `nvidia-smi pmon` pendant 15 secondes. Le compteur est arrondi et la fréquence de la carte varie.

| Piste | CPU | GPU | RSS (Mio) | Montrées / générées | Latence médiane / p99 | Intervalles ≥ 25 ms |
|---|---:|---:|---:|---:|---:|---:|
| Sous-surface Wayland | 0,08 % | 0,1 % | 193 | 1 199 / 1 201 | 7,1 / 10,2 ms | 3 |
| Texture GPUI | 0,31 % | 3,5 % | 195 | 1 201 / 1 202 | 9,0 / 12,8 ms | 0 |
| Image recopiée | 2,75 % | 0,0 % | 214 | 1 200 / 1 202 | 10,1 / 15,7 ms | 6 |

La latence part de la fin de la génération et s'arrête à la présentation confirmée par Wayland. Les images encore en vol à l'arrêt figurent dans les pertes. KWin a explicitement écarté une image de la piste native et aucune des deux autres. La charge GPU de KWin, qui inclut le reste du bureau, était respectivement de 8,6 %, 5,6 % et 6,7 %. La surface native livre ses images au compositeur sans redessiner toute la fenêtre. La position et la taille de la vidéo y sont synchronisées sur deux surfaces différentes.

Le test hors écran lit seulement la fenêtre synthétique de GPUI. Il contrôle les couleurs, un coin arrondi et le clic sur le bouton pour les textures DMA-BUF NV12, BGRA, les textures alimentées depuis le CPU et les images recopiées. La sous-surface native échappe à ce test.

### Reproduire sous Linux

```bash
banc=prototypes/rendu-video
./outils/compiler.sh build --release --locked --manifest-path "$banc/Cargo.toml"
./outils/compiler.sh test --locked --manifest-path "$banc/Cargo.toml" -- --include-ignored
for piste in native texture image; do
  "$banc/mesurer.sh" 20 --piste "$piste" --format nv12
done
RELEVE=60 "$banc/mesurer.sh" 1800 --piste texture --format nv12
```

Le test graphique demande Vulkan avec export DMA-BUF. Le script de mesure utilise KWin et NVIDIA. Sans ces compteurs, lancer directement le binaire, par exemple pour contrôler la réduction et le redimensionnement de la fenêtre.

```bash
programme=prototypes/rendu-video/target/release/proto-rendu-video
"$programme" --piste texture --redimensionner --duree 15
"$programme" --piste texture --masquer 5 --duree 15 --releve 3
```

## Compilé seulement

Windows x86-64 MSVC depuis Linux, en release, avec les shaders D3D11 précompilés du cache local. Une compilation croisée en mode debug sans shaders utilise des fichiers vides. Sur Windows, le script de compilation de GPUI utilise le SDK et `fxc.exe`. Seules les pistes texture et image ont une implémentation Windows.

## À tester par Alexis

Sur Windows 11, depuis Git Bash avec Rust et le SDK Windows installés, ou directement avec le fichier `.exe` fourni :

```bash
./outils/compiler.sh build --release --locked --manifest-path prototypes/rendu-video/Cargo.toml
programme=prototypes/rendu-video/target/release/proto-rendu-video.exe
"$programme" --piste texture --format nv12 --duree 1800 --releve 60
"$programme" --piste texture --format cpu --duree 60
"$programme" --piste image --duree 60
```

Pendant l'essai, cliquer sur le bouton, vérifier le compteur, les coins et l'alignement pendant le redimensionnement, puis réduire et restaurer la fenêtre. Relever le CPU et la RAM par minute, ainsi que l'occupation GPU dans le Gestionnaire des tâches. Sous Windows, le compteur mesure les images remises à GPUI. Il ne confirme pas leur arrivée sur l'écran.

## Essai de 30 minutes

Fait le 26 décembre 2026 dans un KWin virtuel, piste texture en NV12, pendant que d'autres compilations tournaient. 108 015 images générées, 107 237 montrées, 778 perdues (0,7 %). CPU de 0,20 à 0,31 % de la machine. La RAM résidente passe de 233 à 252 Mio, stable sur les six dernières minutes. La mémoire propre au processus reste à 56 Mio du début à la fin : pas de fuite visible.

Dans KWin virtuel, le redimensionnement continu sur 8 secondes a donné 475 images montrées sur 483 générées en natif, 436 sur 484 en texture et 420 sur 483 en image. La piste native garde un avantage pendant ces changements de taille. Le test de réduction de la texture a confirmé zéro image générée et zéro dessin pendant les six dernières secondes. Les essais virtuels ne mesurent pas la latence d'un écran physique.

Pour refaire l'essai hors du bureau, depuis la racine après la compilation release ci-dessus, avec KDE, dbus-run-session et NVIDIA :

```bash
RELEVE=60 ./prototypes/rendu-video/virtuel.sh 1800 --piste texture --format nv12
```

Dans la copie de travail où la compilation a utilisé le dossier cible commun, précéder la commande de `export CARGO_TARGET_DIR="$PWD/target"`. Le script utilise un dossier temporaire, une session D-Bus et un compositeur virtuel distincts, puis les ferme.
