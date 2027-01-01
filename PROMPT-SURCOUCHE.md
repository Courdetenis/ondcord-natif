Ajoute à OndCord une surcouche en jeu : pendant que je joue en vocal, je vois dans un coin de l'écran les bonshommes présents, et celui qui parle bouge. C'est la nouveauté de l'Alpha 0.7.

**Tout est automatique.** Je suis en vocal, un jeu passe devant : elle apparaît. Je reviens au bureau : elle disparaît. Aucune question, aucun réglage à faire.

Cette demande remplace la ligne « surcouche en jeu » de « Volontairement absents », dans `docs/08-details.md`. La crainte des anti-triches y est juste : elle impose la méthode de la partie 1.

# Les maquettes

Dans `maquettes/`, avec les valeurs exactes dans les fichiers HTML de même nom, dans `maquettes/html/`.

| Fichier | Contenu |
|---|---|
| `65-surcouche-en-jeu` | la surcouche sur un jeu. Le `.mp4` montre le mouvement ; le HTML en contient le calcul (`ligneJ` et `image`) et `?t=2.4` fige un instant |
| `66-reglages-en-jeu` | nouvelle page Réglages, « En jeu » |
| `67-planche-surcouche` | états, mesures, lisibilité, durées, règles |

**Commence par la 67.** Le jeu montré est inventé.

# Ce qui existe déjà

Vérifié dans le code de la branche `jeux` et dans les sources de GPUI 0.3.0 :

- `crates/interface/src/jeu.rs` et `crates/jeux` reconnaissent le jeu ouvert.
- `Etat::presents` donne les présents avec `niveau`, micro coupé et sourdine. `lire_niveaux` lit 30 fois par seconde. **Mais `accorder_lecture` s'arrête quand la fenêtre n'est pas visible**, ce qui est le cas normal en jeu.
- `composants/avatar.rs` dessine l'onde. Dans `crates/salon/src/persos.rs`, `avatar` donne un portrait dont la bouche bouge.
- `bureau.rs` gère les raccourcis globaux (`ACTIONS`, cinq entrées, enregistrées dans `Preferences::raccourcis`).
- Sous Windows, `WindowKind::PopUp` ouvre une fenêtre toujours devant et absente de la barre des tâches. **Il manque le passage des clics et l'interdiction de prendre le focus.** Sous Wayland, GPUI a `WindowKind::LayerShell` et `set_input_region`. Sous X11 et macOS, `set_input_region` ne fait rien.

# À construire

## 1. La fenêtre

Une fenêtre à part, transparente, posée au-dessus du jeu. Discord fait pareil depuis 2025.

Ce qui est interdit, sans exception :

- Entrer dans le jeu : aucune injection, aucun accrochage à son rendu, aucune lecture de sa mémoire, aucun droit administrateur.
- Se cacher des captures d'écran (`WDA_EXCLUDEFROMCAPTURE`). Les logiciels de triche le font, et un anti-triche peut s'en méfier.
- Couvrir tout l'écran. La fenêtre a la taille de la liste, pas plus.

Ce qu'elle doit faire :

- **Laisser passer la souris, la molette et le clavier.** Sous Windows, ajoute `WS_EX_LAYERED`, `WS_EX_TRANSPARENT` et `WS_EX_NOACTIVATE` après l'ouverture, depuis `crates/capture-windows`. Elle ne prend jamais le focus, même à l'ouverture, et n'apparaît pas dans Alt+Tab.
- **Suivre le jeu** : même écran que lui, calée sur sa zone visible, avec la bonne échelle. Elle suit s'il change d'écran ou de taille.
- **Ne jamais réduire le jeu** ni le faire sortir du plein écran.

Commence par un essai minuscule de cette fenêtre, avec un faux jeu en plein écran sans bordure. Si GPUI ne permet pas une transparence propre ou des clics qui traversent, dis-le avant d'aller plus loin.

Le code propre à chaque système va derrière un trait de `crates/media-api`. Cette demande vaut accord pour modifier cette crate.

- **Linux** : X11, et Wayland là où `LayerShell` existe. GNOME sous Wayland ne le propose pas : la page de réglages le dit, rien d'autre.
- **macOS** : fenêtre flottante qui ignore la souris, visible au-dessus des applications en plein écran.

Le plein écran exclusif ne peut pas être couvert par cette méthode. Ne cherche pas de contournement.

## 2. Quand elle s'affiche

- Trois conditions à la fois : je suis en vocal, un jeu reconnu est ouvert, **la fenêtre de ce jeu est devant**. Si le système signale les changements de fenêtre active, écoute ce signal au lieu d'interroger en boucle. Il en faut moins d'une demi-seconde.
- Elle ne dépend pas de « Montrer à quoi je joue » ni des jeux masqués. Ces réglages disent ce que voient les autres ; la surcouche ne montre rien à personne. La détection locale continue donc quand ils sont coupés, et rien ne part sur le réseau.
- Tous les présents du salon vocal, moi compris, dans l'ordre du vocal. Parler ne change jamais l'ordre. À dix, tout doit tenir en 1080p.

## 3. Ce qui bouge

La planche 67 donne les durées.

- **Quelqu'un parle** : la bouche suit sa voix, la tête grossit de 7 % au plus et monte de 2 px, l'onde ondule, l'étiquette passe au jaune.
- **Il se tait** : 300 ms sans changement, puis retour au repos en 200 ms. L'étiquette ne clignote pas entre deux mots.
- **Arrivée et départ** : 180 et 120 ms.
- Micro coupé, sourdine et partage d'écran gardent les icônes de l'application.
- Les bonshommes sont les vrais, avec leur recette. Prépare une fois quelques positions de bouche par personne, puis réutilise ces images. **Aucune scène 3D ne tourne pendant le jeu pour la surcouche.**

## 4. Les performances

C'est le point le plus important : une surcouche qui fait perdre des images ne sert à rien.

- Les niveaux se lisent si la fenêtre principale est visible **ou** si la surcouche est affichée. Ne réveille pas le reste de l'application : fenêtre réduite, sa scène 3D et ses animations restent arrêtées.
- Au plus 30 images par seconde quand quelqu'un parle. Zéro quand tout le monde se tait. La fenêtre est détruite ou cachée quand elle ne sert pas.
- Objectifs, surcouche affichée et deux personnes qui parlent : moins de 0,5 % du processeur de la machine, moins de 2 % de la carte graphique, moins de 30 Mo en plus.
- Mesure aussi son effet sur un programme d'essai en plein écran sans bordure, sans limite d'images : images par seconde moyennes et 1 % les plus lentes, sans puis avec. Objectif : moins de 2 % d'écart. Donne les chiffres même s'ils sont mauvais.

## 5. Les réglages

Page « En jeu », maquette 66, sous Confidentialité :

- « Voir qui parle par-dessus le jeu », **activé par défaut**, mises à jour comprises.
- Six emplacements à choisir dans l'aperçu. En haut à gauche au départ. À droite de l'écran, la ligne s'inverse.
- Tout le vocal, ou seulement ceux qui parlent. Taille : 0,8, 1 ou 1,25. Discrétion de ceux qui se taisent, 70 % au départ. Noms affichés ou non.
- Une touche pour la cacher, sans valeur au départ pour ne gêner aucun jeu. C'est une sixième action : **les préférences déjà enregistrées avec cinq raccourcis doivent se relire sans rien perdre.** Un test le vérifie.
- Chaque changement se voit tout de suite dans l'aperçu, et en jeu si la surcouche est affichée.

# Comment travailler

- Lis `CLAUDE.md`, puis le début de `docs/etat.md`. L'Alpha 0.6.1 sur la branche `jeux` avait des changements non enregistrés : termine-la et enregistre-la d'abord. Pars ensuite de là, sur une branche `surcouche`.
- Avance dans l'ordre des parties, un commit court en français par partie. Fais-le toi-même ; un agent `relecteur` passe à la fin.
- Ne lance aucun de mes jeux. Écris un petit programme d'essai qui joue le rôle du jeu, en fenêtre et en plein écran sans bordure, et qui note les clics et les touches qu'il reçoit.
- Ajoute les écrans à `ecrans::scenes()`. Capture-les, pose-les à côté des maquettes, regarde les deux et corrige jusqu'à ne plus voir d'écart. Pour la surcouche, compare aussi cinq instants du `.mp4`.
- Rien ne change dans le protocole ni sur le serveur.

# C'est fini quand

1. Application neuve, sans toucher à un réglage : en vocal, le faux jeu passe devant et la surcouche apparaît. Retour au bureau, appel raccroché ou jeu fermé : elle disparaît.
2. Le faux jeu reçoit tous les clics, mouvements, tours de molette et touches, y compris sous la surcouche, et ne perd jamais le focus.
3. La voix d'un deuxième client fait bouger le bon bonhomme, fenêtre principale réduite. Ajoute ce cas à `essai-a-deux.sh`.
4. Essayé à 100 %, 150 % et 200 % d'échelle, dans les six emplacements, à une et à dix personnes. Sur deux écrans si ce PC les a, sinon dis-le.
5. Une heure affichée, avec arrivées et départs, sans fuite de mémoire.
6. Les mesures de la partie 4 sont dans `docs/etat.md`.
7. Une planche `docs/images/v8/surcouche.jpg` montre les écrans face aux maquettes.
8. Tests et Clippy passent sous Windows. Dis clairement ce qui n'a pas été essayé sous Linux et macOS.

Termine par la version 0.7.0, ses notes (elles disent où couper la surcouche et qu'un jeu en plein écran exclusif la cache), `docs/01-produit.md`, `docs/08-details.md` et `docs/etat.md` à jour, et l'installeur Windows construit.

Demande-moi avant tout envoi vers GitHub, toute publication et toute action sur le NAS. Pour le reste, décide et note-le dans `docs/decisions.md`.

Dans ton compte rendu, donne-moi la liste courte de ce que je dois essayer avec mes vrais jeux, dont un avec anti-triche. Ne dis pas qu'un anti-triche l'accepte sans l'avoir vu.
