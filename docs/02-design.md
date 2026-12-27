# Design

Les images de `maquettes/` sont la référence. Elles ont été faites pour une fenêtre de 1440 × 900. En cas de doute sur une valeur, lire `maquettes/html/style.css`.

## L'idée

La disposition est celle de Discord, pour que personne ne soit perdu. L'identité est à part :

- **Le salon vocal est un vrai salon.** Les amis sont de petits bonshommes 3D en pâte à modeler, assis ensemble.
- **L'onde** est la signature : logo, anneau autour de ceux qui parlent, courbes audio.
- **L'interface est calme, le contenu est coloré.** La couleur vient des bonshommes, des pads et des décors.

## Couleurs

Jetons par ambiance. `b0` est le fond de fenêtre, `b1` les panneaux latéraux, `b2` le contenu, `b3` les contrôles, `b4` l'état actif.

| Jeton | Réglisse (sombre, **défaut**) | Lait fraise (clair, défaut) | Cassis (sombre) | Caramel (sombre) | Bleu nuit (sombre) |
|---|---|---|---|---|---|
| b0 | `#0C090E` | `#FFDCE8` | `#210F1E` | `#1C1009` | `#0C1628` |
| b1 | `#120E15` | `#FFEEF4` | `#2B1427` | `#26160C` | `#111E36` |
| b2 | `#18141C` | `#FFFFFF` | `#371B33` | `#321E11` | `#172744` |
| b3 | `#25202A` | `#FFE6EE` | `#4F2A49` | `#4A2F1D` | `#22375C` |
| b4 | `#352E3B` | `#FBD0DF` | `#6C3D64` | `#66452D` | `#314B78` |
| pop, menus | `#211B26` | `#FFFFFF` | `#431F3D` | `#3D2516` | `#1E3154` |
| accent | `#FF9CC9` | `#FF7FB2` | `#FF9CC9` | `#FFC861` | `#79C6FF` |
| texte | `#F6F2F7` | `#331329` | `#FDF4F9` | `#FDF6EE` | `#F1F5FB` |
| texte secondaire | `#C3BAC7` | `#643B56` | `#E6CBDC` | `#E6D2BE` | `#BBC9DF` |
| texte discret | `#978D9C` | `#7D5169` | `#C3A0B7` | `#C2A78E` | `#93A6C4` |
| filet, avec alpha | `#ffffff14` | `#5a123a1f` | `#ffdcf01f` | `#ffecd01f` | `#d8e8ff1c` |

Couleurs communes :

- **Voix :** `#FFE066`, réservé à la voix et à la mention de soi. En clair, `#E3A500` pour l'anneau et les filets
- **Présence et succès :** `#6FDDB0` en sombre, `#1F8F67` en clair. Jamais sur un contrôle
- **Raccrocher, supprimer :** `#D93A41` avec texte blanc. Texte d'erreur : `#FF8F95` en sombre, `#B4232E` en clair
- **Absence, avertissement :** `#FFC861`
- **Texte posé sur l'accent :** `#2B1025`

Contrastes mesurés : textes à 4,5 au moins sur b0, b1, b2, b3 et les menus. Le texte discret ne se pose jamais sur b4.

**Où va l'accent.** Bouton principal, interrupteur allumé, curseur, champ actif, ligne de menu survolée, pastille de non-lus, icône du salon actif. Nulle part ailleurs. Un sélecteur segmenté, un onglet, une ligne active ou un sous-menu ouvert utilisent `b4`, pas l'accent. Un seul bouton en accent par zone.

Le mode clair utilise Lait fraise pour toutes les ambiances tant qu'elles n'ont pas leur version claire. Pas de vert pour l'interface.

**Pseudos :** Corail `#FFA19C`, Ciel `#8FD3FF`, Soleil `#FFDD7E`, Menthe `#A5EBCB`, Bonbon `#FFB6D6`, Crème `#FFF0D6`, Pomme `#CDEB9B`, Lavande `#C9B0FF`. La couleur du pseudo suit celle du bonhomme. En mode clair, mélanger 42 % de la couleur avec le texte.

**Pads :** `#8FD3FF`, `#FFDD7E`, `#FFA3CF`, `#8FE8C2`, `#FFA08F`, `#C9B0FF`. En sombre, 20 % de la couleur sur `b2`, filet à 16 %, icône en couleur pleine. En clair, 55 % sur blanc. Le pad qui joue passe en couleur pleine avec un anneau.

## Typographie

- **Bricolage Grotesque**, graisse 600 : titres, pseudos, noms de serveur
- **Figtree**, graisses 400 à 600 : tout le reste

Corps 15 px sur 22 px. Texte secondaire 13 px sur 18 px. Titres 16, 18, 20, 28 et 36 px. Jamais sous 12 px. Chiffres à largeur fixe pour les durées et les pourcentages. Fichiers dans `assets/polices/`.

## Espaces et formes

Grille de 4 px. Rayons : 8 px pour les lignes, 10 px pour les boutons, champs et pads, 12 px pour les images, cartes et menus, 16 px pour les fenêtres modales. Barre de titre de 36 px, rail des serveurs de 72 px, colonne des salons de 248 px, panneau de droite de 272 px (352 px pour un profil), en-tête de 52 px.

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
