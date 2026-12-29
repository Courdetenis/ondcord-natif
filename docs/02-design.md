# Design

Les images de `maquettes/` sont la référence. Elles ont été faites pour une fenêtre de 1440 × 900. En cas de doute sur une valeur, lire `maquettes/html/style.css`.

## L'idée

La disposition est celle de Discord, pour que personne ne soit perdu. L'identité est à part :

- **Le salon vocal est un vrai salon.** Les amis sont de petits bonshommes 3D, chacun dans sa matière : poils, laine, papier plié, pixels, vernis. Ils sont assis ensemble, ils bougent, se regardent et réagissent. Voir `docs/09-animation.md`.
- **L'onde** est la signature : logo, anneau autour de ceux qui parlent, courbes audio.
- **Des couleurs franches sur un fond sombre.** Fonds réglisse teintés de prune, accent rose dragée, aplats vifs derrière chaque bonhomme, pads pleins, étiquettes jaunes. Pas de dégradé dans l'interface, pas de teinte lavée.

## Couleurs

Jetons par ambiance. `b0` est le fond de fenêtre, `b1` les panneaux latéraux, `b2` le contenu, `b3` les contrôles, `b4` l'état actif.

| Jeton | Réglisse (sombre, **défaut**) | Lait fraise (clair, défaut) | Cassis (sombre) | Caramel (sombre) | Bleu nuit (sombre) |
|---|---|---|---|---|---|
| b0 | `#140A15` | `#FFC4DD` | `#2A0F22` | `#241006` | `#07123A` |
| b1 | `#1B0E1C` | `#FFE3EF` | `#370F2F` | `#31170A` | `#0B1A4A` |
| b2 | `#241225` | `#FFFFFF` | `#45143B` | `#3F1F0D` | `#10225C` |
| b3 | `#381E37` | `#FFDCE9` | `#621F54` | `#5C3015` | `#1B347F` |
| b4 | `#502C4D` | `#FFBFD8` | `#82306F` | `#7B4420` | `#2A4AA6` |
| pop, menus | `#2E182D` | `#FFFFFF` | `#54194A` | `#4C2711` | `#152B70` |
| accent | `#FF9ECB` | `#FF6FAE` | `#FF9ECB` | `#FFB92E` | `#55B4FF` |
| texte | `#FFF1F6` | `#331329` | `#FDF4F9` | `#FDF6EE` | `#F1F5FB` |
| texte secondaire | `#DCC2D1` | `#643B56` | `#E6CBDC` | `#E6D2BE` | `#BBC9DF` |
| texte discret | `#B093A8` | `#744860` | `#C3A0B7` | `#C2A78E` | `#93A6C4` |
| filet, avec alpha | `#ffffff14` | `#5a123a1f` | `#ffdcf01f` | `#ffecd01f` | `#d8e8ff1c` |

Couleurs communes :

- **Voix :** `#F0C83F`, pour la voix, la mention de soi et les étiquettes de titre. En clair, `#E3A500` pour l'anneau et les filets
- **Présence et succès :** `#4FE3A5` en sombre, `#1F8F67` en clair. Jamais sur un contrôle
- **Raccrocher, supprimer :** `#E0303F` avec texte blanc. Texte d'erreur : `#FF8F95` en sombre, `#B4232E` en clair
- **Absence, avertissement :** `#FFB92E`
- **Texte posé sur l'accent :** `#2A0F22`

Contrastes mesurés : textes à 4,5 au moins sur b0, b1, b2, b3 et les menus. Le texte discret ne se pose jamais sur b4.

**Où va l'accent.** Bouton principal, interrupteur allumé, curseur, champ actif, ligne de menu survolée, pastille de non-lus, icône du salon actif. Nulle part ailleurs. La ligne de salon active prend 26 % d'accent sur `b1`. Un sélecteur segmenté, un onglet ou un sous-menu ouvert utilisent `b4`. Exception : les onglets du créateur de bonhomme sont en accent plein. Un seul bouton en accent par zone.

Le mode clair utilise Lait fraise pour toutes les ambiances tant qu'elles n'ont pas leur version claire. Pas de vert pour l'interface.

**Pseudos :** `#FF9168`, `#5CC2FF`, `#F0C83F`, `#3FE0A6`, `#FF8CC6`, `#FFE9CF`, `#B8F05A`, `#FF7488`. La couleur du pseudo suit celle du bonhomme. En mode clair, mélanger 40 % de la couleur avec le texte.

**Pads :** `#55B4FF`, `#F0C83F`, `#FF82BD`, `#25C4C1`, `#FF8F2E`, `#A57BFF`, toujours en couleur pleine, texte et icône `#2A0F22`. Une tranche plus sombre de 4 px en bas leur donne l'air d'une touche. Le pad qui joue s'enfonce : la tranche passe en haut sur 3 px, avec un anneau blanc. Les boutons en accent ont la même tranche, sur 3 px.

**Étiquettes de titre :** fond `#F0C83F`, texte `#2A0F22`, Bricolage étroit 800. Le nom du serveur dans sa bannière, le nom du bonhomme dans le créateur. Deux au plus par écran.

## Typographie

- **Bricolage Grotesque**, graisse 750, largeur 84 % : titres, pseudos. Graisse 800, largeur 78 % : étiquettes jaunes et grands titres du parcours. La police est variable, axes `wght` et `wdth`
- **Figtree**, graisses 400 à 600 : tout le reste

Corps 15 px sur 22 px. Texte secondaire 13 px sur 18 px. Titres 15, 18, 22, 28 et 44 px. Jamais sous 12 px. Chiffres à largeur fixe pour les durées et les pourcentages. Fichiers dans `assets/polices/`.

## Espaces et formes

Grille de 4 px. Rayons : 8 px pour les lignes, 10 px pour les boutons, champs et pads, 12 px pour les images, cartes et menus, 16 px pour les fenêtres modales. Barre de titre de 36 px, rail des serveurs de 72 px, colonne des salons de 248 px, panneau de droite de 272 px (352 px pour un profil), en-tête de 52 px, bannière de serveur de 100 px en haut de la colonne des salons.

Un contrôle fait au moins 32 px de haut. Une seule action principale par zone, en couleur d'accent.

## Icônes

Phosphor, version `regular`, 18 px. Version `fill` pour l'élément sélectionné. SVG dans `assets/icones/`. Une icône seule a toujours un nom accessible et une infobulle.

## Composants à construire

Rail et pastille de serveur, ligne de salon, membre en vocal, avatar avec anneau d'onde, message, réaction, champ d'écriture, carte de salon vocal, barre d'appel flottante, étiquette de nom, pad, curseur, interrupteur, sélecteur segmenté, courbe audio, bannière de serveur, étiquette de titre, carte d'option du créateur, onglet du créateur, réglette de couleur, étapes du parcours, fenêtre modale.

Ajoutés avec les images 21 à 48 : menu, sous-menu, infobulle, bulle d'information, case, bouton radio, liste déroulante, sélecteur d'émojis, carte de profil, sondage, squelette de chargement, bandeau de connexion. Tous leurs états sont sur l'image 44.

Partir de `gpui-base` pour le comportement et appliquer notre style. Ne pas garder l'apparence par défaut de `gpui-component`.

## L'onde

Anneau autour de l'avatar : `r(t) = R + a · sin(12t) · (0,65 + 0,35 · sin(3t + 1))`. L'amplitude `a` suit le volume de la voix : 0 en silence, environ 1,4 en parlant doucement, 3,4 en parlant, 7 en criant, pour un rayon de 60. Voir l'image 10.

L'anneau n'est redessiné que pour ceux qui parlent, à 30 images par seconde au plus.

## Bonshommes, pièces et animations

Tout est en 3D temps réel, rendu par la carte graphique. La référence est jouable : `reference/index.html`. Le détail est dans `docs/09-animation.md` : moteur, familles, états, gestes, réactions, pièces, vie de l'interface.

« Réduire les animations » garde l'onde de la voix, la bouche et les états, et coupe le reste. « Pause en jeu » ne fige que la scène, quand une autre fenêtre est devant ; éteint au départ. Pas de flou d'arrière-plan.

**Avatar :** le bonhomme cadré sur le visage, sur le fond de sa famille, dans un cercle (`maquettes/html/r/av-*`).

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
| 12 | Bonhomme, famille |
| 13 | Bonhomme, visage |
| 14 | Bonhomme, chapeau |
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
| 49 | Bonhomme, couleurs |
| 50 | Vocal, Le toit |
| 51 | Vocal, La station |
| 52 | Vocal, Le lagon |
| 53 | Choisir la pièce d'un vocal |
| 54 | Bonhomme, effets et finition |
| 55 | Menu des gestes en vocal |
| 56 | Planche de la vie : états, gestes, réactions |
| 57 | Bonhomme, tenue |

Comportement des images 21 à 48 : `docs/08-details.md`.

Pas de maquette pour : les onglets Tête et Bouche du créateur (même grille que l'onglet Yeux), une conversation privée ouverte, les autres pages des réglages et la connexion à un compte existant. Les construire avec les mêmes composants, puis les montrer à Alexis à la porte 2.

Les pseudos, messages et jeux visibles sont fictifs. Ne pas les mettre dans l'application.

## Textes

Tutoiement, phrases courtes, casse normale. Un bouton dit ce qu'il fait : « Partager », « Rejoindre », « Créer le serveur ». Une erreur dit ce qui s'est passé et quoi faire.
