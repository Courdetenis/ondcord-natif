# Décisions

Détails réversibles tranchés par le chef de projet. Une ligne par décision, la plus récente en bas.

| Date | Décision | Raison |
|---|---|---|
| 25/12/2026 | Rust 1.100.0 | LiveKit 0.15.0 demande 1.97.1, GPUI 1.100.0 : la plus haute des deux |
| 25/12/2026 | Nouveau dépôt public `Courdetenis/ondcord-natif` | accord d'Alexis ; l'ancien `OndCord` reste intact |
| 25/12/2026 | Commits signés avec l'adresse GitHub anonyme | le dépôt est public |
| 25/12/2026 | Pseudo de 2 à 24 caractères, unique sans tenir compte des accents ni des majuscules | la maquette 06 affiche « Zélie » et « @zelie » |
| 25/12/2026 | Message de 4 000 caractères au plus | aucune limite donnée dans `01-produit.md` |
| 25/12/2026 | Une conversation privée est un salon sans serveur | mêmes fonctions que les salons texte, un seul code |
| 25/12/2026 | Le jeton passe dans le premier message du WebSocket | une URL finit dans les journaux du tunnel |
| 25/12/2026 | Un événement que la personne n'a pas le droit de voir laisse un trou dans les numéros | le client ne doit pas y voir une perte |
| 25/12/2026 | Actions GitHub épinglées par empreinte | dépôt public |
| 25/12/2026 | Texte posé sur l'accent : `#2B1025` | valeur de `02-design.md` ; `style.css` en emploie aussi une autre |
| 25/12/2026 | Saturation des avatars appliquée par `crates/salon`, une fois, avant la mise en cache | c'est lui qui fabrique l'image |
| 25/12/2026 | Niveaux audio lus par interrogation, 30 fois par seconde au plus, pendant un appel seulement | contrat `MoteurAudio` inchangé |
| 25/12/2026 | LiveKit annonce d'abord l'adresse locale (`advertise_internal_ip`), la boucle NAT vient en dernier | l'essai simulé marche avec et sans boucle NAT |

## À trancher par Alexis

- **Choix de l'écran sous Wayland (maquette 04).** Wayland interdit à une application de lister les autres fenêtres : KDE affiche sa propre fenêtre de choix. Sous Linux, les vignettes de la maquette ne peuvent pas être montrées avant ce choix. Sous Windows, la maquette est réalisable telle quelle. À montrer à la porte 1.
- **Couleurs de nuit.** Le rendu suit exactement les calques et `teinte_nuit`, mais la maquette 02 est plus vive (ventre d'Alexis : environ `#DD653C` contre `#BD6C57`). Conseil : recaler la teinte sur la maquette.
- **Avatars.** Les calques fournis ont des bras, la maquette n'en montre pas. Conseil : nouveaux calques Blender.
- **À 10 personnes,** les deux de devant sont coupées en bas par le cadrage.
- **Anneau de voix `#FFE066`** peu visible sur Lait fraise.
- **Boutons GIF et autocollants** sur la maquette 01, absents de `01-produit.md`. Conseil : les retirer.
