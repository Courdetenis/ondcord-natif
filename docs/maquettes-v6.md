# Passage aux maquettes V6

Reçues le 27 décembre 2026. Les 48 images ont changé. Source exacte : `maquettes/html/style.css` (jetons en haut) et le HTML de chaque écran. Cocher au fur et à mesure.

## Commun (thème, jetons, composants)

- [ ] Ambiance `Reglisse` dans le protocole et le thème, par défaut en sombre. Lait fraise en mode sombre prend Réglisse. La migration 0007 passe les serveurs « Cassis » à Réglisse, et les préférences repartent de Réglisse.
- [ ] Valeurs de tous les jetons, jeton `pop` (menus, cartes flottantes), voix en clair `#E3A500`, succès, danger `#D93A41`, texte d'erreur, voile `#050307a6`, ombres.
- [ ] Rayons : lignes 8, boutons, champs et pads 10, images, cartes et menus 12, fenêtres 16. Lignes de menu 34 px, rayon 7.
- [ ] Accent seulement sur : bouton principal, interrupteur, curseur, champ actif, ligne de menu survolée, pastille de non-lus, icône du salon actif. Segments, onglets, ligne active et sous-menu ouvert en `b4`. Un seul bouton en accent par zone (« Écrire » d'un profil devient rose, « Ajouter » en pointillé).
- [ ] Boutons et champs : filet intérieur de 1 px, plus de contour blanc. Champ actif : anneau de 2 px. Bouton secondaire en `b4` dans une fenêtre ou un menu. Bouton `bad` rouge et texte blanc.
- [ ] Pads : 20 % de la couleur sur `b2` et filet à 16 % ; en clair 55 % sur blanc. « Ajouter » : fond vide, pointillé.
- [ ] Titres : h1 20/28, h2 17/24, h3 15/22, bienvenue 34/40. Grandes icônes de rail 46 px, rayon 14, repère de 4 px en accent.
- [ ] Étiquettes de nom : 28 px, rayon 9, fond `#17121A`, contour blanc de 2 px. Barre d'appel : `#17121AF2`, filet `#ffffff26`, bouton actif `#ffffff24` avec icône rose, plus de contour blanc épais.
- [ ] Présence : point hors ligne creux (anneau). Curseur : bouton de 16 px.
- [ ] Mention de soi : 9 % de voix sur `b2` et trait de 3 px à gauche. Réaction à soi : 20 % d'accent et filet à 65 %.
- [ ] Infobulle claire en sombre, foncée en clair, avec sa flèche.

## Colonne, rail, en-têtes

- [ ] Nom du serveur suivi d'un filet ; « 5 sur 10 » à droite d'un salon vocal occupé ; salon privé avec un cadenas ; salon muet grisé.
- [ ] Bas de colonne sur fond à part, avec la présence écrite sous le pseudo (« En ligne »).
- [ ] En-tête d'un salon texte : cloche, épingle, recherche, boîte de réception avec point, membres.
- [ ] Carte du vocal (panneau de droite) : « 5 en vocal, 1 h 12 ».
- [ ] « Zélie écrit » avec trois points.

## Écrans

- [ ] 03, 04, 08 : fenêtres sur `b2`, cinq ambiances en pastilles « onde », cases à cocher.
- [ ] 05 : barre sous l'image, sans cadre ; « Direct », définition et spectateurs en haut à droite.
- [ ] 06 : onglets Tous, En ligne, En attente, Bloqués ; profil avec « Écrire » en accent.
- [ ] 07 : courbes dans une carte `b0`, curseurs alignés.
- [ ] 11 à 17 : étapes en trait de 4 px, choix et cartes en `b2` avec filet, e-mail avant le mot de passe.
- [ ] 20 : « Couleur du mode sombre » en quatre cartes (Réglisse, Cassis, Caramel, Bleu nuit).
- [ ] 21, 22, 36 : sous-menu ouvert en `b4`, choix en accent, « Appuyer pour parler » en case.
- [ ] 25 : réponse, pièces jointes et texte dans un seul cadre ; @tous et @ici avec le nombre de personnes.
- [ ] 26 : bandeau « 3 nouveaux messages depuis 21:02 » et « Marquer comme lu ».
- [ ] 27, 28 : carte de profil et statut.
- [ ] 31 : partage en grand, étiquettes en haut, commandes en bas à droite, bande de tuiles colorées.
- [ ] 33, 48 : champ de recherche dans l'en-tête, filtres en menu dessous, recherches récentes, résultats avec portrait et aperçu.
- [ ] 39 : page Membres avec colonnes Arrivée, Vu, Rôle, menu « ⋮ » et rail de réglages coloré.
- [ ] 44 : planche des états : vérifier chaque état un par un.

Restent aux phases prévues dans [06-plan.md](06-plan.md) : 32, 34, 35, 41, 42, 43, 47, sondages, messages vocaux.

`assets/emojis/rage.png` est toujours vide dans l'archive V6.
