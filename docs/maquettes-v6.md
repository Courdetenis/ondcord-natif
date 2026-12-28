# Passage aux maquettes V6

Reçues le 27 décembre 2026. Les 48 images ont changé. Source exacte : `maquettes/html/style.css` (jetons en haut) et le HTML de chaque écran. Cocher au fur et à mesure.

Les 48 images ont été comparées une par une à l'application, en sombre et en clair (`cargo` exemple `ecrans`). Le thème, les jetons et les composants communs sont en place ; la palette d'un pad tombe au code près sur l'image.

## Fait

- [x] Réglisse par défaut, Cassis, Caramel, Bleu nuit et Lait fraise au choix ; contrastes de 4,5 vérifiés par un test sur les cinq. La migration 0007 passe les serveurs « Cassis » à Réglisse, et les préférences repartent de Réglisse.
- [x] Accent réservé aux actions ; segments, onglets, lignes actives et sous-menus ouverts en gris ; filets d'un pixel ; rayons ; pastilles ; présence creuse hors ligne ; mention avec son trait ; infobulles claires.
- [x] « 5 sur 10 », présence sous le pseudo, onglets de la page Amis, étiquettes et barre d'appel, pads, étiquette « Direct », quatre cartes de couleur dans Apparence.

## Écarts restants

- [x] 31 : tuiles de la vue Grille en couleur, bonhomme détouré avec ses bras ; définition sur chaque partage. Il salue au lieu de poser la main sur la hanche : c'est la seule pose avec bras des calques.
- [ ] 31 : spectateurs (donnée absente) ; nom du jeu ; image dans l'image.
- [ ] 01 : cloche et boîte de réception dans l'en-tête (la boîte est l'image 34, vague E) ; durée du vocal sur la carte de droite ; cadenas d'un salon privé.
- [x] 25 : réponse et pièces jointes dans le même cadre que le texte ; @tous et @ici avec le nombre de personnes.
- [ ] 25 : « Le prévenir », masquer ou renommer une pièce, avancement de l'envoi (données absentes).
- [x] 26 : bandeau « 3 nouveaux messages » avec « Marquer comme lu ».
- [ ] 26 : lignes « message épinglé ».
- [ ] 27, 28 : carte flottante du profil et statut avec durée (en cours).
- [x] 33, 48 : champ de recherche dans l'en-tête et recherches récentes (en mémoire).
- [ ] 33, 48 : puces dans le champ ; « avant ou après » sur une seule ligne.
- [ ] 22, 30 : « Marquer comme non lu », « Copier le lien », « Garder pour plus tard », « Déplacer vers », « Couper son micro pour tous ».
- [x] 43 : bandeau ambre avec « Réessayer » ; les messages écrits pendant la coupure attendent, puis partent seuls et dans l'ordre. Ils se perdent si l'application se ferme avant.
- [ ] 43 : secondes avant le prochain essai ; « Reconnexion, essai 2 » dans la carte du vocal. Le bandeau reste au-dessus de toute la fenêtre, car il sert à tous les écrans.
- [ ] 39 : date d'arrivée de chaque membre ; « Journal » et « Sauvegarde ».
- [ ] Champs de l'accueil et du parcours en `b2` ; boutons secondaires en `b4` dans les fenêtres.

Gardé en plus de la maquette : le bouton pour ajouter une réaction, la croix des réglages, le volume avant l'ajout d'un son, la page Confidentialité.

Restent aux phases prévues dans [06-plan.md](06-plan.md) : 32, 34, 35, 41, 42, 47, sondages, messages vocaux.

`assets/emojis/rage.png` est toujours vide dans l'archive V6.
