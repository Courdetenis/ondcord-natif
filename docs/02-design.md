# Design

Les images de `maquettes/` sont la référence. Elles ont été faites pour une fenêtre de 1440 × 900. En cas de doute sur une valeur, lire `maquettes/html/style.css`.

## L'idée

La disposition est celle de Discord, pour que personne ne soit perdu. L'identité est à part :

- **Le salon vocal est un vrai salon.** Les amis sont de petits bonshommes 3D en pâte à modeler, assis ensemble.
- **L'onde** est la signature : logo, anneau autour de ceux qui parlent, courbes audio.
- **L'interface est calme, le contenu est coloré.** La couleur vient des bonshommes, des pads et des décors.

## Couleurs

Jetons par ambiance. `b0` est le fond de fenêtre, `b1` les panneaux latéraux, `b2` le contenu, `b3` les contrôles, `b4` l'état actif.

| Jeton | Cassis (sombre, défaut) | Lait fraise (clair) | Caramel (sombre) | Bleu nuit (sombre) |
|---|---|---|---|---|
| b0 | `#210F1E` | `#FFCFE1` | `#23140B` | `#0C1628` |
| b1 | `#2B1427` | `#FFE6EF` | `#2E1B10` | `#111E36` |
| b2 | `#371B33` | `#FFFAFC` | `#3D2516` | `#172744` |
| b3 | `#4F2A49` | `#FFE1EB` | `#573722` | `#22375C` |
| b4 | `#6C3D64` | `#F4BCD1` | `#765035` | `#314B78` |
| accent | `#FF9CC9` | `#FF7FB2` | `#FFC861` | `#79C6FF` |
| texte | `#FDF4F9` | `#3B1530` | `#FDF6EE` | `#F1F5FB` |
| texte secondaire | `#E6CBDC` | `#6B3E5C` | `#E6D2BE` | `#BBC9DF` |
| texte discret | `#C3A0B7` | `#82556F` | `#C2A78E` | `#93A6C4` |
| filet | `#FFDCF0` à 12 % | `#5A123A` à 12 % | `#FFECD0` à 12 % | `#D8E8FF` à 11 % |

Couleurs communes :

- **Voix :** `#FFE066`, réservé à la voix et à la mention de soi
- **Succès :** `#7BE3B4` en sombre, `#1B7F58` en clair
- **Raccrocher, supprimer :** `#E5484D`
- **Texte posé sur l'accent :** `#2B1025`

Le mode clair d'une ambiance sombre utilise Lait fraise tant que les autres ambiances n'ont pas leur version claire. Pas de vert pour l'interface.

**Pseudos :** Corail `#FFA19C`, Ciel `#8FD3FF`, Soleil `#FFDD7E`, Menthe `#A5EBCB`, Bonbon `#FFB6D6`, Crème `#FFF0D6`, Pomme `#CDEB9B`, Lavande `#C9B0FF`. La couleur du pseudo suit celle du bonhomme. En mode clair, mélanger 42 % de la couleur avec le texte.

**Pads :** `#8FD3FF`, `#FFDD7E`, `#FFA3CF`, `#8FE8C2`, `#FFA08F`, `#C9B0FF`. En sombre, le fond du pad est un mélange de 40 % de la couleur et 60 % de `#12151B`, avec l'icône en couleur pleine. Le pad qui joue passe en couleur pleine avec un anneau.

## Typographie

- **Bricolage Grotesque**, graisse 600 : titres, pseudos, noms de serveur
- **Figtree**, graisses 400 à 600 : tout le reste

Corps 15 px sur 22 px. Texte secondaire 13 px sur 18 px. Titres 16, 18, 20, 28 et 36 px. Jamais sous 12 px. Chiffres à largeur fixe pour les durées et les pourcentages. Fichiers dans `assets/polices/`.

## Espaces et formes

Grille de 4 px. Rayons : 8 px pour les lignes, 12 px pour les boutons, champs et images, 16 px pour les fenêtres modales. Barre de titre de 36 px, rail des serveurs de 72 px, colonne des salons de 248 px, panneau de droite de 272 px (352 px pour un profil), en-tête de 52 px.

Un contrôle fait au moins 32 px de haut. Une seule action principale par zone, en couleur d'accent.

## Icônes

Phosphor, version `regular`, 18 px. Version `fill` pour l'élément sélectionné. SVG dans `assets/icones/`. Une icône seule a toujours un nom accessible et une infobulle.

## Composants à construire

Rail et pastille de serveur, ligne de salon, membre en vocal, avatar avec anneau d'onde, message, réaction, champ d'écriture, carte de salon vocal, barre d'appel flottante, étiquette de nom, pad, curseur, interrupteur, sélecteur segmenté, courbe audio, carte d'option du créateur, étapes du parcours, fenêtre modale.

Ajoutés avec les images 21 à 48 : menu, sous-menu, infobulle, bulle d'information, case, bouton radio, liste déroulante, sélecteur d'émojis, carte de profil, sondage, squelette de chargement, bandeau de connexion. Tous leurs états sont sur l'image 44.

Partir de `gpui-base` pour le comportement et appliquer notre style. Ne pas garder l'apparence par défaut de `gpui-component`.

## L'onde

Anneau autour de l'avatar : `r(t) = R + a · sin(12t) · (0,65 + 0,35 · sin(3t + 1))`. L'amplitude `a` suit le volume de la voix : 0 en silence, environ 1,4 en parlant doucement, 3,4 en parlant, 7 en criant, pour un rayon de 60. Voir l'image 10.

L'anneau n'est redessiné que pour ceux qui parlent, à 30 images par seconde au plus.

## Bonshommes et décors

Tout est prérendu : aucun moteur 3D dans l'application.

**Décors** (`assets/decors/`) : `salon-jour`, `salon-nuit`, `campement-jour`, `campement-nuit`, vides, en 1720 × 1280. `places.json` donne la position de chaque place assise. Une seule image chargée à la fois.

**Bonshommes** (`assets/bonhommes/`) : calques PNG transparents au même cadrage, à empiler dans cet ordre :

1. `corps-<couleur>.png`
2. `joues-<couleur>.png`
3. `visage-<regard>-<ferme|parle>.png`
4. `accessoire-<nom>.png`, ou `accessoire-<nom>-<couleur>.png` pour les oreilles et les antennes, qui prennent la couleur du corps

Trois angles : `face`, `gauche` (tourné vers la droite de l'écran), `droite`. `cadrage.json` donne le point d'assise et l'échelle.

Fusionner les calques une fois par bonhomme et par état, garder la texture en cache, ne recomposer que si le bonhomme change. De nuit, appliquer au bonhomme la teinte `teinte_nuit` de `places.json` : une courbe (`gamma`) puis une matrice de couleur, propres au salon et au campement.

La couleur d'un accessoire (image 14) n'est pas rendue à part : `crates/salon` recolore la matière principale du calque à l'exécution. Les oreilles et les antennes gardent la couleur du corps.

**Grand aperçu et vignettes** (`assets/bonhommes/debout/`, script `blender/debout.py`) : le bonhomme debout qui salue, sur le pouf (images 12 à 16), et de face sans bras (vignettes du créateur, profil de l'image 06). Le décor vide est `assets/createur/fond.png`.

**Avatar :** le bonhomme cadré sur le visage, dans un cercle. Les images de référence sont dans `maquettes/html/r/av-*.png`.

## Animations

| Quoi | Durée | Règle |
|---|---|---|
| Survol, pression | 100 à 150 ms | |
| Ouverture d'un panneau | 200 ms | sortie plus rapide que l'entrée |
| Arrivée dans le salon | ressort, 350 ms | le bonhomme rebondit sur sa place |
| Bouche | 60 ms | deux états, avec hystérésis pour éviter le clignotement |
| Feu, guirlande, étoiles | boucle lente | en dernier, figée fenêtre réduite ou cachée |

« Réduire les animations » garde l'onde de la voix et coupe le reste. « Pause en jeu » ne fige que le décor, quand une autre fenêtre est devant ; éteint au départ. Pas de flou d'arrière-plan.

## Écrans

| N° | Écran |
|---|---|
| 01 | Discussion |
| 02 | Salon vocal, vue Salon, soundboard, mode sombre |
| 03 | Ajouter un son |
| 04 | Lancer un partage d'écran |
| 05 | Regarder un partage d'écran |
| 06 | Amis, demandes, profil |
| 07 | Réglages, voix et son |
| 08 | Créer un serveur |
| 09 | Campement, mode clair |
| 10 | Système de design |
| 11 | Création du compte |
| 12 | Bonhomme, couleur |
| 13 | Bonhomme, visage |
| 14 | Bonhomme, accessoires |
| 15 | Micro et casque |
| 16 | Webcam |
| 17 | Prêt à rejoindre |
| 18 | Campement, mode sombre |
| 19 | Salon, mode clair |
| 20 | Réglages, apparence |
| 21 | Menu du serveur et notifications |
| 22 | Barre et menu d'un message |
| 23 | Sélecteur d'émojis |
| 24 | Stickers |
| 25 | Écrire : réponse, pièces jointes, mentions |
| 26 | Types de messages |
| 27 | Carte de profil |
| 28 | Mon statut |
| 29 | Menu du micro |
| 30 | Clic droit sur une personne en vocal |
| 31 | Vue Grille |
| 32 | Qualité de la connexion |
| 33 | Résultats de recherche |
| 34 | Boîte de réception |
| 35 | Aller à |
| 36 | Menu d'un salon |
| 37 | Infobulle d'un serveur |
| 38 | Inviter |
| 39 | Membres et rôles |
| 40 | Créer un salon |
| 41 | Notifications du bureau |
| 42 | Raccourcis |
| 43 | Coupure réseau |
| 44 | Planche des états |
| 45 | Menu d'un message, mode clair |
| 46 | Qui a réagi |
| 47 | Menu d'un dossier de serveurs |
| 48 | Filtres de recherche |

Comportement des images 21 à 48 : `docs/08-details.md`.

Pas de maquette pour : une conversation privée ouverte, les autres pages des réglages et la connexion à un compte existant. Les construire avec les mêmes composants, puis les montrer à Alexis à la porte 2.

Les pseudos, messages et jeux visibles sont fictifs. Ne pas les mettre dans l'application.

## Textes

Tutoiement, phrases courtes, casse normale. Un bouton dit ce qu'il fait : « Partager », « Rejoindre », « Créer le serveur ». Une erreur dit ce qui s'est passé et quoi faire.
