# Passation à Claude Opus 5.6 — OndCord Astra

Tu reprends OndCord dans C:\Users\Thisisme\Documents\Dev\ondcord-natif, branche locale macos sur Windows. Commence par git status et git log -5. Garde les modifications présentes. Ne publie rien.

## Demande prioritaire d’Alexis

« Le but c'est que là je puisse utiliser l'application avec ce nouveau design. »

Intègre Astra dans le client réel lancé par cargo run -p ondcord. Il doit pouvoir se connecter avec son compte, discuter, rejoindre un appel et retrouver ses amis avec le nouveau design. Les exemples séparés servent de bancs de test. Livre aussi un exécutable Windows utilisable avec son chemin et sa commande. Conserve les données, réglages, compatibilité serveur et fonctions existantes.

## Point de reprise

Le développement a été arrêté à la demande d’Alexis au seuil de 7 % hebdomadaire. Seule la lecture du code d’intégration avait commencé. Aucune intégration Astra dans le vrai client n’a été effectuée. L’alpha 0.5 conserve son thème et son ancien salon.

- 5fd19da importe le design et les références. dbd9f35 ajoute les prototypes et les tests. 7bfa030 termine la mise en forme.
- Lis le prompt original C:\Users\Thisisme\Downloads\prompt-astra.md, AGENTS.md, le début de docs/etat.md, docs/06-plan.md et docs/09-animation.md. Consulte reference/index.html et les 57 maquettes JPG, en privilégiant la version Astra sur les anciens PNG. Les anciennes passations concernent une direction artistique antérieure.
- L’archive originale est dans C:\Users\Thisisme\Downloads\ondcord-astra.zip. Les rôles d’agents extraits se trouvent localement dans target/ondcord/.codex/agents. Ne nettoie pas target avant d’avoir conservé les fichiers utiles. Les consignes initiales demandent cinq agents maximum, un seul niveau. Les décisions réversibles vont dans docs/decisions.md.

## Ordre de travail conseillé

1. Lance le vrai client pour établir un point de comparaison. Examine crates/ondcord, crates/interface/src/theme.rs et palette_astra dans crates/interface/examples/galerie.rs. Porte les couleurs, polices, espacements et composants vers le thème partagé. Vérifie les modes clair et sombre, le contraste, les discussions, la liste des salons, le vocal et la soundboard. Compare les captures 1440 × 900 aux maquettes 01, 02 et 10 puis aux autres écrans concernés.
2. Dans crates/scene3d, seul le moteur de mouvement est en bibliothèque. Le rendu wgpu vit dans examples/salon/{main.rs,scene.rs,salon.wgsl,fenetre.rs}. Extrais le rendu hors écran réutilisable en gardant la fenêtre winit dans l’exemple. Étudie crates/rendu-video et prototypes/rendu-video pour la présentation GPU dans GPUI. Évite la lecture CPU par image, les PNG en temps réel et toute fenêtre de salon séparée.
3. Le chemin réel passe par crates/interface/src/ecrans/vocal/mod.rs puis crates/salon/src/vue.rs. Réutilise les abonnements Mesure, set_personnes, niveau, set_decor et animer. Garde un Mouvement par identité stable, utilise les vrais niveaux audio et les états micro, gère les arrivées, départs, reconnexions, le salon vide et dix personnes. Supprime les voix et gestes scénarisés du chemin réel. Garde noms, indicateurs, réglages du personnage, changement de décor, partage et webcam. Suspends le rendu quand la vue est invisible. Conserve un repli tant que le nouveau rendu ne couvre pas les fonctions de l’ancien.
4. Le prototype utilise des formes projetées avec éclairage en shader, pas les maillages complets. Améliore sa fidélité avec reference/ondavatar.js, ondvie.js et ondpieces.js. Aucun JS ni webview dans le client. N’annonce pas les 11 familles ou les 5 pièces comme terminées. Demande à Alexis avant changement de design, abandon de fonction, dépense ou publication.
5. Compile, lance, inspecte et corrige le vrai client. Mesure les performances, vérifie le retour après réduction et les appels réels si accessibles. Ne touche pas au NAS sans accès autorisé. Documente ce qui est testé, compilé ou encore à vérifier. Fais les commits locaux en français, mets docs/etat.md à jour et donne les commandes de lancement. La porte 1 reste ouverte, aucune validation utilisateur acquise.

## Preuves et commandes

Sous Windows, 52 tests média et serveur réussis, plus un test comparant 1 365 images du mouvement avec un écart inférieur à 0,02. Clippy strict sur scene3d. La fenêtre autonome a produit zéro image pendant 2,02 secondes de réduction, environ 30 i/s lors du dernier essai. Les 60 i/s au premier plan restent à démontrer. Pas de validation Linux, NAS extérieur, enceintes ni jeu 1080p60. Docker Compose vérifié avec secret factice, moteur Docker indisponible. Voir docs/essais-astra.md.

Captures dans docs/images/astra. Animation locale dans target/salon-anime.png, régénérable avec --captures. La galerie Windows a été capturée en fenêtre, son mode sans fenêtre a échoué faute de HeadlessRenderer.

    cargo run -p ondcord
    cargo run -p interface --example galerie
    cargo run -p scene3d --example salon -- 5
    cargo run -p scene3d --example salon -- 5 --essai
    cargo run -p scene3d --example salon -- 5 --captures
    cargo test -p scene3d --lib
    cargo clippy -p scene3d --all-targets -- -D warnings

Les commandes du client réel restent à vérifier après intégration. Pour la compilation finale, vérifie aussi le script outils/stereo.sh et la CI du dépôt afin de préserver le son stéréo.
