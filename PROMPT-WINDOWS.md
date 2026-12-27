# Reprise d'OndCord sous Windows 11

Alexis a quitté Linux pour Windows 11 le 27 décembre 2026. Tu reprends OndCord comme chef de projet technique, en français et brièvement.

Lis `CLAUDE.md`, `docs/etat.md`, puis `PROMPT-PASSATION-ASTRA-6.3.md` : la mission et les règles sont là. Ce fichier-ci dit seulement ce que Windows change. Si Alexis a gardé `OndCord-a-emporter.zip`, demande-lui où il l'a mis : le dernier point d'avancement et les notes privées de l'audit de sécurité y sont. Ces notes ne vont jamais dans le dépôt, qui est public.

## Installer

1. Git pour Windows (il apporte Git Bash) et GitHub CLI, puis `gh auth login` : Alexis se connecte lui-même.
2. Rust avec rustup. La version est fixée par `rust-toolchain.toml`.
3. Visual Studio Build Tools, « Développement Desktop en C++ », avec le SDK Windows 11.
4. `git clone https://github.com/Courdetenis/ondcord-natif` dans un chemin court, par exemple `C:\Dev\OndCord`.

La machine de référence est `windows-latest` dans `.github/workflows/ci.yml`. Elle a aussi LLVM, CMake et Inno Setup : installe-les si une étape les réclame. Cette liste n'a pas été essayée sur un PC neuf.

## Ce qui change

- Compile dans Git Bash avec `./outils/compiler.sh`. Il s'y lance sans file d'attente : une compilation à la fois.
- Le serveur ne se teste pas sous Windows, la CI l'exclut : `--exclude ondcord-serveur`. `essai-reel.sh`, `essai-appel.sh` et `capture-linux` demandent Linux, donc la CI, WSL ou une machine virtuelle.
- `outils/paquet-nas.sh` demande Docker. Sans lui, utilise le dernier `ondcord-nas.tar.gz` gardé par Alexis.
- Linux reste pris en charge : une fonction n'est finie que si les deux plateformes l'ont.
- Les chemins `/home/thisisme/…` et `target/audit/` des autres documents désignent l'ancien PC.

## Ce que Windows permet enfin

La capture, l'encodeur, le son et les raccourcis de Windows n'ont jamais été essayés sur un vrai PC. Commence par là, avec Alexis : appel, partage avec le son du jeu, webcam, touche pour parler, notification cliquée. Reprends ensuite les audits.
