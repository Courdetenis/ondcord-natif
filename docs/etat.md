# État du projet

Mis à jour le 26 décembre 2026. L'historique des sessions précédentes est dans git.

## En bref

- **Phase 0 : finie.**
- **Phase 1 : les sept branches sont fusionnées dans `main`.** Les branches et leurs copies dans `.claude/worktrees/` sont conservées.
- **Porte 1 : à passer par Alexis**, avec [porte-1.md](porte-1.md). La phase 2 attend ses quatre réponses et les choix de [decisions.md](decisions.md).

## Niveaux de preuve

| Domaine | Testé ici | Compilé seulement | À tester par Alexis |
|---|---|---|---|
| interface | 23 tests, galerie comparée aux maquettes 01 et 10 | Windows | rien à cette porte |
| salon | 14 tests, rendu comparé à la maquette 19 avec les polices fixes | Windows | rien à cette porte |
| serveur | 7 tests, box simulée | | NAS réel, box, 4G |
| capture-linux | mire NVENC, PipeWire privé, chaîne complète avec LiveKit local | | portail, vrai jeu, raccourcis, VAAPI absent |
| capture-windows | 15 tests de calcul ; envoi réseau sous Wine avec une vidéo déjà encodée | capture, encodeur, WASAPI, raccourcis | tout, sur un vrai Windows 11 |
| rendu-video | trois pistes sous KDE Wayland, 4 tests | D3D11 | Windows 11 |
| audio | 6 tests, banc synthétique, appels sur nœuds virtuels | WASAPI | vraies enceintes, vrai ami |

## Mesures

Ryzen 7 5700X, RTX 3060 Ti. CPU en part de la machine entière.

| Quoi | Mesure | Objectif |
|---|---|---|
| Partage émis, mire 1080p60, son exclu, après fusion | 60 i/s, 8 Mb/s, 0,4 % CPU, **476 Mio** | 5 %, 350 Mo |
| Partage reçu et décodé, sans affichage | 60 i/s, 0 perte, latence médiane 18 ms, 0,4 % CPU, **574 Mio** | 8 %, 350 Mo avec affichage |
| Affichage par texture, 30 min, KWin privé | 60 i/s, 0,2 à 0,3 % CPU, 0,7 % d'images perdues, 252 Mio dont 56 propres (constants) | sans fuite en 30 min : tenu |
| Partage reçu, décodé et affiché par le logiciel d'essais, mire 1080p60 | 60 i/s, 0,9 % CPU, **711 Mio** dont 113 propres | 8 %, 350 Mo |
| Vue Salon seule à 5 | **212 Mio** | 220 Mo pour toute l'application |
| Double parole simulée, voix coupée de plus de 10 dB | façon A 26 %, B réglé 5 % du temps | |
| Écho après une hausse de volume de 12 dB, simulé | B réglé 5,7 s, B standard 0,7 s | |

**Les objectifs de RAM ne sont pas tenus.** À traiter en phase 2.

## Ce que la phase 1 a appris

- `ashpd` : GPUI impose `async-io`, incompatible avec la fonction `tokio` par défaut. Réglé dans le `Cargo.toml` racine. Chaque branche passait seule, la fusion l'a révélé.
- `libwebrtc.a` contient ses propres `pw_*` : appeler son initialisation avant libpipewire. Fait dans les deux prototypes Linux.
- Le SDK LiveKit 0.15.0 n'annonce pas la stéréo : le son du partage arrive en mono. `outils/stereo.sh` le corrige dans une copie temporaire.
- WebRTC sous Windows demande la bibliothèque C statique : réglé dans `.cargo/config.toml`.
- Sous Linux, deux connexions WebRTC en émission évitent les collisions SDP. En réception, garder la connexion unique, sinon pas de stéréo.
- Le décodeur NVIDIA du SDK garde une image de retard. capture-linux ajoute deux délimiteurs H.264 pour l'éviter. **capture-windows ne le fait pas** : à reprendre en phase 2.
- Le correctif de GPUI (`prototypes/rendu-video/correctif`) reste isolé dans le banc. L'intégrer à l'application demande l'accord d'Alexis, après l'essai sur Windows 11.

## Non expliqué

- capture-windows : un essai du 25 décembre n'a reçu aucune image. Jamais reproduit.
- capture-linux : une chute ancienne à 1 Mb/s et un son à −55 dB. Jamais reproduits.

## Défauts connus sous Windows

Vus sur la photo prise par la CI (Windows Server 2025, sans carte graphique) :

- la barre de titre du système s'affiche au-dessus de celle d'OndCord ;
- les titres ne prennent pas la police Bricolage Grotesque.

La CI ouvre la fenêtre et lit la liste des écrans et des fenêtres. Elle n'essaie ni le son, ni la capture, ni la réception.

## Machine

- Compiler : `./outils/compiler.sh`, jamais `cargo` directement. Si sccache échoue : `RUSTC_WRAPPER=/usr/bin/env`.
- Exécutables Windows : artefact `ondcord-essais-windows` de la CI de `main`. En local : `XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin ./outils/compiler.sh xwin build ...`.
- Docker, si le groupe n'est pas actif : `echo 'docker ps' | newgrp docker`.
- Le zsh d'Alexis a des alias d'une lettre : écrire les scripts dans un fichier lancé avec `bash`.
- Logiciel des essais : `prototypes/rendu-video/src/essais.rs` et `reception.rs`. Il lance `proto-audio` et `proto-capture-*` placés à côté de lui. `./outils/essais-linux.sh` pour Linux, la CI pour Windows.
- Paquet du NAS : `./outils/paquet-nas.sh`, installé par `deploiement/installer.sh`. Essayé dans une Debian 13 jetable avec DuckDNS simulé ; ni le vrai DuckDNS, ni un certificat, ni Cloudflare n'ont été essayés.
- `prototypes/jeton.sh` donne un jeton à un prototype lancé en ligne de commande.
