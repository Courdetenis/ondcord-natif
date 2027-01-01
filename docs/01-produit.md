# Produit

Public : un groupe d'amis, 4 ou 5 connectés en général, 10 au maximum. Tous ont la fibre. L'un des meilleurs amis d'Alexis écoute souvent sur des enceintes avec un micro studio : c'est le cas de test le plus important.

Chaque fonction liste ses critères d'acceptation. « Maquette » renvoie au numéro de l'image dans `maquettes/`.

## 1. Arrivée d'un nouveau membre (maquettes 11 à 17, 49, 54 et 57)

Parcours en quatre étapes après la création du compte : Bonhomme, Micro, Webcam, Prêt. « Retour » est toujours possible. Les étapes Micro et Webcam proposent « Plus tard ».

**Compte.** Pseudo unique vérifié pendant la frappe, mot de passe de 10 caractères minimum, e-mail confirmé par un code à 6 chiffres. Si le serveur n'a pas de courriel réglé, l'inscription demande une invitation.

**Bonhomme.** Huit onglets : famille (11), couleurs, tête, yeux, bouche, chapeau, tenue, effets. Toutes les options sont dans `SLOTS` et `RANGES` de `reference/ondavatar.js`, plus `effet` dans `reference/ondvie.js`. Boutons « Au hasard », « Faire parler », qui ouvre la bouche au son du micro, et « Annuler ». L'aperçu change immédiatement. L'aperçu est animé et se tourne à la souris. L'application enregistre une recette, pas une image : voir `docs/09-animation.md`.

**Micro.** Liste des micros et des sorties, niveau en direct, enregistrement de 5 secondes puis réécoute, choix « Un casque » ou « Des enceintes ».

**Webcam.** « Mon bonhomme » par défaut, ou une caméra détectée. L'aperçu ne s'allume que sur demande. « Caméra coupée en arrivant » est activé par défaut.

**Prêt.** Micro ouvert à la voix ou avec une touche, puis entrée dans le salon.

Critères :
- Le parcours se termine sans micro ni webcam branchés.
- Fermer l'application en cours de route reprend à la même étape.
- Tout se modifie plus tard dans les réglages.

## 2. Serveurs (maquettes 1 et 8)

Création avec un nom, une image et une ambiance. Quatre images fournies ou un envoi personnel. Ambiances : Réglisse (par défaut), Cassis, Caramel, Bleu nuit, Lait fraise. Chaque serveur commence avec un salon texte et un salon vocal. Salons texte et vocaux : créer, renommer, réordonner, supprimer. Trois rôles : propriétaire, administrateur, membre. Invitation par code, avec expiration et nombre d'utilisations. Choix de la pièce par salon vocal, parmi cinq : salon, campement, toit, station, lagon (maquette 53).

## 3. Discussions (maquettes 1 et 9)

Messages en Markdown simple (gras, italique, code, listes, citations, liens), mentions, réactions, réponses, modification et suppression, « untel écrit », messages non lus, recherche. Une mention de soi est surlignée.

Envois, 25 Mo maximum par fichier : images, GIF animés, vidéos, sons et autres fichiers, par le bouton, par glisser-déposer ou en collant. Images, GIF et vidéos s'affichent dans la discussion ; les autres fichiers se téléchargent. Autocollants : une collection par serveur, ajoutée par ses membres, envoyée en un clic.

Critères :
- Un GIF ou une vidéo hors de l'écran, ou une fenêtre réduite, ne consomme rien.
- 10 000 messages dans un salon : défilement fluide, liste virtualisée.
- Reprise après coupure réseau sans message perdu ni en double.

## 4. Amis, messages privés, profil (maquette 6)

Demande par pseudo, accepter, refuser, retirer, bloquer. Messages privés avec les mêmes fonctions que les salons texte. Présence : en ligne, absent, ne pas déranger, invisible. Profil : pseudo, description de 190 caractères, bonhomme ou photo de profil, serveurs en commun, activité en cours.

Jeu en cours, reconnu tout seul (maquettes 58 à 64) : nom et durée dans la liste des membres, les vocaux, le profil et la page Amis. Réglages, Confidentialité : tout couper, masquer, renommer, retirer ou ajouter un jeu. Seuls le nom et l'heure de lancement quittent le PC. En mode invisible, personne ne voit le jeu. Sans détail de partie.

Surcouche en jeu (maquettes 65 à 67) : en vocal, les bonshommes des présents s'affichent dans un coin du jeu et celui qui parle s'anime. Tout est automatique. Réglages, En jeu : la couper, sa place, sa taille, qui s'affiche, une touche pour la cacher. Elle ne touche pas au jeu et ne reçoit ni clic, ni touche.

La photo de profil reste possible : le bonhomme est l'image par défaut, l'utilisateur peut envoyer une photo à la place. Dans la vue Salon, c'est toujours le bonhomme qui est assis.

## 5. Vocal (maquettes 2, 7, 9, 18, 19, 50 à 53, 55, 56)

- Rejoindre en un clic, changer de salon sans coupure perceptible
- Micro coupé, sourdine, volume de 0 à 200 % par personne
- Détection de la voix ou appui pour parler, avec raccourci global
- Profils « Casque » et « Enceintes »
- Réduction de bruit : aucune, douce, forte
- Test de l'anti-écho avec deux courbes : ce que le micro capte, ce que les autres entendent
- **Vue Salon** : bonshommes 3D vivants dans une des cinq pièces animées. Corps, regard, mains et bouche suivent la voix et ce qui se passe. Étiquette jaune pour ceux qui parlent
- **Gestes** : dix gestes au menu ou au clavier (55), vus par tout le monde
- **Réactions automatiques** aux arrivées, aux sons, aux réactions et aux états (56)
- **Vue Grille** : tuiles classiques, obligatoire dès qu'une webcam est active

Critères :
- Personne n'est jamais immobile dans la vue Salon, même quand tout le monde se tait.
- Un geste lancé par un ami est visible chez les autres en moins de 200 ms.
- Sur enceintes à volume normal, les autres ne s'entendent pas revenir et la voix locale reste intelligible quand deux personnes parlent en même temps.
- 2 heures d'appel à 5 sans dérive, sans coupure et sans hausse continue de la RAM.
- Débrancher et rebrancher un casque ne coupe pas l'appel.

## 6. Partage d'écran (maquettes 4 et 5)

Choix d'une fenêtre ou d'un écran, 720p ou 1080p, 30 ou 60 images par seconde. Deux interrupteurs : « Son du jeu » et « Sans vos voix ». Côté spectateur : plein écran, image dans l'image, volume séparé, nombre de spectateurs.

Critères :
- 1080p à 60 images par seconde stables sur un Ryzen 7 5700X, une RTX 3060 Ti et 32 Go de RAM, pendant un jeu.
- Aucune voix d'OndCord et aucun son de soundboard dans l'audio partagé.
- Encodage par la carte graphique. Le passage à l'encodage logiciel est signalé à l'écran.

## 7. Soundboard (maquettes 2 et 3)

32 sons par serveur. Ajout : MP3, WAV, OGG ou FLAC, découpe à 10 secondes maximum, nom, icône, couleur. À l'ajout, le volume est mesuré puis ramené à −14 LUFS avec un plafond de −1 dBTP. Le son est entendu par toutes les personnes du salon vocal. Volume général de la soundboard réglable pour soi. Raccourcis Alt+1 à Alt+9. Chaque son a une réaction choisie à l'ajout (danse, sursaut, rire, applaudissements, GG, honte, cœur, saut, aucune) : tous les bonshommes du vocal la jouent.

Critères :
- Un fichier saturé n'est jamais plus fort que les autres.
- Départ perçu comme simultané chez tout le monde, moins de 200 ms après le clic.
- Une personne sur enceintes ne renvoie pas le son dans son micro.
- Limite anti-spam : 1 son par seconde et par personne.

## 8. Webcam (maquette 16)

720p à 30 images par seconde maximum. Activation depuis la barre d'appel. Flou d'arrière-plan facultatif, en dernier. Priorité basse : après le partage d'écran.

## 9. Apparence et réglages (maquettes 7, 10, 20)

Clair, sombre, automatique selon le système. Pièces assorties au mode. Trois niveaux d'animation : complète, douce, réduite. Tout se fige quand la fenêtre est réduite ou entièrement cachée, et continue sur un second écran pendant un jeu. Taille du texte, contraste, réduction des animations. Raccourcis modifiables. Page Performances : consommation, codec utilisé, encodeur actif, latence.

## 10. Hors périmètre

Mobile, version web, bots, chiffrement de bout en bout, plusieurs instances reliées. Les messages privés sont lisibles par l'administrateur du serveur : l'application le dit clairement dans la page Confidentialité.
