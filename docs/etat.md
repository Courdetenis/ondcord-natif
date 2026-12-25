# État du projet

Mis à jour le 25 décembre 2026.

## Fait

- Phase 0 : espace de travail Cargo, contrats `crates/protocole` et `crates/media-api` avec leurs implémentations factices, intégration continue.
- Rust 1.100.0 épinglé dans `rust-toolchain.toml`.

| Vérification | Niveau de preuve |
|---|---|
| Clippy et tests sous Linux | testé ici |
| Le SDK LiveKit contient NVENC et VAAPI sous Linux (`CUDA_HOME` réglé par `outils/compiler.sh`) | compilé seulement |
| Compilation Windows depuis Linux avec `cargo-xwin` 0.25.0, WebRTC et GPUI compris | compilé seulement |

## En cours

Phase 1 : cinq prototypes, plus `interface` (thèmes et composants) et `bonhommes` (vue Salon).

## Prochaine étape

Relire et fusionner les branches de la phase 1, puis porte 1.

## Commandes utiles

```bash
./outils/compiler.sh clippy --workspace --all-targets -- -D warnings
```

```bash
XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin ./outils/compiler.sh xwin build --target x86_64-pc-windows-msvc -p ondcord
```

Docker sans rouvrir la session : `echo 'docker ps' | newgrp docker`.

## Machine

Ryzen 7 5700X, 32 Go, RTX 3060 Ti (pilote 620.85.02), KDE Plasma sous Wayland, PipeWire 1.6.12. Pas de machine virtuelle Windows.
