Tu es le chef de projet d'OndCord. Ta mission : **toute l'application passe à la nouvelle direction artistique V8, avec les vrais bonshommes 3D animés, et mes amis peuvent s'en servir.**

Résultat attendu : une Alpha 0.6 installable. Chacun la lance, fabrique son bonhomme, le retrouve partout, entre dans un salon vocal, et voit ses amis bouger, parler, réagir et faire des gestes dans une des cinq pièces.

# D'où on part

L'Alpha 0.5 marche : comptes, serveurs, discussions, vocal, partage, soundboard. **On garde tout ce code et toutes ces fonctions.** On change ce qui se voit, et on ajoute ce que la V8 demande.

Codex a commencé la V8 (commits 5fd19da à 924f21e, branche `macos`). Voici le tri, vérifié dans le code :

| Ce qu'il a fait | Décision |
|---|---|
| Couleurs, boutons, pads et bannières de la V8 | garder, compléter |
| `crates/scene3d/src/lib.rs` : mouvements conformes à `mouvement.json` | garder comme base du squelette |
| `crates/scene3d/src/scene.rs` et `salon.wgsl` : persos et pièces dessinés avec des formes 2D placées en pixels | **remplacer entièrement** |
| Rendu fixe en 1280 × 600 | remplacer par la taille réelle de la zone |
| Persos attribués au hasard selon l'identifiant | remplacer par la recette de chaque compte |
| Import du dossier Astra par-dessus nos documents | réparer, voir l'étape 0 |

Compare toi-même `docs/images/astra/client-windows.png` et `maquettes/02-vocal-soundboard.jpg`. L'écart entre les deux est exactement ce que je ne veux plus voir. Les vrais persos ont du volume, un tricot en relief, de la fourrure, des ombres, des lumières et de la perspective.

# Ce qui fait foi

1. `reference/index.html` : la démo jouable. Ouvre-la en premier et essaie tout.
2. `maquettes/*.jpg` : les 57 écrans V8. Les valeurs exactes sont dans `maquettes/html/`. Les `.png` du même dossier sont l'ancienne V6.
3. `docs/09-animation.md` : tout ce qui doit vivre.
4. `docs/10-portage-3d.md` : comment porter le moteur. Ce document passe avant la partie « Géométrie » du 09.
5. `docs/decisions.md` : mes décisions. Les miennes passent avant les textes de l'archive V8, sauf pour l'apparence.

# Comment travailler

- **De la 3D d'abord, jusqu'à ce que ce soit juste.** Tout le reste en dépend.
- **Traduis le code de référence, ne l'interprète pas.** Le JavaScript de `reference/` contient déjà chaque forme, chaque matière et chaque position. Il se porte fonction par fonction en Rust, avec les mêmes nombres. L'application livrée ne contient ni JavaScript ni webview.
- **Regarde tes images.** À chaque étape, capture le vrai client, pose la capture à côté de la référence et ouvre l'image des deux. Si un ami voyait la différence d'un coup d'œil, ce n'est pas fini. Un test vert ne remplace pas ce regard.
- **Dans le vrai client dès l'étape 1.** Un exemple isolé ne compte pas comme livré.
- **Continue sans t'arrêter** d'une étape à l'autre. Montre-moi une image comparative à la fin de chacune, sans attendre ma réponse.
- Quatre agents en parallèle au plus, chacun dans son worktree, à partir de l'étape 2. L'étape 1 se fait avec toi et un seul agent `bonhommes`. Pour les images comparatives finales, prends un agent qui n'a pas écrit le code.
- Fais un commit court en français à chaque avancée, et tiens `docs/etat.md` à jour en remplaçant son début. Une nouvelle session doit pouvoir reprendre avec lui seul.

# Les étapes

## 0. Remettre le projet d'aplomb

- Vérifie `git status`, puis crée la branche `v8` depuis `macos`.
- Le commit 5fd19da a remplacé des passages utiles de `docs/01`, `03`, `04`, `05`, `06` et `07` par un dossier générique : macOS, GIF, messages, propriété des dossiers, serveur. Compare avec le commit précédent, 4f78697. Rends-leur leur contenu et garde seulement les ajouts de la V8.
- Mets `CLAUDE.md` à jour : la scène 3D a sa propre boucle, elle s'arrête quand la fenêtre est réduite ou cachée ; `scene3d` peut utiliser wgpu ; ajoute les documents 09, 10 et `reference/`. Supprime `AGENTS.md`, `docs/essais-astra.md` et les anciens fichiers `PROMPT*` et `PASSATION*` de la racine, sauf celui-ci. L'historique git les garde.
- Retire les maquettes `.png` de la V6.
- Vérifie que le projet compile et que les tests passent avant d'y toucher.

## 1. Le vrai salon, dans le vrai client

Porte le moteur selon `docs/10-portage-3d.md` : la pièce « salon » de nuit, avec les cinq persos de la maquette 02 (Alexis, Zélie, Nono, Baptou, Kiwi, recettes dans `reference/gens.js`), leurs mouvements, leurs regards et leurs particules.

**Fini quand** le client lancé avec `--apercu-salon` se compare à la maquette 02 sans écart de forme, de matière, de lumière ni de cadrage, et que les cinq persos vivent en silence comme quand ils parlent.

## 2. Tout le monde, partout

En parallèle, une fois l'étape 1 acquise :

- **`bonhommes`** : les 11 familles, toutes les options, les finitions et les 9 effets ; les 4 autres pièces ; jour et nuit ; les 12 gestes et 6 états ; portraits et petits avatars avec le même moteur.
- **`serveur` et `client-reseau`** : la recette, les gestes, les pièces et les réactions, voir plus bas.
- **`interface`** : tous les écrans aux maquettes V8.

Écrans qui portent encore l'ancienne apparence : connexion et bienvenue (11 à 17), créateur à huit onglets (12, 13, 14, 49, 54, 57), avatars de toute l'application, vue Grille (31), cartes de profil (27), cartes des salons, bouton et menu Gestes (55), choix de la pièce (53), réaction d'un son à l'ajout (03). Reprends aussi la liste des écarts de `docs/maquettes-v6.md` avec les nouvelles images, et renomme-la.

## 3. La vie du reste de l'application

Le tableau « La vie du reste de l'application » de `docs/09-animation.md`, en entier : avatars qui parlent dans les listes, pads, réactions, messages, serveurs, menus.

## 4. Prêt pour mes amis

- Supprime l'ancien système : `assets/bonhommes`, anciens décors, calques du créateur, `blender/`, code devenu inutile dans `crates/salon`. L'affichage de secours sans carte graphique utilise des images fabriquées par le nouveau moteur.
- Fluidité et mémoire, voir plus bas.
- Version 0.6.0, notes de version, images du README refaites, guide de mise à jour du NAS en commandes à copier.
- Installeur Windows construit et essayé ici. Prépare Linux et macOS pour la CI.

# La recette, les comptes et la compatibilité

- `Bonhomme` dans `crates/protocole` devient la recette de la V8 : mêmes clés que `reference/gens.js`, plus un numéro de version. Le serveur valide chaque valeur contre la liste connue et borne les réglages.
- **Personne ne perd son compte.** Une migration convertit chaque ancien bonhomme : couleur la plus proche parmi les douze de `ondavatar.js`, accessoire équivalent, famille Laine. Au premier lancement, l'application propose de le refaire dans le créateur, avec un bouton « Plus tard ».
- `Decor` reçoit `toit`, `station` et `lagon`. Les salons existants gardent le leur. Le changement de pièce en appel est vu par tous.
- Un geste est un message éphémère, limité à un par seconde et par personne. Un son garde la réaction choisie à l'ajout ; ceux qui existent déjà reçoivent « danse » s'ils durent plus de 3 secondes, sinon « sursaut ».
- Le volume de la bouche et des mains vient du son reçu, jamais du réseau.
- La version du protocole passe à 3. Une ancienne application affiche un message clair avec un bouton vers la page de téléchargement. Le serveur du NAS et les applications se mettent à jour ensemble.

# Performances

- L'animation suit le temps écoulé. 60 images par seconde quand la fenêtre est active, 30 quand elle est visible sans l'être, zéro quand elle est réduite ou cachée. Visible sur un second écran pendant un jeu, tout continue.
- Commence avec la copie actuelle vers GPUI. Remplace-la par une texture partagée en repartant de `prototypes/rendu-video/correctif` si elle coûte trop cher : mesure avant et après, et garde la copie si le gain est faible.
- Objectif sur ma RTX 3060 Ti, cinq persos en 1440 × 900 : 60 images par seconde, moins de 15 % de la carte graphique, moins de 3 % du processeur. J'accepte un peu plus de mémoire qu'avant. Donne les chiffres réels à 1, 5 et 10 persos.
- Si la machine ne suit pas, baisse dans l'ordre les ombres, la fourrure, la résolution, les particules. Les mouvements restent.
- La voix et le partage gardent leurs performances : rejoue leurs mesures à la fin.

# C'est fini quand

Tu l'as fait tourner et regardé :

1. Deux clients sur un serveur local : l'un crée un compte et son bonhomme, l'autre le voit identique dans la liste, en vocal, en grille et dans le profil.
2. L'un parle : tout son corps bouge et les autres se tournent vers lui. L'un fait coucou : l'autre le voit en moins de 200 ms. L'un lance un son : tout le monde réagit. L'un change la pièce : les deux arrivent dans la nouvelle.
3. Un compte de l'Alpha 0.5, avec ses serveurs et ses messages, fonctionne après la migration.
4. Après fermeture et relance, tout est resté.
5. Les 57 maquettes ont chacune leur capture en face, avec une planche par groupe dans `docs/images/v8/`, et la liste honnête des écarts restants.
6. Les 11 familles, 5 pièces de jour et de nuit et 12 gestes ont leur planche face à `reference/images/`.
7. Les critères de `docs/09-animation.md` passent.
8. Tests, Clippy et installeur Windows passent.

Dans ton compte rendu, sépare toujours « testé ici », « compilé seulement » et « à tester par Alexis ».

# Ce que tu me demandes d'abord

- Tout envoi vers GitHub, toute publication et toute action sur le NAS. Le dépôt est public : `reference/` et le moteur porté viennent du travail d'un ami, et ces commits ne sont pas encore envoyés.
- Une dépense, un changement de design, l'abandon d'une fonction.

Tout le reste, décide-le et note-le dans `docs/decisions.md`. N'enregistre ni mon écran, ni mon micro, ni mes haut-parleurs : tes captures viennent du rendu de l'application.

Commence maintenant par l'étape 0.
