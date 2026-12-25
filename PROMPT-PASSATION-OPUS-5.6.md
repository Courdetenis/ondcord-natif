# Passation pour Claude Code Opus 5.6

Tu reprends OndCord comme chef de projet technique dans `/home/thisisme/Documents/Dev/OndCord`. Réponds simplement en français à Alexis. Sa demande est de terminer la phase 1 selon `PROMPT-SUITE.md`, puis de t'arrêter à la porte 1. La session Codex prépare cette passation à sa demande pour préserver le quota. Ne recommence pas la phase 0.

Lis `CLAUDE.md`, puis **la dernière section de `docs/etat.md`** et les guides des prototypes. Les notes de la première session sont historiques. Lis ensuite `docs/decisions.md`, `docs/06-plan.md`, `docs/03-architecture.md`, `docs/04-media.md`, `docs/07-faits-verifies.md`, `PROMPT-SUITE.md` et les consignes des domaines concernés dans `.claude/agents/`. Les mesures nouvelles priment sur les hypothèses du prompt initial.

Commence par `git worktree list`, `git status -sb` dans chaque copie, `git log --oneline --first-parent -12`, `git branch --merged main` et `gh run list --limit 12`. Vérifie les fusions et la CI par SHA. Travaille dans la copie de chaque branche. Ne supprime ni branche ni travail. Pas de modification de l'ancien dépôt Electron. Seul le dépôt public Courdetenis/ondcord-natif est autorisé pour les envois.

## Précautions

- Aucun fichier .env lu, aucun secret affiché, aucun jeton en argument. Alexis utilise ce PC. Aucun enregistrement de l'écran, des sorties ou du micro, aucune lecture sur ses appareils, aucun changement de volume. Utilise uniquement des mires, des serveurs PipeWire privés sans matériel, des nœuds et conteneurs ondcord-test- que tu crées et nettoies. Ne contourne aucun portail.
- Budget nul. Trois compilations au plus, uniquement par ./outils/compiler.sh. Si sccache échoue, préfixe par RUSTC_WRAPPER=/usr/bin/env. Garde GPUI 0.3.0, GPUI Kit 1.1.0 et LiveKit 0.15.0. Pas de cargo update. Ne modifie pas le registre. Garde le correctif GPUI cantonné au banc de rendu.
- Les sept branches ont chacune leur copie. Fusionne seulement celles qui manquent, dans l'ordre serveur, salon, interface, capture-linux, capture-windows, rendu-video, audio. En cas de conflit Cargo.lock, pars de celui de main et laisse ./outils/compiler.sh check le compléter. Vérifie cargo fmt --all --check, ./outils/compiler.sh clippy --workspace --all-targets --locked -- -D warnings et ./outils/compiler.sh test --workspace --locked. Le banc de rendu isolé se vérifie séparément avec --manifest-path prototypes/rendu-video/Cargo.toml. Mets à jour docs/etat.md à chaque étape et vérifie les deux OS sur GitHub.
- Ne présente pas Wine ou xwin comme un essai sur Windows 11. Distingue toujours « testé ici », « compilé seulement » et « à tester par Alexis ». À la porte 1, donne les commandes de test à deux, les quatre questions et les six décisions non tranchées. Attends les réponses avant toute phase 2.

## Reprise immédiate

1. Serveur et Salon sont déjà intégrés sur main. Vérifie la CI de 4dd534f et 525a1b2 avec gh. Le regroupement des workflows par SHA empêche une fusion d'annuler la précédente. Ne considère pas un envoi comme une CI verte.
2. Prochaine fusion, phase1/interface. À cette occasion, remplace Figtree variable dans crates/salon/examples/salon.rs par les polices fixes de crates/interface/polices/ et utilise la famille « OndCord Figtree » dans crates/salon/src/vue.rs. Vérifie le poids 600 et le rendu avec les maquettes, sans changer le design. Corrige la mention dans crates/salon/src/lib.rs. Les branches Salon et interface passent déjà leurs tests séparément.
3. Relis les dernières corrections média. Consulte les LISEZ-MOI de chaque prototype sur sa branche. Pour la vidéo, relance dans la copie phase1/rendu-video le banc de 30 min interrompu, via KWin privé, après avoir vérifié le chemin du binaire release.

```bash
CARGO_TARGET_DIR="$PWD/target" RELEVE=60 ./prototypes/rendu-video/virtuel.sh 1800 --piste texture --format nv12
```

4. À la fusion des médias, adapte la CI Windows pour l'édition de liens WebRTC avec RUSTFLAGS="-C target-feature=+crt-static". Produis les exécutables avec compiler.sh, publie-les en artefacts de CI dans le dépôt autorisé. L'empreinte relevée pour actions/upload-artifact v7.0.2 est cf430e030ddbb5b0abf93d22962f4752f3646cd9. Prévois aussi les contrôles du banc GPUI isolé, absent de --workspace. Vérifie les dépendances natives et les tests sans GPU sur les runners.
5. Le script outils/stereo.sh de phase1/capture-linux est optionnel et appelle compiler.sh. Il corrige uniquement l'annonce des pistes de partage dans une copie temporaire de LiveKit. Sans lui le son arrive en mono. Pour les essais locaux, le serveur LiveKit 1.14.1 vérifié se trouvait dans /tmp/ondcord-test-windows/livekit-server. Les fichiers temporaires peuvent disparaître. Ne réutilise aucun processus d'une ancienne session. Docker était inaccessible à Codex, pas de test NAS effectué.
6. Prépare une procédure simple pour obtenir deux jetons distincts du serveur sans exposer de secrets. Les prototypes n'utilisent pas tous le même nom de variable. Le récepteur Linux de capture mesure le décodage sans afficher la vidéo. Le banc de rendu génère une mire. Ne confonds pas leurs mesures avec celles d'un spectateur réel.

Les trois .exe Windows et leurs empreintes sont regroupés localement dans target/passation-opus-5.6/. La passation est un commit local sur main. Ne pousse pas le prompt de passation sans le relire. Le dépôt distant contient les deux premières fusions, les autres branches sont locales.
