# Scènes 3D

Tout est écrit en Python pour Blender, sans fichier `.blend`. Les images des maquettes et de `assets/` viennent de ces scripts.

## Installer

Le module `bpy` 5.3 a servi, avec Python 3.13 :

```bash
uv venv --python 3.13 .venv-blender
uv pip install --python .venv-blender/bin/python bpy numpy
```

Le Blender d'Alexis peut aussi exécuter un script : `blender -b -P script.py -- <arguments>`. Dans ce cas, adapter la lecture de `sys.argv`.

## Scripts

Les lancer depuis ce dossier. Les images arrivent dans `rendus/`, à créer avant.

| Script | Produit | Arguments |
|---|---|---|
| `calques.py` | calques des bonshommes | `<sortie> [taille] [échantillons] [angles]` |
| `salon_nuit.py`, `salon_jour.py` | salon avec ses habitants | `<échelle> <échantillons>` |
| `campement_nuit.py`, `campement_jour.py` | campement avec ses habitants | `<échelle> <échantillons>` |
| `accueil_et_createur.py` | affiche d'accueil, aperçus et vignettes du créateur | `<échelle> <échantillons> hero bigA bigB bigC th` |
| `debout.py` | décor vide du créateur, calques debout et de face | `<assets> [échelle] [échantillons] [filtre]` |
| `avatars.py` | avatars ronds | `<taille> <échantillons>` |
| `images_de_serveur.py` | canapé, feu, clap, fromage | `<taille> <échantillons>` |
| `jeu_fictif.py` | le jeu de course des maquettes, pas pour l'application | `<échelle> <échantillons>` |

`lib.py` contient les matières, les formes et la fonction `char()` qui construit un bonhomme.

Pour un décor vide, remplacer `char` par une fonction qui ne fait rien et retirer le calcul des positions.

## Ajouter un accessoire

1. L'écrire à la fin de `char()` dans `lib.py`, après la ligne `MARK[:]=...`, qui sépare le corps des accessoires.
2. L'ajouter à `ACC` dans `calques.py`, ou à `ACCT` s'il prend la couleur du corps.
3. Relancer `calques.py`, puis `debout.py ../assets`.

Après rendu, la flamme du campement a été réchauffée sur l'image finale. Sans cette retouche, elle paraît pâle.
