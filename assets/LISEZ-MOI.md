# Ressources

| Dossier | Contenu | Licence |
|---|---|---|
| `polices/` | Bricolage Grotesque, Figtree (TTF variables) | OFL, textes joints |
| `icones/` | icônes Phosphor utilisées dans les maquettes, `regular` et `fill` | MIT, texte joint |
| `decors/` | 4 décors vides en 1720 × 1280 et `places.json` | faits pour le projet |
| `bonhommes/` | calques transparents en 512 × 512 et `cadrage.json` | faits pour le projet |

## Assembler un bonhomme

Dans `bonhommes/<angle>/`, empiler : corps, joues, visage, accessoire. Tous les calques ont la même taille et le même cadrage : aucun décalage à appliquer.

- Angles : `face`, `gauche`, `droite`
- Corps : `corail`, `soleil`, `ciel`, `menthe`, `bonbon`, `creme`, `pomme`, `lavande`
- Joues : `peche`, `abricot`, `rose`, `mauve`, `miel`, `menthe`
- Regards : `grands`, `malin`, `content`, `fatigue`, chacun en `ferme` et `parle`
- Accessoires : `casquette`, `casque`, `feuille`, `lunettes`, `noeud`, `cornes`, `bonnet`
- Accessoires de la couleur du corps : `oreilles-<couleur>`, `antennes-<couleur>`

## Placer un bonhomme dans un décor

`cadrage.json` donne `ancre`, le point d'assise en fraction de l'image, et `unite`, la hauteur d'une unité en fraction de l'image.

Pour une place de `decors/places.json` :

```text
taille_affichee = place.echelle / cadrage.unite
gauche = place.x - cadrage.ancre[0] * taille_affichee
haut   = place.y - cadrage.ancre[1] * taille_affichee
```

Le tout en pixels du décor d'origine, puis à l'échelle du décor affiché. De nuit, multiplier par `teinte_nuit`.

Sous chaque bonhomme, dessiner une ombre douce avant le corps : ellipse `#1C0E18` centrée sur le point d'assise, large de 1,24 × `echelle`, haute de 0,36 × `echelle`, floue de 0,09 × `echelle`, opacité 37 %.

`decors/exemple-assemblage.png` montre le résultat attendu, à 10 de nuit et à 5 de jour.

Les places 1 à 5 correspondent aux maquettes. Les places 6 à 10 sont des propositions, à valider à l'œil.
