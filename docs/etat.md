# État du projet

Mis à jour le 25 décembre 2026, à l'arrêt de la session Claude Code (quota épuisé). Prompt de reprise : `PROMPT-SUITE.md`.

## En bref

- **Phase 0 : finie.** `main` compile et passe la CI sous Linux et Windows. Dépôt public : https://github.com/Courdetenis/ondcord-natif
- **Phase 1 : interrompue en cours de route.** Trois branches livrées, quatre prototypes inachevés. Rien n'est fusionné.
- **Porte 1 : pas encore présentée à Alexis.**

## Branches

Chaque branche a sa copie de travail dans `.claude/worktrees/` (`git worktree list`).

| Branche | État | Vérifié par le chef de projet |
|---|---|---|
| `phase1/interface` | livrée : thèmes, composants, galerie | 23 tests relancés, rendu comparé aux maquettes 01 et 10 |
| `phase1/salon` | livrée : vue Salon, avatars | 14 tests relancés, 6 rendus regardés, couleurs mesurées |
| `phase1/serveur` | livrée : jetons, diagnostic, `deploiement/` corrigé, guide NAS | 7 tests relancés, code et configuration relus |
| `phase1/capture-windows` | presque finie, dernier essai réseau raté | clippy Linux seulement, code non relu |
| `phase1/rendu-video` | trois pistes codées, aucune mesure rendue | clippy Linux seulement, code non relu |
| `phase1/audio` | banc hors ligne fait, outil d'appel en cours | clippy Linux seulement, code non relu |
| `phase1/capture-linux` | très avancée, **le dernier commit ne compile pas** (coupé en pleine modification de `salon.rs` ou `linux.rs`) ; repli : `9dde8fd`, non recompilé | non relu |

La relecture critique d'`interface`, `salon` et `serveur` avait commencé et n'a rien rendu : elle est à refaire.

## Ce que les prototypes ont montré

Notes de travail des agents, non revérifiées.

**audio**
- Réglage retenu sur signaux synthétiques : AEC3 avec `erle 8`, filtre de 30 blocs, masques ×3, réverbération 0,3. Le préfiltre maison ajoute peu et laisse plus d'écho : supprimé.
- Piège : `libwebrtc.a` contient ses propres fonctions `pw_*`, qui masquent libpipewire tant que WebRTC ne les a pas initialisées. Contourné dans `natif/pipewire.rs`.
- Reste : essai de l'appel sur nœuds virtuels et LiveKit local, chiffres A contre B, compilation Windows, `LISEZ-MOI.md`.

**capture-linux**
- Mire GPU 1080p60 encodée par NVENC : fonctionne. Exclusion du son d'OndCord : prouvée sur nœuds virtuels.
- Le décodeur NVIDIA du SDK garde une image de retard (`CUVID_PKT_ENDOFPICTURE` absent). Compensé à l'émission par un délimiteur H.264.
- Son du partage : la capture est stéréo, mais ce qui est reçu était anormal (tons vers −55 dB) avec le correctif stéréo. Cause non trouvée : c'était le travail en cours.
- Avec le son, le débit demandé par WebRTC tombe à 1 Mb/s au départ. Non résolu.
- Reste : mesures finales, essai GlobalShortcuts à confirmer, `LISEZ-MOI.md`.

**capture-windows**
- Aucun essai sur un vrai Windows. Sous Wine, avec une vidéo synthétique, un LiveKit local et un récepteur Linux : 1080p60, 6,4 Mb/s, 0 perte.
- Le tout dernier essai a échoué : 0 image reçue, aller-retour de 4,6 s, 148 images clés demandées. Cause inconnue ; la machine était très chargée, ce qui n'est pas une explication vérifiée.
- L'exécutable demande `RUSTFLAGS="-C target-feature=+crt-static"`. Sans lui, l'édition de liens avec WebRTC échoue.
- Le SDK LiveKit 0.15.0 n'annonce pas la stéréo : le son du partage arrive en mono. Une ligne à changer dans le SDK d'après l'agent.

**rendu-video**
- Trois pistes affichent la vidéo sous Linux. Le correctif de GPUI (source de texture dans les moteurs wgpu et D3D11) est dans `prototypes/rendu-video/correctif` et s'applique par `[patch.crates-io]` dans le `Cargo.toml` racine, commit `8c2fdc6`. Il n'est pas accepté.
- Reste : `mesurer.sh`, tableau CPU, GPU et RAM, essai de 30 minutes, recommandation, `LISEZ-MOI.md`.

## Mesures

| Quoi | Valeur | Source |
|---|---|---|
| Interface au repos | 0 rendu en 5 s (1 à un essai) | agent |
| Onde, deux personnes parlent | 16 à 28 rendus par seconde | agent |
| Exemple vue Salon, RAM résidente | 193 Mio à vide, 212 à 5, 220 à 10 | agent |
| LiveKit, prototype serveur, Caddy au repos | 58, 1,3 et 15 Mo de RAM | agent |

La vue Salon seule consomme déjà le budget de l'application entière (220 Mo en vocal à 5). À réduire en phase 2.

## Machine

Ryzen 7 5700X, 32 Go, RTX 3060 Ti (pilote 620.85.02), KDE Plasma sous Wayland, PipeWire 1.6.12. Pas de Windows ici, Wine présent.

- Compiler : `./outils/compiler.sh`, jamais `cargo` directement. `CUDA_HOME` y est réglé.
- Windows : `XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin ./outils/compiler.sh xwin build --target x86_64-pc-windows-msvc -p ondcord`
- Docker, si le groupe n'est pas encore actif dans la session : `echo 'docker ps' | newgrp docker`
- Le zsh d'Alexis a des alias d'une lettre (`g`, `c`) : écrire les scripts dans un fichier lancé avec `bash`.

## Reprise du 25 décembre, 20 h 57

Les huit copies étaient propres. Relecture du serveur, de Salon, de l’interface et des prototypes en cours. Les relevés ci-dessous remplacent les notes initiales quand ils portent sur le même essai.

- Linux, testé ici sur deux clients locaux, PipeWire privé sans matériel et mire NVENC. Compilation rétablie. Le SDK 0.15.0 mélange les tons 440 et 880 Hz à −18 dB sur les deux canaux. Avec l’annonce stéréo, chacun revient à −12 dB sur sa voie. À 1 s, demande de 5,17 Mb/s sans son et 4,89 avec son, puis environ 8 Mb/s. Les valeurs anciennes de −55 dB et 1 Mb/s ne sont pas reproduites. GlobalShortcuts v2 annoncé, session refusée sans identifiant.
- Windows, testé sous Wine sur mire et LiveKit local. L’échec à zéro image ne se reproduit pas. Windows 11 reste à tester.
- Rendu, essai court effectué sur les trois pistes. Mesure longue en cours. Le correctif reste isolé dans le banc.
- Audio, appels synthétiques locaux effectués, vérifications finales en cours.
- Serveur, 7 tests et Clippy passés après validation de l’origine WebSocket et limitation des journaux de refus. Interface, arrêt de l’onde en arrière-plan vérifié par test.
- Serveur fusionné localement, formatage, check, Clippy strict et tests de tout l’espace passés. CI à vérifier.
- Salon, 14 tests passés, un banc ignoré. Les identifiants en double ne prennent plus deux places. Fusion vérifiée localement avec formatage, check, Clippy strict et tests. Passer à Figtree fixe lors de la fusion interface.

## Point de reprise Codex du 25 décembre à 21 h 01

Passation demandée à l'approche du seuil de quota. Lire **PROMPT-PASSATION-OPUS-5.6.md**. Phase 1 en cours, porte 1 non franchie. Les sept copies sont conservées. Aucune modification des contrats. Les résultats suivants remplacent les notes de la première session.

| Branche et dernier commit local | Testé ici | Reste à faire |
|---|---|---|
| serveur a096526 | 7 tests, fusion c4a9c95, CI lancée sur 4dd534f | Vérifier CI, NAS et connexions réelles |
| salon f9fcc8a | 14 tests, fusion 525a1b2 poussée | Vérifier CI et polices avec interface |
| interface ecc1e97 | 23 tests et Clippy strict, onde arrêtée en arrière-plan | Prochaine fusion, mettre alors Figtree fixe dans Salon |
| capture-linux ce80744 | 3 tests, Clippy strict, NVENC, PipeWire privé, LiveKit local | Portail du jeu, raccourcis, mémoire, débit initial |
| capture-windows 590c8b0 | 15 tests, Clippy, Wine avec serveur local, 896 images envoyées en 15 s, 6,3 Mb/s et 0 % de pertes | Windows 11 matériel, panne antérieure non reproduite |
| rendu-video 28e39c4 | 4 tests, 3 pistes sur Wayland, texture à 0,31 % CPU global et 195 Mio sur 20 s | Reprendre les 30 min interrompues. Correctif GPUI isolé, aucun accord pour l’intégrer à l’application |
| audio 0689cd7 | 6 tests, 4 appels virtuels, 8 tirages par scène. Double parole simulée, voix hachée 26 % A contre 5 % B réglé | B conseillé, contrôler l’écho après hausse de volume et les enceintes réelles |

**Compilé seulement** sur cible Windows pour les fonctions matérielles. Les exécutables sont dans les copies respectives sous target/xwin/x86_64-pc-windows-msvc, en release pour capture-windows et debug pour audio. Les guides détaillent les essais. Aucun test natif Windows réalisé.

Sur Linux, deux connexions WebRTC en émission et une à la réception éliminent les collisions SDP observées et gardent la stéréo avec outils/stereo.sh. Deux essais de 12 s avec son, à la dixième seconde 60 puis 56 images décodées, 8,11 puis 7,28 Mb/s, zéro paquet perdu. Stéréo confirmée également sous Wine. Ni le débit de 1 Mb/s ni les −55 dB historiques ne sont expliqués. Les budgets RAM ne sont pas tenus. Aucune capture personnelle. Essais locaux arrêtés.

Les trois exécutables Windows sont aussi regroupés localement dans `target/passation-opus-5.6/` avec SHA256SUMS. Dernier état GitHub observé avant la passation, [serveur](https://github.com/Courdetenis/ondcord-natif/actions/runs/51840111838) et [Salon](https://github.com/Courdetenis/ondcord-natif/actions/runs/51840335891) en cours. Les cinq branches non fusionnées sont enregistrées localement. Reprendre par l'interface, aucune fusion laissée ouverte.

## Reprise Claude Code du 26 décembre 2026

- CI verte sous Linux et Windows pour 4dd534f (serveur) et 525a1b2 (Salon).
- Interface fusionnée, avec les polices fixes « OndCord Figtree » dans Salon. Testé ici : formatage, Clippy strict, tests de tout l'espace, rendu de Salon comparé à la maquette 19.
