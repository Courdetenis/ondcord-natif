# Faits vérifiés

Relevés le 25 décembre 2026 dans le code ou la documentation officielle. À revérifier avant toute montée de version.

## GPUI 0.3.0

- `surface()` et `SurfaceSource` ne sont compilés que pour macOS et iOS (`src/elements/surface.rs`). Pas d'affichage direct de texture vidéo sous Windows et Linux.
- `Window::paint_image` existe sur toutes les plateformes.
- Bibliothèque jeune : changements incompatibles possibles avant la 1.0.

## GPUI Kit 1.1.0

- Épingle `gpui` à `=0.3.0`. Dépendre de `gpui-kit` et ne pas ajouter une autre version de GPUI.
- Trois couches : `gpui-base` (comportement sans style), `gpui-component` (style complet), `gpui-kit` (l'ensemble).
- Fournit deux skills pour agents, `gpui-kit` et `gpui-kit-design-guides`. Installation : `npx skills add longbridge/gpui-kit`. Les lire avant d'écrire de l'interface. Nos maquettes passent avant ses guides de design.

## SDK Rust LiveKit 0.15.0

- Rust 1.97.1 dans son `rust-toolchain.toml`.
- Encodage matériel Linux : NVENC et VAAPI. NVENC n'est compilé que si `cuda.h` est trouvé (`CUDA_HOME`, sinon `/usr/local/cuda`) ; VAAPI que si `libva` est trouvé. Sinon, la compilation réussit sans encodage matériel, avec un simple avertissement. **Lire ces avertissements.**
- Windows : aucun encodeur ni décodeur matériel dans `webrtc-sys/build.rs`.
- `LIVEKIT_PREFERRED_HW_ENCODER` choisit entre `nvenc` et `vaapi`.
- Images pré-encodées : `new_encoded`, `capture_encoded_frame`, `take_keyframe_request` dans `libwebrtc/src/video_source.rs`.
- `livekit-capture` 0.3.5 est annoncé comme un aperçu, pas prêt pour la production. Sa source d'écran encodée est GStreamer.
- `PlatformAudio` : sur ordinateur, l'anti-écho est toujours celui, logiciel, de WebRTC.
- APM utilisable seul, avec `process_reverse_stream` (`libwebrtc/src/native/apm.rs`).
- Aucune capture du son par processus sous Windows : à écrire avec la crate `windows`.
- Exemples utiles : `examples/screensharing`, `examples/local_video`, `examples/wgpu_room`.

## Windows

- `PROCESS_LOOPBACK_MODE` demande Windows build 20348 au minimum.
  https://learn.microsoft.com/windows/win32/api/audioclientactivationparams/ne-audioclientactivationparams-process_loopback_mode

## LiveKit serveur

- Version la plus récente relevée : v1.14.1.
- `rtc.udp_port` fait passer tout le média par un seul port. Ne pas définir `port_range_start` et `port_range_end` en même temps.
- `rtc.use_external_ip: true` découvre l'IP publique par STUN.
- https://docs.livekit.io/transport/self-hosting/ports-firewall/

## Claude Code

- Sous-agents avec `isolation: worktree` : chacun a sa copie du dépôt.
- Par défaut, un worktree part de la branche par défaut du dépôt distant. `worktree.baseRef: "head"` dans `.claude/settings.json` le fait partir du commit local : c'est réglé ici.
- Un sous-agent isolé charge les instructions de la conversation principale, pas celles de son worktree.
- Les équipes d'agents (`CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS`) sont expérimentales et ne séparent pas les fichiers entre coéquipiers. Elles restent désactivées ici.
- https://code.claude.com/docs/en/agents
- https://code.claude.com/docs/en/worktrees

## Moteur 3D de référence

- `reference/ondavatar.js` : moteur du créateur d'avatars d'un ami d'Alexis, utilisé avec son accord. three.js r160.
- `reference/ondvie.js` et `ondpieces.js` : la vie, les particules et les cinq pièces, écrits pour OndCord.
- Testé dans Chromium avec un rendu logiciel. La fluidité sur une vraie carte graphique n'a pas été mesurée.

## Non vérifié

À établir dans les prototypes, sans le présenter comme acquis :

- Qualité de l'anti-écho sur enceintes
- Coût du décodage logiciel 1080p60 sous Windows
- `cargo-xwin` avec WebRTC
- Coût du rendu `wgpu` de la fourrure à 10 bonshommes
- Accès au serveur depuis le réseau de la maison
- Prise en charge des raccourcis globaux par le bureau d'Alexis
