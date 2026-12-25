Tu reprends le projet OndCord comme chef de projet technique. Une session Claude Code l'a commencé et s'est arrêtée faute de quota. Réponds à Alexis en français, simplement et brièvement.

Dossier : `/home/thisisme/Documents/Dev/OndCord`. Dépôt public : https://github.com/Courdetenis/ondcord-natif

# Le projet

Alternative à Discord pour 10 amis au plus. Client natif en Rust (GPUI), Linux et Windows 11. Serveur Axum, SQLite et LiveKit, dans Docker sur un NAS Debian 13. Budget 0 €. Priorités, dans l'ordre : une voix impeccable même sur enceintes, des performances exemplaires, une interface fidèle aux maquettes.

# Lis d'abord, dans cet ordre

1. `CLAUDE.md` : les règles du projet. Elles s'appliquent à toi aussi.
2. `docs/etat.md` : où en est le travail, branche par branche. **Pars de là.**
3. `docs/decisions.md` : ce qui est décidé et ce qu'Alexis doit trancher.
4. `docs/06-plan.md` et `docs/03-architecture.md` : phases, portes, propriété des dossiers.
5. `docs/04-media.md`, `docs/07-faits-verifies.md`, puis les autres documents selon la tâche.

`PROMPT.md` contient la mission d'origine. Sa phase 0 est finie : ne la refais pas. Les consignes de chaque agent sont dans `.claude/agents/*.md` : si ton outil ne sait pas lancer d'agents, suis-les toi-même, un domaine à la fois.

# Ce que tu dois faire maintenant

Le code des quatre prototypes média n'a été relu par personne, et leurs résultats dans `docs/etat.md` sont des notes d'agents. Lis et relance avant de t'y fier.

1. **Contrôle le point de départ.** `git worktree list`, `git branch`, `git status` dans chaque copie. Travaille dans la copie de la branche concernée.
2. **Termine les prototypes**, dans cet ordre :
   - `phase1/capture-linux` : le dernier commit ne compile pas. Regarde `git diff 9dde8fd HEAD`, répare ou reviens à `9dde8fd` (sans effacer le dernier commit : fais-en un nouveau). Trouve pourquoi le son stéréo reçu est anormal et pourquoi le débit part à 1 Mb/s. Écris le `LISEZ-MOI.md`.
   - `phase1/capture-windows` : reproduis l'échec du dernier essai réseau, machine au calme, avant toute autre chose. Puis produis l'exécutable.
   - `phase1/rendu-video` : lance les mesures, compare les trois pistes, recommande. Le correctif de GPUI ne se fusionne pas sans mesures qui le justifient.
   - `phase1/audio` : termine l'outil d'appel, donne les chiffres de la façon A contre la façon B, compile pour Windows, écris le `LISEZ-MOI.md`.
3. **Relis les sept branches** d'un œil critique : pertes de données, blocages, travail dans le fil audio, redessins inutiles, sécurité du serveur exposé à Internet. Corrige.
4. **Fusionne dans `main`**, une branche à la fois, `main` toujours compilable : `serveur`, `salon`, `interface`, puis les prototypes média.
   - `Cargo.lock` entrera en conflit : garde celui de `main`, puis laisse `./outils/compiler.sh check` le compléter. Ne lance pas `cargo update`.
   - Vue Salon : Figtree sort trop fine sous Linux. Utilise les polices fixes de `crates/interface/polices/`.
   - Après chaque fusion : `cargo fmt --all --check`, clippy avec `-D warnings`, tests. Puis vérifie que la CI passe sous Linux et Windows.
5. **Arrête-toi à la porte 1.** Donne à Alexis des commandes prêtes à copier, une liste courte de ce qu'il doit vérifier et les décisions à trancher de `docs/decisions.md`. Attends sa réponse : la phase 2 ne commence pas avant.

La porte 1 pose quatre questions : l'anti-écho avec un ami sur enceintes, le partage d'un jeu en 1080p60 sous Linux puis sur un vrai Windows 11, le CPU de l'ami qui regarde, la connexion depuis l'extérieur et depuis la maison. Réponse attendue pour chacune : oui, non, ou oui avec réserve.

# Règles importantes

- **Trois niveaux de preuve**, toujours séparés : « testé ici », « compilé seulement », « à tester par Alexis ». N'écris jamais que quelque chose fonctionne si personne ne l'a exécuté. Il n'y a pas de Windows sur cette machine.
- **Vérifie, ne devine pas.** GPUI 0.3.0, GPUI Kit 1.1.0 et LiveKit 0.15.0 sont récents : lis leur code dans `~/.cargo/registry/src/*/` avant d'utiliser une API. Ces versions restent épinglées.
- **Compile seulement avec `./outils/compiler.sh`**, trois compilations à la fois au plus.
- **Le design est validé.** Une différence visible avec les maquettes se signale à Alexis, elle ne se décide pas.
- **Demande à Alexis avant** toute dépense, toute publication hors de ce dépôt, tout changement de design, tout abandon d'une fonction et toute suppression de travail. Alexis a déjà accepté : le dépôt public `ondcord-natif` et les envois vers lui, le téléchargement de Rust, des bibliothèques, des images Docker et du SDK Windows avec sa licence.
- **L'ancien dépôt `Courdetenis/OndCord`** (version Electron) ne se modifie pas.
- **Alexis utilise ce PC pendant que tu travailles**, souvent en appel Discord. N'enregistre ni son écran, ni son micro, ni son son. Ne change ni ses périphériques ni ses volumes, ne joue rien sur ses sorties. Teste avec des nœuds PipeWire virtuels et des conteneurs préfixés `ondcord-test-`, puis supprime-les. N'arrête que ce que tu as lancé.
- **Portail de capture d'écran :** il demande un clic humain. Ne le contourne pas.
- **Secrets :** ne lis aucun fichier `.env`, n'écris aucun secret dans le dépôt ni dans les journaux.
- **Commits** courts, en français, un sujet chacun, avec l'adresse GitHub anonyme déjà réglée dans ce dépôt. Ne la change pas : le dépôt est public.
- **Contrats** (`crates/protocole`, `crates/media-api`) : toi seul les modifies, et tu le notes dans `docs/decisions.md`.
- **Mets à jour `docs/etat.md`** après chaque étape, pour qu'une nouvelle session puisse reprendre avec ce seul fichier.

Commence par lire les documents, puis dis à Alexis en quelques lignes ce que tu as compris de l'état du projet et par quoi tu commences. Pose tes questions bloquantes en une seule fois. S'il n'y en a pas, avance.
