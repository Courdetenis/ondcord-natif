# État du projet

Mis à jour le 25 décembre 2026.

## Fait

- Dépôt git créé, dossier de départ dans le premier commit. Les fichiers cachés du zip (`.claude/`, `.gitignore`, `.worktreeinclude`) manquaient et ont été remis.
- Documents et 20 maquettes lus.
- Environnement vérifié (ci-dessous).

## Bloqué, en attente d'Alexis

- Installation des paquets manquants (mot de passe `sudo` nécessaire).
- Choix du dépôt GitHub : `Courdetenis/OndCord` existe déjà, public, avec l'ancienne version Electron. Rien n'y a été poussé.
- Accord pour les téléchargements, dont le SDK Windows utilisé par `cargo-xwin` (licence Microsoft).

## Environnement

| Élément | État |
|---|---|
| Processeur, RAM, disque | Ryzen 7 5700X, 32 Go, 780 Go libres |
| Carte graphique | RTX 3060 Ti, pilote 620.85.02 |
| Bureau | KDE Plasma, Wayland |
| PipeWire | 1.6.12 |
| `gh` | connecté, droits `repo` et `workflow` |
| Rust, `sccache`, `mold`, `cmake`, `nasm` | absents |
| Docker | 29.10.2 installé, service arrêté, utilisateur hors du groupe `docker` |
| `docker compose`, `docker buildx` | absents |
| CUDA (`cuda.h`), en-têtes NVENC | absents |
| Machine virtuelle Windows | ni QEMU ni libvirt installés |

Versions confirmées sur crates.io : `gpui` 0.3.0, `gpui-kit` 1.1.0, `livekit` 0.15.0, `webrtc-sys` 0.4.2.

## Prochaine étape

Phase 0 : espace de travail Cargo, `crates/protocole`, `crates/media-api`, implémentations factices, intégration continue, essai de `cargo-xwin`. Ensuite, la phase 1.
