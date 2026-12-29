# Animation : des bonshommes et une application vivants

C'est ce qui fait la différence avec Discord. **Une bouche qui bouge sur un corps figé est un échec.** Ouvrir `reference/index.html` et y passer cinq minutes avant d'écrire du code.

## Références

| Fichier | Contenu |
|---|---|
| `reference/index.html` | la démo jouable : pièces, gestes, états, sons, créateur. S'ouvre directement dans un navigateur, le vrai micro fonctionne en local |
| `reference/ondavatar.js` | les 11 familles, leurs options, matières, visages. Fait foi pour l'apparence |
| `reference/ondvie.js` | états, gestes, regards, particules. Fait foi pour le mouvement |
| `reference/ondpieces.js` | les 5 pièces, places, caméra, objets animés |
| `reference/gens.js` | recettes d'essai |
| `reference/mouvement.json` | valeurs exactes image par image, pour tester le portage |
| `reference/images/` | familles, options, effets, gestes en six temps, pièces de jour et de nuit |

## Le moteur dans l'application

`crates/scene3d`, en Rust avec `wgpu`. Rendu hors écran vers une texture, affichée par `surface-gpu`. Pas de webview, pas de JavaScript livré.

**Géométrie.** Deux voies, à trancher dans le prototype :

1. **Exporter (conseillé).** Un outil de développement lance le code de `reference/` dans un navigateur et écrit les maillages, la hiérarchie et les matières de chaque famille et de chaque option en glTF ou dans un format binaire simple. L'application charge ces fichiers. Fidèle et rapide à faire. Le navigateur sert à fabriquer les fichiers, jamais à l'exécution.
2. **Réécrire** les générateurs de formes en Rust. Plus long, utile seulement si l'export prend trop de place.

**À réécrire en Rust dans les deux cas :** animation, particules, matières (vernis, relief tricoté, fourrure en coques, dessin à contour des farceurs, finitions), visages dessinés dans une texture, famille Pixel en 2D.

**Une recette** est un petit objet JSON versionné, avec les mêmes clés que `reference/gens.js` : `style`, `sig`, `fin`, `effet`, `c1`, `c2`, `c3`, `motif`, `tete`, `oreilles`, `yeux`, `sourcils`, `nez`, `bouche`, `chapeau`, `extra`, `tenue` et les réglages `yt`, `ye`, `yh`, `nt`, `nh`. C'est elle qu'on enregistre et qu'on envoie. Une clé inconnue prend la valeur par défaut.

## Ce que fait un bonhomme

Trois couches s'additionnent en permanence.

**1. Au repos, toujours.** Il respire, cligne des yeux à intervalles irréguliers, balance un peu les bras, tourne la tête, hoche parfois la tête quand quelqu'un parle. Toutes les 5 à 11 secondes, une personne au hasard s'étire, saute, rit ou fait coucou. Chacun a son décalage : deux voisins ne bougent jamais en même temps.

**2. Selon l'état.**

| État | Déclencheur | Corps |
|---|---|---|
| Parle | volume de la voix | bouche au volume, mains qui accompagnent, tête et buste qui bougent, notes quand ça monte |
| Écoute | quelqu'un d'autre parle | tourne la tête vers lui après 0,1 à 0,6 s, hoche la tête |
| Micro coupé | `muet` | vit normalement, bouche fermée |
| Casque coupé | `sourd` | mains sur les oreilles |
| Écrit | `ecrit` | tape au clavier, tête baissée |
| Partage | `partage` | bras tendus devant lui |
| Absent | `absent` | s'endort, respire lentement, Zzz |

**3. Gestes et réactions.** Douze gestes dans `ondvie.js`, durées dans `DUREE`.

| Événement | Réaction |
|---|---|
| Quelqu'un arrive | il tombe du plafond et rebondit dans un nuage ; les autres se tournent vers lui, plusieurs font coucou |
| Quelqu'un part | il rétrécit et disparaît dans un nuage |
| Son de la soundboard | la réaction du son, décalée de 55 ms par personne pour faire une vague |
| Réaction sur un message | l'auteur, s'il est en vocal : rire, cœur ou GG selon l'émoji |
| Changement de pièce | tout le monde arrive dans la nouvelle pièce |
| Changement de tenue en appel | petit saut |

**Particules.** Neuf effets (étincelles, bulles, cœurs, braises, neige, notes, éclairs, pétales, cosmos), choisis ou déduits de la signature et de la finition. Un seul tampon et un seul appel de dessin pour toute la scène.

## Les cinq pièces

| Pièce | Ce qui bouge |
|---|---|
| Le salon | guirlande, onde en néon, lampe à lave, borne d'arcade, poisson dans son bocal |
| Le campement | feu, étincelles, lucioles, étoiles filantes |
| Le toit | néons, train aérien, fenêtres, pétales |
| La station | apesanteur, planètes, robot, hologramme, écrans |
| Le lagon | méduses, poissons, sous-marin, algues, bulles, trésor |

Dix places par pièce, une version de jour et une de nuit, une caméra qui respire lentement. Les objets exacts sont dans `ondpieces.js`.

## La vie du reste de l'application

| Où | Mouvement |
|---|---|
| Liste des vocaux et membres | l'avatar cligne et parle avec la voix, l'onde tourne autour |
| Quelqu'un écrit | son bonhomme en petit, qui tape |
| Rail des serveurs | l'icône rebondit à une mention, se penche au survol |
| Pads | s'enfoncent, une onde part du pad pendant le son, les autres voient qui l'a lancé |
| Réaction | l'émoji saute, le compteur roule |
| Message envoyé | se pose depuis le champ en 180 ms |
| Stickers | animés avec le même moteur, joués deux fois puis figés |
| Menus, fenêtres | 120 à 200 ms, sortie plus rapide que l'entrée |
| Interrupteurs, onglets | ressort court |
| Créateur | le bonhomme réagit à chaque choix, se tourne à la souris, parle avec le vrai micro |
| Chargement, vide, erreur | un bonhomme qui cherche, dort ou se cache |

Le mouvement sert à comprendre ce qui se passe. Rien ne retarde un clic, rien ne clignote, rien ne bouge derrière un texte en cours de lecture.

## Rythme et économie

| Situation | Scène 3D |
|---|---|
| Fenêtre active | 60 images par seconde |
| Fenêtre visible, sans le focus | 30 |
| Partage d'écran émis | 30, résolution × 0,75 |
| Fenêtre masquée ou réduite | arrêt complet, le son continue |

- L'animation avance avec le temps écoulé, jamais par nombre d'images.
- La scène n'est dessinée que si la vue Salon est à l'écran. Les petits avatars partagent un atlas, à 15 images par seconde, et seulement ceux qui sont visibles et changent.
- Si une image dépasse le budget pendant 2 secondes, baisser dans l'ordre : ombres, coques de fourrure, résolution, particules. Les mouvements ne baissent jamais. Remonter après 10 secondes calmes.
- **Animations réduites :** bouche, états et étiquettes seulement ; plus de gestes spontanés, de particules ni de caméra. Suit aussi le réglage du système.

## Critères d'acceptation

1. Capture de 10 secondes sans personne qui parle, 5 bonshommes : chacun a cligné, bougé la tête et respiré. Aucun n'est immobile plus d'une seconde.
2. Une personne parle : sa bouche, ses bras, son buste et sa tête bougent ; au moins trois autres la regardent en moins d'une seconde.
3. Test automatique : pour chaque geste et chaque état de `mouvement.json`, l'écart avec la référence reste sous 0,02 sur chaque colonne.
4. Les 11 familles, les 12 gestes en six temps, les 5 pièces de jour et de nuit sont capturés et comparés côte à côte avec `reference/images/`.
5. Chaque réaction du tableau est déclenchée par un événement réseau réel entre deux clients.
6. Fenêtre masquée : zéro image dessinée, vérifié par compteur.
7. Mesures CPU, GPU, RAM et durée d'image à 1, 5 et 10 bonshommes, comparées à `03-architecture.md`.
