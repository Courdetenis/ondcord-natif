# Porter le moteur 3D en Rust

## Le principe

Traduire `reference/ondavatar.js`, `ondvie.js` et `ondpieces.js` fonction par fonction dans `crates/scene3d`. Environ 200 Ko de code, qui construit toutes les formes par calcul. Aucun modèle à fabriquer, rien à redessiner.

Une traduction couvre d'office toutes les combinaisons : la place d'un chapeau dépend de la forme de la tête, de la famille et des oreilles. Des maillages exportés un par un ne le permettraient pas.

three.js r160 (`reference/three.min.js`, licence MIT) sert de modèle pour les calculs de géométrie et d'éclairage. Lire les sources lisibles de la version 0.160.0 sur npm plutôt que le fichier compressé.

## Ordre conseillé

1. **Géométries de base** : sphère, capsule, cylindre, cône, tore, boîte, plan, octaèdre, icosaèdre, tour (`Lathe` sur une `SplineCurve`), tube (`CatmullRomCurve3`), extrusion avec biseau. Puis les outils de l'ami : `rbox`, `squircle`, `patch`, `extr`, `put`.
2. **Scène** : arbre de groupes, transformations, caméra, matériaux.
3. **Rendu** : tableau ci-dessous.
4. **Visages** : dessinés dans une texture en 2D. Une bibliothèque Rust de dessin vectoriel sur processeur, `tiny-skia` par exemple, remplace le canvas. Redessiner seulement quand la bouche, l'œil ou le clignement change de palier.
5. **Familles** : `S.laine`, `S.poils`, `S.esprit`, `S.mare`, `S.bonbon` d'abord, ce sont celles de la maquette 02. Puis les autres.
6. **Vie** : `ondvie.js`. Les courbes existent déjà dans `scene3d/src/lib.rs` et passent la comparaison. Ajouter regards, clignements, hochements, assise, particules.
7. **Pièces** : `ondpieces.js`, une par une.

## Le rendu à retrouver

| Élément | Réglage de référence |
|---|---|
| Couleurs | textures et couleurs en sRGB, calculs en linéaire, sortie sRGB, aucun tone mapping |
| Matière principale | `MeshPhysicalMaterial` : GGX, rugosité, vernis (`clearcoat`), relief (`bumpMap`), `sheen` (tricot, peluche), `iridescence` (finition holo), émission. Pas de `transmission` |
| Environnement | petite scène de panneaux lumineux filtrée par `PMREMGenerator`, dans `boot()`. **Sans elle, tout paraît mat et plat** |
| Lumières | hémisphère, principale, contre-jour, ponctuelles dans les pièces. Unités de r160 |
| Ombres | une carte 2048 × 2048 dans les pièces, filtrage `PCFSoft`, biais dans `scene()` |
| Fourrure | coques successives, fonction `fur`. À dessiner par instances : la famille Poils fait 170 objets en appels séparés |
| Farceurs | `MeshToonMaterial` et contour par coque inversée, `hullMat` |
| Pixel | image 2D de `draw2d` sur un plan, filtrage au plus proche |
| Transparences | verre, halos et particules après les objets opaques, triés |
| Lissage | MSAA 4× |
| Caméra | fonction `cadre` : l'angle dépend du format de la zone. Taille de rendu = taille réelle × densité de l'écran |
| Noms | fonction `noms` : projection du haut de la tête |

Pour les intensités, comparer d'abord une sphère grise, une sphère vernie et une sphère rugueuse dans les deux moteurs. Les écarts d'éclairage se voient là, et se corrigent une fois pour toutes.

## Taille réelle

| | Objets | Triangles |
|---|---:|---:|
| Laine | 20 | 31 000 |
| Poils | 170 | 286 000 |
| Bonbon | 54 | 95 000 |
| Esprit | 18 | 24 000 |
| Salon | 184 | 117 000 |
| Lagon | 410 | 445 000 |

Relevé sur les recettes par défaut. Regrouper par matière et réutiliser les tampons ; une RTX 3060 Ti n'est pas limitée par ces volumes.

## Vérifier

**`reference/geometrie.json`** : chaque maille avec son nombre de sommets et de triangles, son centre et sa taille dans le monde, sa matière et sa couleur. Contient les 11 familles, 129 variantes d'options, les 11 personnes de `gens.js` et les 5 pièces de jour et de nuit, avec caméra, places et lumières.

1. Test automatique : pour chaque entrée, même nombre d'objets, centre et taille à 0,01 près. Les groupes d'instances se comptent dépliés. Les lignes et la fourrure peuvent être comparées à part.
2. `reference/mouvement.json` : les poses, image par image. Tolérance 0,02.
3. `reference/images/` : comparaison à l'œil, côte à côte, à la même taille. Les scènes `sc/` ont été prises avec `reference/images.js`, fonction `piece`, après cent pas d'animation : la pose exacte peut différer, pas les formes ni les matières.

Pour une nouvelle image de référence, ouvrir `reference/index.html` dans un navigateur sans fenêtre et appeler les fonctions de `reference/images.js`. Ce sont des outils de développement.

## Pièges

- `rng(n)` est un tirage à graine : reprendre le même algorithme, sinon les détails changent de place.
- `put` applique l'échelle dans la géométrie avant de calculer les normales.
- `perso` retire le socle de l'ami avec une règle de taille et de position : reprendre la même.
- Les angles d'Euler sont en ordre XYZ.
- La pièce sans personne doit rester belle : c'est l'image des salons vides.
