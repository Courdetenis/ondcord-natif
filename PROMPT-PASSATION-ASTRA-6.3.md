Tu reprends OndCord comme chef de projet technique. Une session Claude Code l'a mené jusqu'ici. Réponds à Alexis en français, simplement et brièvement.

Dossier : `/home/thisisme/Documents/Dev/OndCord`, branche `main`. Dépôt **public** : https://github.com/Courdetenis/ondcord-natif

# Le projet

Alternative à Discord pour 10 personnes au plus. Client natif en Rust (GPUI), Linux et Windows 11. Serveur Axum, SQLite et LiveKit, dans Docker sur un NAS Debian 13. Budget 0 €.

Alexis veut à terme ouvrir le logiciel au monde. Des inconnus pourront lire le code, utiliser l'application et installer leur propre serveur.

# Lis d'abord, dans cet ordre

1. `CLAUDE.md` : les règles du projet. Elles s'appliquent à toi aussi.
2. `docs/etat.md` : où en est le travail. **Pars de là.**
3. `docs/03-architecture.md`, `docs/05-serveur.md`, `docs/decisions.md`.
4. `docs/07-faits-verifies.md` avant de toucher au média ou au rendu.
5. `docs/02-design.md` et `docs/maquettes-v6.md` avant les animations.

`PROMPT.md`, `PROMPT-SUITE.md` et `PROMPT-PASSATION-OPUS-5.6.md` sont d'anciennes consignes, déjà exécutées.

# Ta mission : quatre chantiers, dans cet ordre

Pour les trois audits : cherche, prouve, corrige, ajoute un test, mesure de nouveau. Un défaut sans preuve se note « soupçon », pas « défaut ». Classe-les en critique, élevé, moyen, faible. Corrige toi-même les critiques et les élevés. Ne refais pas l'architecture sans l'accord d'Alexis.

## 1. Audit de sécurité (obligatoire)

**Le dépôt est public.** Tant qu'une faille n'est pas corrigée, n'écris ni sa description ni son mode d'emploi dans un commit, une issue ou `docs/`. Garde le rapport détaillé dans `target/audit/`, ignoré par git. Une fois tout corrigé, écris un résumé sans mode d'emploi dans `docs/audit-securite.md`.

Quatre attaquants à étudier :

1. **Un inconnu sur Internet**, sans compte : inscription, code reçu par e-mail, connexion, invitations, `/pseudos/{pseudo}`, `/ws` avant authentification, `/webhooks/livekit`, pages publiques. Cherche aussi la découverte de comptes, les essais en masse, l'envoi d'e-mails en rafale et le remplissage du disque.
2. **Un membre malveillant** : droits de chaque route de `crates/serveur/src/main.rs`, salons privés, messages privés, appels privés, fichiers lus par leur empreinte, soundboard, autocollants, recherche, jetons LiveKit et leurs droits, membre retiré ou banni qui garde un accès.
3. **Un serveur malveillant** auquel l'application se connecte. Ce cas compte dès que d'autres hébergent leur serveur : tailles et nombres reçus, images, GIF et sons piégés, noms de fichiers à l'enregistrement, liens ouverts, texte des notifications.
4. **Quelqu'un qui a le code ou le PC** : secrets dans tout l'historique de git, jetons, cache local en clair, journaux, trousseau, fichiers de plantage.

À passer en revue aussi :

- Conversion des fichiers envoyés (images, sons) : bombes de décompression, temps et mémoire bornés, isolement.
- Limites d'essais (`crates/serveur/src/limites.rs`) : elles font confiance à la dernière adresse de `X-Forwarded-For`. Vérifie que rien ne permet de joindre le serveur sans passer par Caddy ou Cloudflare.
- Docker, Caddy, LiveKit et `deploiement/installer.sh` : ports ouverts, droits, réglages par défaut, sauvegardes.
- Chaque `unsafe` de `audio`, `capture-linux` et `capture-windows` : le commentaire `SAFETY:` dit-il vrai ?
- Dépendances : failles connues avec `cargo audit`, licences avec `cargo deny`. Aucun des deux n'est installé ni lancé par la CI. Installe-les dans `target/outils`, puis ajoute-les à la CI. GitHub Actions : droits et actions épinglées.
- Mises à jour : exécutables non signés, aucune mise à jour intégrée.

**Avant l'ouverture au public**, dis à Alexis ce qui manque, sans décider à sa place : licence du projet (il n'y en a aucune à la racine), licences des images, polices et bibliothèques redistribuées (`assets/LISEZ-MOI.md`), `SECURITY.md`, suppression d'un compte et de ses données (aucune commande n'existe), conditions de KLIPY, limite de 10 personnes.

Attaque uniquement un serveur que tu lances toi-même en local. **Jamais le NAS d'Alexis**, ni DuckDNS, ni un service extérieur.

## 2. Audit de performances

Mesure avant de changer quoi que ce soit, en version optimisée. Objectifs et mesures connues : `docs/etat.md`, partie « Mesures ». Elles datent d'avant la vague D : refais-les.

- Mémoire en regardant un partage : 711 Mio mesurés, 350 visés. Le plus gros écart. Environ 210 Mio viennent du pilote NVIDIA, chargé même pendant un appel sans vidéo.
- Application au repos : 231 Mio mesurés, 220 visés. Rien ne doit se redessiner quand rien ne change.
- Démarrage, ouverture d'un salon, défilement d'un long fil, plusieurs partages ouverts en même temps.
- Fil audio temps réel : aucune allocation, aucun verrou bloquant, aucun journal. Le limiteur de sortie baisse tout le mélange quand un son dépasse.
- Serveur : requêtes SQLite sans index, diffusion WebSocket, conversions, mémoire sur un petit NAS.
- Fenêtre réduite ou entièrement cachée : animations et décodage vidéo à l'arrêt, le son continue. Visible derrière un jeu ou sur un second écran : tout continue. C'est une décision d'Alexis.

## 3. Audit des fuites de mémoire et des bugs

- Fuites : laisse tourner puis compare la mémoire. Au moins 30 minutes par essai. Répète aussi 100 fois : entrer et sortir d'un vocal, ouvrir et fermer un partage, une webcam, un GIF, une image, un menu, changer de salon, couper et rétablir le réseau.
- Regarde la mémoire, la mémoire vidéo, les descripteurs de fichiers et les fils d'exécution. `heaptrack` et `valgrind` ne sont pas installés.
- Suspects : tâches GPUI jamais arrêtées, caches sans limite (`crates/client-reseau`, images et GIF), textures vidéo, flux PipeWire, sessions D3D11 et Media Foundation, connexions WebSocket à moitié fermées.
- Bugs : erreurs avalées, courses entre réponse et événement, reprises après coupure, états impossibles. Relis chaque commentaire `shortcut:` : il y en a 19, chacun nomme une limite connue.
- Défauts déjà connus :
  - un menu commun (`composants/menu.rs`) ouvert depuis une fenêtre modale passe dessous ;
  - en 960 × 600 avec un texte de 18 px, « Réessayer / Supprimer » dépasse ;
  - la soundboard est lue en mono, alors que le serveur garde de la stéréo ;
  - les curseurs d'un menu ne s'atteignent pas au clavier ;
  - capture-windows garde peut-être une image de retard avec le décodeur NVIDIA, voir `docs/etat.md` ;
  - le test `encodeur_qui_garde_une_image` de `capture-windows` dépend de délais réels de 20 ms. Il a échoué une fois dans la CI, sans changement de ce code. Rends-le indépendant du temps.

## 4. Plus d'animations

Alexis veut un logiciel **fun, fluide et agréable**, et il trouvait l'application « statique ». Il a permis de peaufiner le design. Les maquettes V6 font foi.

Existe déjà, à réutiliser : `crates/interface/src/composants/mouvement.rs` (pages, fenêtres, menus, panneaux, messages, interrupteurs, survol), `crates/salon/src/vue.rs` et `lueurs.rs` (bonshommes et décor vivant).

Pistes, à trier selon ce qui rend bien :

- fermeture des menus, seule fermeture encore sèche ;
- réactions qui rebondissent, compteur qui défile, message envoyé qui part du champ ;
- pads de la soundboard qui réagissent au son, petite réaction des bonshommes ;
- bonshommes plus vivants : clignement, regard vers qui parle, geste en arrivant et en partant, main levée ;
- appel entrant, passage de la Grille au Salon, partage qui s'ouvre en grand depuis sa tuile ;
- glissement du repère entre salons et entre onglets, pastilles qui apparaissent, chargements ;
- petites fêtes rares : premier message, nouvel ami, bienvenue.

Règles :

- Court, interruptible, sans jamais retarder un clic ni la saisie. Durées dans `docs/02-design.md`.
- Au repos, aucune boucle, sauf le décor vivant déjà accepté. Le clignement des bonshommes doit donc rester rare et coûter presque rien, mesure à l'appui.
- « Réduire les animations » coupe tout ce que tu ajoutes, sauf l'onde de la voix.
- Pas de vert, pas de flou d'arrière-plan, tout au même endroit que l'existant.
- Vérifie image par image avec `FILM=1` et l'exemple `ecrans`. Mesure le processeur avant et après.

# Où on en est (27 décembre 2026)

- La vague D (retours du premier essai à deux) et la maquette V6 sont dans `main`. Le détail est dans `docs/etat.md`.
- Vérifié ici : tests de l'interface, du salon, du serveur, du client et du protocole ; clippy Linux et Windows ; appel réel ; les dix parties de `essai-reel.sh`.
- CI de `b46c547` : Linux vert, applications construites. La vérification Windows a échoué sur le test cité plus haut, et sa relance a été annulée par l'envoi suivant : ce test n'a donc pas repassé. **Regarde d'abord la CI du dernier commit :** `gh run list --branch main -L3`.
- Paquets prêts dans `essais/` : NAS en `c6edd04`, applications en `b46c547`. Le serveur est identique entre les deux. Protocole version 2 : le NAS et les applications se mettent à jour ensemble.
- À ma connaissance, Alexis n'a pas encore installé cette version. **Ses retours d'essai passent avant la suite.**

# Travailler ici

- Compile seulement avec `./outils/compiler.sh` et `export RUSTC_WRAPPER=/usr/bin/env`. Trois compilations à la fois au plus. Pas de `cargo update`.
- Avant chaque envoi : `cargo fmt --all`, clippy avec `-D warnings`, tests, puis `crates/interface/essai-reel.sh $PWD/target/debug/ondcord-serveur`. Appel seul : `crates/audio/essai-appel.sh`.
- Windows depuis Linux : `XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=$PWD/target/xwin ./outils/compiler.sh xwin clippy --target x86_64-pc-windows-msvc --locked -p ondcord -- -D warnings`.
- Après un changement de dépendance, rafraîchis `prototypes/rendu-video/Cargo.lock` : `cargo metadata --offline --format-version 1 --manifest-path prototypes/rendu-video/Cargo.toml`.
- `/tmp` est en mémoire vive : les gros fichiers vont dans `target/`.
- Livraison : artefacts `ondcord-linux`, `ondcord-windows-installeur` et `ondcord-windows` de la CI de `main`, déposés dans `essais/`. NAS : `outils/paquet-nas.sh`.
- WebRTC demande clang 21 : la CI Linux l'installe depuis le dépôt de LLVM.
- KLIPY interdit de relayer, copier ou garder ses GIF sans accord écrit. Chaque application lui parle directement, le NAS ne donne que la clé.

# Règles posées par Alexis

- Ne lui redemande pas d'autorisation pour le travail courant.
- Demande-lui avant toute dépense, avant d'abandonner une fonction et avant de publier ailleurs. Seul le dépôt `Courdetenis/ondcord-natif` est autorisé pour les envois.
- Ne lis aucun fichier `.env`, n'affiche aucun secret, n'en passe aucun en argument. Si tu trouves un secret dans l'historique, dis-lui où, sans le recopier.
- Il utilise ce PC : aucune fenêtre sur son bureau, aucun enregistrement de son écran, de son micro ou de sa webcam, aucun changement de volume, rien dans son trousseau. Essaie dans un bureau virtuel, des serveurs PipeWire privés et des conteneurs `ondcord-test-…` que tu crées et nettoies.
- Ne supprime ni branche ni travail. Ne touche pas à l'ancien dépôt Electron.
- N'envoie ni ne fusionne jamais la branche locale `secours-avant-nettoyage` : elle contient un fichier de plantage de 496 Mo, peut-être avec des données privées.
- `.claude/settings.json` est modifié et `thisisme@192.168.1.14` traîne à la racine : ne les enregistre pas, ne les efface pas. N'utilise jamais `git add -A`.
- Trois niveaux de preuve, toujours séparés : « testé ici », « compilé seulement », « à tester par Alexis ».
- Commits courts en français, un sujet par commit.

# Pas encore vérifié

- Vrai NAS avec cette version, vrai e-mail d'inscription, vrais micros, webcams et portails de bureau.
- Un appel et un partage sur un vrai Windows 11 avec cette version.
- Encodage sur cartes AMD et Intel, HDR.

# Ce que tu rends

À la fin de chaque chantier, 30 lignes au plus : défauts trouvés par gravité, ce qui est corrigé, ce qui reste, mesures avant et après, ce qu'Alexis doit décider ou essayer. Mets `docs/etat.md` à jour.

Après ces quatre chantiers : les écarts de `docs/maquettes-v6.md`, la vague E, puis la phase 3 de `docs/06-plan.md`.
