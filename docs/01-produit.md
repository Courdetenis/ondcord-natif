# Produit

Public : un groupe d'amis, 4 ou 5 connectés en général, 10 au maximum. Tous ont la fibre. L'un des meilleurs amis d'Alexis écoute souvent sur des enceintes avec un micro studio : c'est le cas de test le plus important.

Chaque fonction liste ses critères d'acceptation. « Maquette » renvoie au numéro de l'image dans `maquettes/`.

## 1. Arrivée d'un nouveau membre (maquettes 11 à 17)

Parcours en quatre étapes après la création du compte : Bonhomme, Micro, Webcam, Prêt. « Retour » est toujours possible. Les étapes Micro et Webcam proposent « Plus tard ».

**Compte.** Inscription uniquement avec une invitation. Pseudo unique vérifié pendant la frappe, mot de passe de 10 caractères minimum. L'e-mail est facultatif : aucun serveur de mail n'est prévu, il ne sert à rien d'autre qu'à l'affichage dans les réglages.

**Bonhomme.** Couleur du corps (8), couleur des joues (6), regard (4), accessoire (9 ou aucun), couleur de certains accessoires, bouton « Au hasard ». L'aperçu change immédiatement.

**Micro.** Liste des micros et des sorties, niveau en direct, enregistrement de 5 secondes puis réécoute, choix « Un casque » ou « Des enceintes ».

**Webcam.** « Mon bonhomme » par défaut, ou une caméra détectée. L'aperçu ne s'allume que sur demande. « Caméra coupée en arrivant » est activé par défaut.

**Prêt.** Micro ouvert à la voix ou avec une touche, puis entrée dans le salon.

Critères :
- Le parcours se termine sans micro ni webcam branchés.
- Fermer l'application en cours de route reprend à la même étape.
- Tout se modifie plus tard dans les réglages.

## 2. Serveurs (maquettes 1 et 8)

Création avec un nom, une image et une ambiance. Quatre images fournies ou un envoi personnel. Ambiances : Cassis, Lait fraise, Caramel, Bleu nuit. Chaque serveur commence avec un salon texte et un salon vocal. Salons texte et vocaux : créer, renommer, réordonner, supprimer. Trois rôles : propriétaire, administrateur, membre. Invitation par code, avec expiration et nombre d'utilisations. Choix du décor par salon vocal : salon ou campement.

## 3. Discussions (maquettes 1 et 9)

Messages en Markdown simple (gras, italique, code, listes, citations, liens), mentions, réactions, réponses, modification et suppression, « untel écrit », messages non lus, recherche. Une mention de soi est surlignée.

Envois, 25 Mo maximum par fichier : images, GIF animés, vidéos, sons et autres fichiers, par le bouton, par glisser-déposer ou en collant. Images, GIF et vidéos s'affichent dans la discussion ; les autres fichiers se téléchargent. Autocollants : une collection par serveur, ajoutée par ses membres, envoyée en un clic.

Critères :
- Un GIF ou une vidéo hors de l'écran, ou une fenêtre en arrière-plan, ne consomme rien.
- 10 000 messages dans un salon : défilement fluide, liste virtualisée.
- Reprise après coupure réseau sans message perdu ni en double.

## 4. Amis, messages privés, profil (maquette 6)

Demande par pseudo, accepter, refuser, retirer, bloquer. Messages privés avec les mêmes fonctions que les salons texte. Présence : en ligne, absent, ne pas déranger, invisible. Profil : pseudo, description de 190 caractères, bonhomme ou photo de profil, serveurs en commun, activité en cours.

La photo de profil reste possible : le bonhomme est l'image par défaut, l'utilisateur peut envoyer une photo à la place. Dans la vue Salon, c'est toujours le bonhomme qui est assis.

## 5. Vocal (maquettes 2, 7, 18, 19)

- Rejoindre en un clic, changer de salon sans coupure perceptible
- Micro coupé, sourdine, volume de 0 à 200 % par personne
- Détection de la voix ou appui pour parler, avec raccourci global
- Profils « Casque » et « Enceintes »
- Réduction de bruit : aucune, douce, forte
- Test de l'anti-écho avec deux courbes : ce que le micro capte, ce que les autres entendent
- **Vue Salon** : bonshommes assis dans le décor, bouche ouverte et étiquette jaune quand ils parlent
- **Vue Grille** : tuiles classiques, obligatoire dès qu'une webcam est active

Critères :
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

32 sons par serveur. Ajout : MP3, WAV, OGG ou FLAC, découpe à 10 secondes maximum, nom, icône, couleur. À l'ajout, le volume est mesuré puis ramené à −14 LUFS avec un plafond de −1 dBTP. Le son est entendu par toutes les personnes du salon vocal. Volume général de la soundboard réglable pour soi. Raccourcis Alt+1 à Alt+9.

Critères :
- Un fichier saturé n'est jamais plus fort que les autres.
- Départ perçu comme simultané chez tout le monde, moins de 200 ms après le clic.
- Une personne sur enceintes ne renvoie pas le son dans son micro.
- Limite anti-spam : 1 son par seconde et par personne.

## 8. Webcam (maquette 16)

720p à 30 images par seconde maximum. Activation depuis la barre d'appel. Flou d'arrière-plan facultatif, en dernier. Priorité basse : après le partage d'écran.

## 9. Apparence et réglages (maquettes 7, 10, 20)

Clair, sombre, automatique selon le système. Décors assortis au mode. Animation des décors désactivable, figée automatiquement quand l'application est en arrière-plan. Taille du texte, contraste, réduction des animations. Raccourcis modifiables. Page Performances : consommation, codec utilisé, encodeur actif, latence.

## 10. Hors périmètre

Mobile, version web, bots, chiffrement de bout en bout, plusieurs instances reliées. Les messages privés sont lisibles par l'administrateur du serveur : l'application le dit clairement dans la page Confidentialité.
