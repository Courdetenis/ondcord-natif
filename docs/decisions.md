# Décisions

Détails réversibles tranchés par le chef de projet. Une ligne par décision, la plus récente en bas.

| Date | Décision | Raison |
|---|---|---|
| 25/12/2026 | Rust 1.100.0 | LiveKit 0.15.0 demande 1.97.1, GPUI 1.100.0 : la plus haute des deux |
| 25/12/2026 | Nouveau dépôt public `Courdetenis/ondcord-natif` | accord d'Alexis ; l'ancien `OndCord` reste intact |
| 25/12/2026 | Commits signés avec l'adresse GitHub anonyme | le dépôt est public |
| 25/12/2026 | Pseudo de 2 à 24 caractères, unique sans tenir compte des accents ni des majuscules | la maquette 06 affiche « Zélie » et « @zelie » |
| 25/12/2026 | Message de 4 000 caractères au plus | aucune limite donnée dans `01-produit.md` |
| 25/12/2026 | Une conversation privée est un salon sans serveur | mêmes fonctions que les salons texte, un seul code |
| 25/12/2026 | Le jeton passe dans le premier message du WebSocket | une URL finit dans les journaux du tunnel |
| 25/12/2026 | Un événement que la personne n'a pas le droit de voir laisse un trou dans les numéros | le client ne doit pas y voir une perte |
| 25/12/2026 | Actions GitHub épinglées par empreinte | dépôt public |
| 25/12/2026 | Texte posé sur l'accent : `#2B1025` | valeur de `02-design.md` ; `style.css` en emploie aussi une autre |
| 25/12/2026 | Saturation des avatars appliquée par `crates/salon`, une fois, avant la mise en cache | c'est lui qui fabrique l'image |
| 25/12/2026 | Niveaux audio lus par interrogation, 30 fois par seconde au plus, pendant un appel seulement | contrat `MoteurAudio` inchangé |
| 25/12/2026 | LiveKit annonce d'abord l'adresse locale (`advertise_internal_ip`), la boucle NAT vient en dernier | l'essai simulé marche avec et sans boucle NAT |
| 26/12/2026 | `ashpd` avec `async-io`, sans `tokio` | GPUI impose `async-io` et les deux fonctions s'excluent |
| 26/12/2026 | Choix de l'écran sous Wayland : fenêtre de KDE. Maquette 04 telle quelle sous Windows | choix d'Alexis ; Wayland interdit de lister les fenêtres |
| 26/12/2026 | Couleurs de nuit recalées sur la maquette 02 | choix d'Alexis |
| 26/12/2026 | Les avatars gardent leurs bras pour le moment | choix d'Alexis |
| 26/12/2026 | À 10 personnes, le cadrage recule pour ne couper personne | choix d'Alexis |
| 26/12/2026 | Anneau de voix d'un jaune plus foncé sur Lait fraise | choix d'Alexis |
| 26/12/2026 | GIF, autocollants, images, vidéos et autres fichiers s'envoient dans les discussions ; les boutons de la maquette 01 restent | choix d'Alexis, voir `01-produit.md` |
| 26/12/2026 | Les essais de la porte 1 passent par un logiciel à fenêtre, plus par des commandes | demande d'Alexis |
| 26/12/2026 | Tout le design passe avant la partie technique | demande d'Alexis |
| 26/12/2026 | L'ambiance d'un serveur s'applique quand on regarde ce serveur ; ailleurs, celle de la personne | la création d'un serveur choisit une ambiance, aucune maquette ne dit où elle sert |
| 26/12/2026 | L'application dessine sa barre de titre et ses bords sur les deux systèmes | maquettes |
| 27/12/2026 | Le vocal passe par la chaîne maison dans les deux profils, plus par `PlatformAudio` ; « Casque » garde l'anti-écho standard | `PlatformAudio` ne donne ni volume par personne, ni niveaux, ni moyen de mixer la soundboard |
| 27/12/2026 | GIF en ligne par KLIPY, chaque application lui parle directement, avec une clé posée sur le NAS | demande d'Alexis ; Tenor est fermé ; KLIPY et GIPHY interdisent le relais et la copie par un serveur, KLIPY voit donc l'adresse IP de qui cherche ou affiche un GIF |
| 27/12/2026 | Vidéo affichée par image recopiée, sans correctif de GPUI | 2,75 % de CPU au banc, sous le budget de 8 % ; le correctif attend l'essai sur Windows 11 |
| 27/12/2026 | Exclure un membre supprime tous les codes d'invitation du serveur | sinon il revient avec celui d'un autre |
| 27/12/2026 | Voix, vidéos et animations continuent tant que la fenêtre est visible, même inactive ; elles s'arrêtent réduite ou entièrement cachée | demande d'Alexis : OndCord sur un second écran pendant un jeu |
| 27/12/2026 | Inscription par pseudo, mot de passe et e-mail confirmé, sans code de serveur ; le code sert à rejoindre un serveur | demande d'Alexis. Sans service de courriel réglé sur le NAS, le code reste obligatoire : c'est alors la seule barrière |
| 27/12/2026 | GIF : KLIPY reste, malgré le « pas de service externe » de `08-details.md` | choix d'Alexis du même jour, plus précis |
| 27/12/2026 | `02-design.md` reçoit les ajouts des images 21 à 48, pas les quatre passages plus anciens de l'archive | nos textes sur la nuit, les accessoires et la fenêtre visible sont plus récents |
| 27/12/2026 | Maquettes V6 : mode sombre « Réglisse » par défaut, Cassis au choix, cinq ambiances ; elles remplacent toutes les précédentes | demande d'Alexis |
| 27/12/2026 | Quatre passages des textes V6 restent les nôtres : teinte de nuit, couleur des accessoires, envois de fichiers et GIF, animations qui continuent sur un second écran (« Pause en jeu » éteint au départ) | décisions d'Alexis plus récentes que ces textes |
| 28/12/2026 | Version macOS, avec les mêmes fonctions que Linux et Windows | demande d'Alexis |
| 28/12/2026 | macOS garde ses trois boutons de fenêtre, à gauche, à la place des nôtres | différence visible avec la maquette, à confirmer par Alexis |
| 28/12/2026 | Application macOS signée localement, sans compte Apple | le compte coûte 99 $ par an, le budget est de 0 € ; chacun autorise l'application une fois dans les réglages |

### 27 décembre 2026 — Lecture des sons du serveur

`audio::lire_opus` rend deux voies à 48 kHz entrelacées, gauche puis droite. Le moteur les reçoit par `MoteurAudio::jouer_son_stereo`. Les aperçus locaux gardent `jouer_son` en mono. Le mixage applique le même gain aux deux voies avant le limiteur et la copie pour l’anti-écho. Aucun changement de protocole.

## Astra, 29 décembre 2026

- Conserver les contrats, les plateformes et le salon de l’alpha 0.5 pendant la validation du prototype autonome.
- Isoler winit, wgpu et la capture PNG dans les dépendances de développement de scene3d.
- Évaluer les silhouettes par formes projetées en une passe GPU avant de compléter les maillages et matières.
- Garder les nouvelles couleurs dans la galerie de démonstration tant que le thème partagé reste celui de l’alpha.

## Intégration Astra au client, 29 décembre 2026

- Remplacer les palettes des composants partagés et réutiliser les deux bannières fournies. Assombrir le rouge des erreurs en mode clair pour le contraste.
- Brancher VueSalon sur scene3d pour les deux décors du protocole existant et conserver le rendu précédent en cas d’erreur GPU.
- Limiter le transfert BGRA à une image en cours et 30 images/s. La présentation GPU directe reste à réaliser.
- Conserver la couleur du compte, répartir provisoirement les silhouettes selon l’identifiant et centrer la première place.
- Ajouter --apercu-salon pour examiner le client sans connexion ni accès au cache du compte.

## Moteur V8, 29 décembre 2026

- Le travail avance sur `worktree-agent-a1097bb9f582ed1a5`, puis rejoint `v8`. Les commits portent le nom et l'adresse « noreply » d'Alexis, réglés dans ce dépôt seulement.
- `Recette` vit dans `crates/protocole` : le serveur la valide, le moteur la lit. `scene3d` dépend donc de `protocole`, jamais de GPUI.
- Trois bibliothèques gratuites et épinglées : `tiny-skia` pour les textures peintes, `glam` pour les matrices, `earcut` pour les faces découpées.
- Les curseurs du visage vont de −3 à 3, en nombres entiers.
- Un modèle par pièce et par personne, partagé avec la carte graphique par son numéro. Changer de tenue ne refait que la personne.
- Une seule carte graphique ouverte pour toute l'application. L'image de la scène a la taille exacte de sa zone, jusqu'à 2560 pixels de large.
- Les tirages au hasard ont une graine : une même pièce donne toujours les mêmes étoiles et les mêmes briques.
- Un ancien bonhomme prend la couleur de même teinte parmi les douze. La distance directe ramenait tous les pastels au crème.
- Un perso naît à la place suivante de la pièce. « Moi » occupe la première, au milieu du canapé.
- Protocole 3 : les anciens types du bonhomme restent dans `protocole::ancien`, seulement pour la conversion. Un geste ou une réaction de son est un `protocole::Geste` ; le moteur garde pour lui les deux derniers, « arrive » et « part ».
- L'ancien affichage à calques est retiré dès l'étape 2, pas à l'étape 4 : il ne connaît pas les recettes.
- Hors de la vue Salon, un perso se demande avec `salon::perso(Portrait, taille)`. L'image se prépare en tâche de fond et reste en mémoire.
- Le 31 décembre, Alexis demande le plus d'agents possible : huit en parallèle au lieu de quatre. Sonnet pour les écrans et les portraits, Opus pour les pièces, les performances et le serveur.
- L'étape 3 est répartie avec l'étape 2 : chaque agent d'écrans anime ses propres écrans.
- La couronne des farceurs dépasse du cadre en avatar : la démo la coupe aussi, on garde son cadrage.
- Dans une pièce, chacun garde sa place jusqu'à son départ et un nouveau prend la première libre, comme dans l'Alpha 0.5. La démo, elle, resserre tout le monde à chaque départ.
- Une réaction rire, cœur ou GG fait réagir l'auteur du message s'il est en vocal. Chaque client le décide seul, et seulement si le message est déjà chargé chez lui : pas d'événement de plus au protocole.
- Un bonhomme tape au clavier quand la personne écrit dans n'importe quel salon.
- Pendant que je partage mon écran, ma scène passe à 30 images par seconde et à 75 % de sa résolution.
- L'essai à deux clients sans fenêtre prête à Windows le rendu wgpu de GPUI, pour les essais seulement. La voix y est un son fabriqué : aucun micro ne s'ouvre.
- En mode clair, les liens « Se connecter » et « Créer un compte » prennent la couleur du texte : le rose ne s'y lisait pas.
- La copie locale de `zbus` disparaît : la version 5.19.2 officielle accepte elle-même les champs inconnus et corrige RUSTSEC-2026-0740. Notre essai de compatibilité y passe. `zbus` 6.10.0 et `zvariant` 5.15.2 corrigent les mêmes failles.

## Jeu en cours (Alpha 0.6.1), 1er janvier 2027

- `VERSION` reste à 3. L'heure de lancement est un champ facultatif : avec une application ou un serveur en 0.6, le jeu s'affiche sans durée.
- Sous Windows, la liste des programmes est faite par nous : `sysinfo` ouvre chaque processus avec le droit de lire sa mémoire, ce qu'un anti-triche peut prendre pour une attaque.
- Un jeu est fermé après deux relevés sans lui, à dix secondes d'écart. Une relance rapide ne clignote donc pas.
- Plusieurs jeux ouverts : le dernier lancé s'affiche. S'il est masqué, un autre jeu ouvert prend sa place.
- Un jeu retiré de la liste ne revient jamais seul, même relancé. « Ajouter un jeu » le remet.
- Réglage coupé : plus aucun relevé des programmes.
- Le registre de Windows n'est relu qu'un relevé sur six, et les fichiers des lanceurs seulement quand leur date change.
- Liste des membres : le jeu passe avant le statut personnel, lui-même avant le vocal (maquette 64).
- « Ajouter un jeu » propose les programmes qui ont une fenêtre, le dernier lancé d'abord, sans le dossier de ceux rangés dans « Program Files ».
- La page Confidentialité remonte à la fin du premier groupe des réglages, comme sur la maquette 62.
- Les icônes des vocaux restent à 18 px, taille des écrans déjà validés ; la maquette 58 en montre 16.
- La maquette 62 dit « Seul le nom du jeu est envoyé ». L'heure de lancement part aussi, pour la durée : les notes de version le précisent.
- Quelques noms de programmes de `crates/jeux/src/connus.rs` viennent de mémoire et n'ont pas été vérifiés : League of Legends et World of Warcraft sous macOS, Diablo IV, Call of Duty, Minecraft pour Windows.
- La compatibilité est essayée avec l'image publiée du serveur 0.6, et avec le code source de l'application 0.6. Le programme 0.6 lui-même partage le coffre des mots de passe de Windows avec l'application d'Alexis.
- Plusieurs appareils ouverts : le serveur garde l'activité de chacun et montre la dernière commencée. Un appareil absent huit secondes perd la sienne.
- Sans nom connu, un jeu prend celui de son dossier, jamais celui du dossier d'une personne : il porte souvent son vrai nom. Dans le doute, rien n'est montré.

## Surcouche en jeu (Alpha 0.7), 1er janvier 2027

- Une fenêtre ordinaire du système, toujours au-dessus, que la souris et le clavier traversent. Windows nous prévient du changement de fenêtre par message, sans rien charger dans le jeu.
- Sous Windows, la place se demande depuis le fil qui suit le jeu, sans attendre : GPUI n'entend pas un changement de taille fait pendant qu'il travaille.
- La fenêtre est cachée entre deux passages devant le jeu, pour revenir sans attendre. Elle est détruite à la fin de l'appel ou quand le réglage est coupé. Linux et macOS la détruisent à chaque fois.
- « Un jeu » est tout programme reconnu, même masqué à mes amis. Un programme retiré avec « Ce n'est pas un jeu » n'affiche rien.
- Réglage « Montrer à quoi je joue » coupé : la détection tourne quand même pendant un appel, seulement pour la surcouche. Rien ne part sur le réseau.
- Cachée avec la touche, elle revient au même appui ou à l'appel suivant. Sans surcouche active, la touche n'est pas réservée auprès du système.
- Toujours le bonhomme, même pour qui a une photo de profil : une photo ne parle pas.
- Son coupé : l'icône est le casque barré de l'application. La planche 67 dessine un haut-parleur barré, mais la consigne demande les icônes de l'application. À valider par Alexis.
- L'étiquette reste jaune pendant les 300 ms de silence, puis s'éteint en 200 ms ; la maquette animée la change d'un coup.
- Discrétion : le curseur va de 25 à 100 %, pour que 70 % tombe où la maquette le dessine et que personne ne disparaisse.
- La page « En jeu » garde le titre, la croix et la colonne des autres pages de réglages, quelques pixels au-dessus de la maquette.
- L'aperçu garde sa taille en pixels quand la taille du texte change.
- Une préférence enregistrée avec cinq raccourcis se relit telle quelle ; la sixième touche reste vide.
- Une surcouche refusée par le système n'est pas redemandée avant l'appel suivant.
- Wayland : la fenêtre s'accroche au coin choisi et grandit sur place. Au milieu, elle se centre sur l'écran.
- X11 sans compositeur : pas de surcouche, elle serait un rectangle plein.
- Le banc `surcouche/banc.rs` ouvre de vraies fenêtres avec des voix fabriquées ; `outils/surcouche.ps1` y ajoute un faux jeu et prend les mesures.

## Bruit du micro, 1er janvier 2027

- RNNoise par `nnnoiseless` 0.5.2, tout en Rust, licence BSD-3-Clause, modèle compris. Il était prévu dans `docs/03-architecture.md`.
- Il sert en « Douce » comme en « Forte » : « Douce » est le réglage de départ, et c'est là que le souffle gênait. Le texte du réglage dit encore que seule « Forte » retire le clavier. À valider par Alexis.
- « Aucune » ne change pas : ni réseau, ni retard.
