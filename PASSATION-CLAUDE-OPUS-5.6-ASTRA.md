# Passation Claude Opus 5.6 — OndCord Astra après intégration

Tu reprends le projet Windows dans C:\Users\Thisisme\Documents\Dev\ondcord-natif sur la branche locale macos. Développement arrêté au seuil demandé de 7 % restants sur cinq heures. La version précédente de cette passation est obsolète. Vérifie git status et git log -5, conserve les changements locaux. Aucun push.

## Priorité d’Alexis

« Le but c'est que là je puisse utiliser l'application avec ce nouveau design. »

Le commit 0214237 a intégré Astra DANS le vrai client. Continue depuis ce code. Ne repars ni du prototype ni de l’ancienne alpha. Lis le début de docs/etat.md, docs/decisions.md, AGENTS.md, C:\Users\Thisisme\Downloads\prompt-astra.md, docs/06-plan.md et docs/09-animation.md. La porte 1 reste ouverte. Regarde reference/index.html et les 57 maquettes JPG Astra. Les PNG anciens peuvent diverger. L’archive ondcord-astra.zip reste dans Downloads, les rôles sont extraits dans target/ondcord/.codex/agents. Cinq agents maximum, un seul niveau. Demande avant toute dépense, publication, modification du design ou abandon de fonction.

## Lancer et vérifier

Dans PowerShell à la racine, la première commande ouvre le client normal et la seconde le même exécutable avec cinq participants fictifs sans compte.

    .\essais\Astra\OndCord.exe
    .\essais\Astra\OndCord.exe --apercu-salon

Copie vérifiée du binaire de développement. Exécutable local ignoré par git. Ne supprime ni essais ni target. Pour reconstruire avec le SDK LiveKit stéréo préparé localement, utilise la commande suivante puis recopie target/debug/ondcord.exe dans essais/Astra après fermeture du client. Pour une compilation propre, voir outils/stereo.sh et la CI.

    & 'C:/Program Files/Git/bin/bash.exe' ./outils/compiler.sh build --locked -p ondcord --config target/stereo-astra.toml

Windows testé à 1440 × 900. Voir docs/images/astra/client-windows.png et connexion-windows.png. Connexion ouverte avec profil vide, aucun appel réel. Tests réussis sur salon (20, un banc ignoré), thèmes (6), scene3d (3 avec GPU). Clippy strict sur salon et scene3d. Le SDK LiveKit émet 24 avertissements. Voir docs/essais-astra.md pour les 52 tests précédents et les essais à deux.

## Ce qui reste à faire

1. Compare le client aux maquettes 01, 02 et à la connexion. Les palettes, boutons, pads, icônes et bannières sont partagés. Remplace l’ancienne illustration de connexion, les anciens petits avatars et le créateur. Vérifie maquettes/html/r/groupe.png avant utilisation. Ne change pas les données des comptes.
2. Suis crates/interface/src/ecrans/vocal/mod.rs vers crates/salon/src/vue/astra.rs puis crates/scene3d/src. Les niveaux réels et couleurs du protocole alimentent le moteur. Seuls Salon et Campement existent côté protocole. Les silhouettes sont attribuées par identifiant. Les gestes sont automatiques. Ajoute recettes personnalisées, gestes commandés, réactions réseau, autres pièces et matières de référence en gardant la compatibilité serveur. La géométrie projetée reste simplifiée. Aucun JS livré.
3. Remplace la copie BGRA GPU vers CPU puis GPUI par une texture partagée. Mesure avant et après. La vue est plafonnée à 30 i/s. Les mesures du prototype seul ne prouvent pas les performances en appel. Vérifie le masquage du client, les dix participants et les changements de salon. Garde le repli tant que nécessaire.
4. Teste le client et livre une version Windows optimisée. Linux, NAS, connexion extérieure, anti-écho sur enceintes et partage 1080p60 avec son du jeu restent à confirmer. Docker indisponible lors des essais. Aucune publication ni intervention sur le NAS sans accord. Documente les résultats et les limites, conserve les commits en français et attends la décision d’Alexis à la porte 1.
