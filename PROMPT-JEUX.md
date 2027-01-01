Ajoute à OndCord l'affichage des jeux en cours : mes amis voient « Joue à Rocket League, 42 min » sous mon nom, et je vois la même chose pour eux.

C'est le niveau 1 : reconnaître le jeu lancé sur le PC. Les détails envoyés par les jeux à la manière de Discord (carte, score) viendront plus tard. N'écris rien pour eux maintenant.

**Tout est automatique.** On installe ou on met à jour OndCord, on lance un jeu, les amis le voient. Aucune question, aucune fenêtre, aucune notification, aucun réglage à faire.

# Ce qui existe déjà

Vérifié dans le code de la branche `v8` :

- `MessageClient::Activite { activite: Option<String> }` existe. Le serveur le valide (128 caractères), l'enregistre et le diffuse dans `crates/serveur/src/direct.rs`. Il le cache aux autres quand la personne est invisible et l'efface à la déconnexion.
- `client-reseau` renvoie la dernière activité après une coupure.
- La liste des membres (`ecrans/discussion/panneaux.rs`) et les amis (`ecrans/amis/commun.rs`) l'affichent.
- `sysinfo` est déjà une dépendance de `crates/interface`.
- **Rien dans l'application n'envoie `Activite`.** C'est la pièce manquante.

# Les maquettes

Six écrans nouveaux, dans `maquettes/` ; les valeurs exactes sont dans les fichiers HTML de même nom, dans `maquettes/html/`.

| Image | Écran |
|---|---|
| `58-jeux-en-cours` | liste des membres, icône dans les vocaux, infobulle |
| `59-profil-en-jeu` | carte de profil : bloc du jeu au-dessus du bloc du vocal |
| `60-amis-en-jeu` | page Amis : jeu et vocal sur la même ligne |
| `62-reglages-jeux` | Réglages, Confidentialité : interrupteur, aperçu, jeux reconnus |
| `63-ajouter-un-jeu` | ajout à la main, en secours |
| `64-planche-jeux` | tous les cas, en sombre et en clair, mouvements, priorités |

**Commence par la 64** : c'est la règle, les autres l'appliquent. Les maquettes 01, 06 et 27 restent valables pour tout le reste de ces écrans. Les jeux et les fichiers montrés sont inventés. Le numéro 61 n'existe plus : si `maquettes/61-premier-jeu.jpg` et son fichier HTML sont là, supprime-les et n'en reprends rien.

L'ensemble doit donner l'impression d'avoir toujours été là : mêmes hauteurs de ligne, mêmes textes, mêmes icônes, rien qui pousse ou déplace ce qui est autour.

# Compatibilité

L'Alpha 0.6 est publiée. `VERSION` reste à 3 : chacun se met à jour quand il veut. Les nouveaux champs sont donc facultatifs, avec `#[serde(default)]`.

- Nouvelle application et ancien serveur : le jeu s'affiche, sans la durée.
- Ancienne application et nouveau serveur : le jeu s'affiche, sans la durée.

Pour que les anciennes applications affichent la bonne phrase, envoie le texte complet : `Joue à Rocket League`. La nouvelle application retire ce « Joue à » à l'affichage, car la manette le remplace. Une activité sans ce début s'affiche telle quelle, sans manette.

# À construire

## 1. Reconnaître le jeu

Une nouvelle crate `crates/jeux`, sans GPUI ni `unsafe`, testable sans jeu installé. Elle rend le jeu en cours : nom, identifiant stable, heure de lancement du programme.

Sources, dans cet ordre :

1. **Les jeux ajoutés ou renommés par la personne.**
2. **Steam** : `libraryfolders.vdf` donne les bibliothèques, `appmanifest_*.acf` donne le nom et le dossier. Un programme lancé depuis `steamapps/common/<dossier>` est ce jeu. Sous Linux, un jeu Proton se reconnaît par `SteamAppId` dans l'environnement du processus.
3. **Epic Games** : les manifestes `.item` donnent `DisplayName` et `InstallLocation`.
4. **GOG** sous Windows, par le registre.
5. **Une petite liste à nous**, dans un fichier du dépôt, pour les jeux sans lanceur lisible : League of Legends, VALORANT, World of Warcraft, Overwatch, Call of Duty, Diablo IV, Minecraft, Roblox. Vérifie le nom exact de chaque programme, par système. Ne copie pas la base de jeux de Discord.
6. **Ce que Windows sait déjà** : il note les jeux qu'il a reconnus dans le registre, sous `HKCU\System\GameConfigStore\Children`, avec leur chemin. Vérifie sur ce PC que ces données sont présentes et fiables. Si c'est le cas, elles couvrent beaucoup de jeux venus d'ailleurs. Prends alors le nom du produit inscrit dans le programme, sinon celui de son dossier. Écarte les navigateurs, lecteurs vidéo et autres logiciels que Windows y range parfois.

Dans le doute, n'affiche rien : un jeu manqué vaut mieux qu'un logiciel de travail montré aux amis.

Règles :

- Ignore les lanceurs, les outils Steam (Proton, redistribuables, SteamVR, Wallpaper Engine) et les programmes de rapport de plantage.
- Plusieurs jeux ouverts : le dernier lancé gagne.
- Un jeu n'est terminé qu'après deux relevés sans lui. Il ne doit pas clignoter pendant un redémarrage.
- **Anti-triche :** liste seulement les processus et leur chemin. N'ouvre jamais leur mémoire, n'injecte rien, ne demande pas de droits administrateur. Si le chemin est refusé, utilise le nom du programme.

## 2. L'envoyer

- Un relevé toutes les 10 secondes, hors du fil de l'interface. Il continue quand la fenêtre est réduite : c'est le cas normal pendant un jeu.
- Envoie seulement quand le jeu change. Ne redessine rien entre-temps.
- Les lanceurs se relisent au démarrage, puis quand leurs fichiers changent.
- Mesure le coût avant et après. Objectif : moins de 0,1 % du processeur en moyenne, moins de 5 Mo.

## 3. La durée

- `MessageClient::Activite` et `Utilisateur` reçoivent un `activite_depuis` facultatif. L'application l'envoie d'après l'heure de lancement du jeu, ce qui le garde juste après une coupure.
- Le serveur ramène une date future à maintenant et ignore une date de plus de 7 jours. Il applique à ce champ les mêmes règles que l'activité pour une personne invisible ou déconnectée. Migration `0009`.
- L'affichage se calcule chez celui qui regarde : « 42 min », « 1 h 12 ». Une mise à jour par minute suffit, seulement si la ligne est visible.

## 4. L'afficher

Un seul composant pour la ligne « manette, nom du jeu, durée », repris partout. Tout est dessiné dans la maquette 64.

- **Liste des membres** (58) : la ligne remplace le statut. Un nom trop long se coupe, la durée reste entière.
- **Vocaux** (58) : manette à droite du nom, avant les autres icônes. L'infobulle donne « Joue à », le jeu et la durée. C'est aussi le texte pour les lecteurs d'écran.
- **Carte de profil** (59) : un bloc pour le jeu, puis le bloc du vocal.
- **Page Amis** (60) : jeu et vocal sur la même ligne, et « Joue à » dans le panneau de droite. Aujourd'hui, « En vocal dans… » et le statut personnel masquent l'activité : corrige cela.
- **Pastille du jeu** : une des six couleurs des pads, toujours la même pour un même nom. Aucune image de jeu à télécharger.
- **Mouvement** : 180 ms à l'arrivée, 120 ms au départ, avec les outils de `composants/mouvement.rs`. La hauteur et l'ordre des lignes ne changent jamais.
- Jetons et composants existants, en sombre et en clair. Pas de vert.

## 5. Les réglages, pour ceux qui les cherchent

Personne n'a besoin d'y aller. Dans Réglages, Confidentialité (maquettes 62 et 63) :

- « Montrer à quoi je joue », **activé par défaut** pour tout le monde, mises à jour comprises, avec la phrase : « La détection reste sur ton PC. Seul le nom du jeu est envoyé. »
- Les jeux déjà vus, avec pour chacun : masquer, renommer, retirer.
- « Ajouter un jeu », en secours si un jeu n'est pas reconnu : choisir parmi les programmes ouverts ou désigner un fichier.

Couper le réglage ou masquer le jeu en cours l'efface tout de suite chez les autres.

La liste des programmes, les chemins et les jeux masqués ne quittent jamais le PC et n'apparaissent dans aucun journal.

# Comment travailler

- Lis `CLAUDE.md`, puis le début de `docs/etat.md`. Vérifie `git status` et crée une branche `jeux` depuis `v8`.
- Le sujet est petit : fais-le toi-même. Un agent `relecteur` passe à la fin.
- Avance dans l'ordre des parties, un commit court en français par partie.
- Ne lance aucun de mes jeux. Pour les essais, place un petit programme dans une fausse bibliothèque Steam temporaire, et de faux manifestes pour Epic.
- Ajoute ces six écrans à `ecrans::scenes()`. Capture chacun en 1440 × 900, pose-le à côté de sa maquette, regarde les deux et corrige jusqu'à ne plus voir d'écart. Vérifie aussi en 960 × 600 et en clair.

# C'est fini quand

1. Deux applications neuves sur un serveur local, sans toucher à aucun réglage : l'une lance le faux jeu, l'autre le voit avec sa durée en moins de 15 secondes. À la fermeture, il disparaît en moins de 30 secondes. Ajoute ce cas à `essai-a-deux.sh`.
2. Après une coupure réseau, le jeu et sa durée reviennent justes.
3. Réglage coupé, jeu masqué, personne invisible : les autres ne reçoivent rien. Un test vérifie ce qui part réellement sur le réseau.
4. Les deux cas de compatibilité sont essayés avec les vrais programmes de l'Alpha 0.6.
5. Des tests lisent des fichiers Steam et Epic d'exemple, y compris abîmés, absents ou avec plusieurs disques.
6. Tests et Clippy passent sous Windows. Le code Linux et macOS est écrit ; dis clairement ce qui n'y a pas été essayé.
7. Une planche `docs/images/v8/jeux.jpg` montre les six écrans face aux maquettes.
8. Les mesures sont notées.

Termine par la version 0.6.1, ses notes (elles disent que le jeu en cours s'affiche et où le couper), `docs/etat.md` et `docs/01-produit.md` à jour, et l'installeur Windows construit.

Demande-moi avant tout envoi vers GitHub, toute publication et toute action sur le NAS. Pour le reste, décide et note-le dans `docs/decisions.md`.

Dans ton compte rendu, donne-moi la liste courte de ce que je dois essayer moi-même avec de vrais jeux : un jeu Steam, un jeu Epic et un jeu avec anti-triche.
