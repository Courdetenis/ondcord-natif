# Construire un écran

Pour les agents des écrans. Lire aussi `02-design.md`, et `01-produit.md` pour les fonctions du groupe.

## Où

Chaque groupe a son dossier dans `crates/interface/src/ecrans/`. On ne touche à rien d'autre : ni `composants/`, ni `etat.rs`, ni `exemple.rs`, ni les autres dossiers, ni `Cargo.toml`. Un manque dans les parties communes se contourne chez soi et se signale au compte rendu.

- Les vues ont déjà leur nom et la signature de `new` : les garder.
- `etat.rs` : l'état commun, la navigation (`aller`, `ouvrir`, `fermer`, `rejoindre`…), les avatars. Observer l'entité avec `cx.observe`.
- Ce qui ne sert qu'au groupe reste dans la vue. Ses données d'exemple vont dans `ecrans/<groupe>/exemple.rs`, jamais au milieu du rendu.
- Images : `crate::etat::png!("dossier/fichier.png")`, chemin depuis `assets/`. Ajouter les fichiers dans `assets/<groupe>/`.
- Icônes : `assets/icones`, 170 noms Phosphor en `regular` et `fill`. En ajouter depuis `/tmp/claude-1000/s/302616167323/scratchpad/ph/package/assets/{regular,fill}`. Un nom absent ne s'affiche pas, sans erreur.

## Ce qui est attendu

- **La maquette fait foi**, au pixel près si possible : tailles, espaces, textes, graisses, couleurs. Les valeurs exactes sont dans `maquettes/html/<n>.html` et `maquettes/html/style.css`.
- Aucune couleur en dur : `couleurs(cx)` et `jetons`. Pas de vert pour l'interface.
- **Tout réagit** : boutons, onglets, champs, menus, curseurs changent l'état local ou commun. Ce qui demandera le serveur ou le média agit sur les données d'exemple. Aucun bouton mort.
- États vides, erreurs, sombre et clair, clavier (Tab, Entrée, Échap), nom accessible et infobulle sur les icônes seules.
- Fenêtre de 960 × 600 à 2560 × 1440 : rien ne se chevauche, ça défile.
- Aucune boucle de rendu permanente. Rien ne se redessine au repos.
- Textes en français, tutoiement, courts.

## Compiler et regarder

```bash
export RUSTC_WRAPPER=/usr/bin/env
./outils/compiler.sh run -p interface --example ecrans -- <dossier> <début du nom>
```

Photographie sans ouvrir de fenêtre, en 2880 × 1800 (deux fois la maquette). Ajouter à `scenes()` une entrée par état : sombre, clair, chaque onglet, menu ouvert (par `clics`). Réduire l'image, la regarder à côté de `maquettes/<n>.png`, corriger, recommencer jusqu'à ne plus voir d'écart.

Ne jamais ouvrir de fenêtre sur le bureau d'Alexis.

Avant de finir : `cargo fmt --all`, `clippy -p interface --all-targets -- -D warnings`, `test -p interface`. Commits courts en français, souvent, avec la ligne `Co-Authored-By` demandée. Pas de push, pas de fusion.
