# Petits détails : menus, états, raccourcis

Complète `01-produit.md` et `02-design.md`. Les numéros renvoient aux images de `maquettes/`. Styles exacts : `maquettes/html/style.css`.

Priorités : **P1** avec la première version utilisable (porte 2), **P2** en phase 3, **P3** si le temps le permet.

## Règles communes des menus

- Fond `pop`, plus clair que le contenu en sombre. Rayon 12 px, marge intérieure 6 px, lignes de 34 px, rayon de ligne 7 px.
- Ligne survolée ou sélectionnée au clavier : couleur d'accent, texte `#2A0F22`. Une ligne dont le sous-menu est ouvert passe en `b4` : une seule ligne en accent à l'écran.
- Icône à gauche, raccourci ou case à droite, chevron pour un sous-menu. Action destructrice en rouge, toujours en dernier, après un filet.
- Un menu s'ouvre à la position du curseur. S'il dépasse de la fenêtre, il se retourne, il ne se coupe pas.
- Un seul menu ouvert à la fois. Sous-menu ouvert après 120 ms de survol, avec un triangle de tolérance pour y aller en diagonale.
- Clavier : flèches, Entrée, Échap ferme un niveau, la première lettre saute à la ligne.
- Une action interdite par le rôle est absente du menu. Une action momentanément impossible est grisée avec une infobulle qui dit pourquoi.
- Infobulle après 400 ms, immédiate si une autre vient de se fermer. Fond clair en mode sombre, foncé en mode clair.

## Serveur et salons

| N° | Élément | Ouverture | Comportement | Priorité |
|---|---|---|---|---|
| 21 | Menu du serveur | clic sur le nom | notifications par serveur : tout, mentions, rien | P1 |
| 36 | Menu d'un salon | clic droit | silence de 15 min, 1 h, 8 h, jusqu'à demain, ou sans fin | P1 |
| 37 | Infobulle d'un serveur | survol dans le rail | nom, qui est en vocal, mentions, non lus | P1 |
| 47 | Dossier de serveurs | glisser un serveur sur un autre | nom, couleur, ouvrir, défaire | P3 |
| 38 | Inviter | menu du serveur | invitation directe ou lien, expiration et nombre d'utilisations | P1 |
| 39 | Membres et rôles | réglages du serveur | trois rôles, exclure, bannir, donner la propriété | P1 |
| 40 | Créer un salon | menu du serveur | discussion ou vocal, pièce, salon privé, nombre de places | P1 |

Salons et serveurs se réordonnent par glisser-déposer. Les catégories se replient, et l'état est retenu par personne. Un salon replié reste visible s'il a des non-lus.

## Messages

| N° | Élément | Ouverture | Comportement | Priorité |
|---|---|---|---|---|
| 22, 45 | Barre et menu d'un message | survol, clic droit | trois réactions récentes, répondre, trois points | P1 |
| 23 | Émojis | Ctrl+E | récents, émojis du serveur, catégories, recherche, `:nom:` dans le texte | P1 |
| 24 | Stickers | icône du champ | les 9 stickers fournis et ceux du serveur | P2 |
| 25 | Champ d'écriture | | réponse, pièces jointes, mentions, brouillon gardé par salon | P1 |
| 26 | Types de messages | | voir la liste ci-dessous | P1 et P2 |
| 46 | Qui a réagi | survol d'une réaction | noms, puis liste complète au clic droit | P1 |
| 48, 33 | Recherche | Ctrl+F | filtres `de :`, `dans :`, `contient :`, `mentionne :`, dates, épinglé | P1 |
| 34 | Boîte de réception | Ctrl+I | mentions, non lus, messages gardés, demandes d'ami | P2 |

Types de messages :

- Messages d'une même personne en moins de 5 minutes : regroupés, heure visible au survol. P1
- Modifié : mention « (modifié) », date complète au survol. P1
- Séparateur « Nouveaux » et barre « 3 nouveaux messages ». P1
- Texte masqué, révélé au clic. P1
- Bloc de code avec bouton copier. P1
- Envoi en cours, envoi raté avec « Réessayer ». P1
- Message système : épinglage, arrivée, changement de nom. P1
- Sondage : 2 à 6 choix, durée, un ou plusieurs votes. P2
- Message vocal : 2 minutes au plus, Opus. P2

« Supprimer » apparaît sur ses propres messages, ou pour un administrateur. « Modifier » apparaît seulement sur les siens. Maj pendant le clic sur « Supprimer » saute la confirmation.

**GIF.** Pas de service externe branché par défaut : il faudrait une clé, et les recherches partiraient chez un tiers. L'onglet GIF montre ceux déjà envoyés sur le serveur et les favoris. Un GIF collé ou glissé s'envoie comme une image. Un service en ligne se décide avec Alexis.

**Aperçu des liens.** Fait par le serveur, avec délai de 3 s et taille limitée. Refuser les adresses du réseau local, sinon un lien pourrait interroger le NAS ou la box.

## Personnes

| N° | Élément | Ouverture | Comportement | Priorité |
|---|---|---|---|---|
| 27 | Carte de profil | clic sur un nom ou un avatar | statut, activité, rôle, note privée, message rapide | P1 |
| 28 | Mon statut | clic sur son nom | présence avec durée, statut écrit avec émoji | P1 |
| 30 | Personne en vocal | clic droit sur le bonhomme, la tuile ou la liste | volume de 0 à 200 % avec repère à 100 %, couper pour soi, couper sa soundboard, déplacer | P1 |

Le volume par personne et les notes sont enregistrés. La note reste sur le serveur mais n'est envoyée qu'à son auteur. Le statut « Absent » arrive seul après 10 minutes sans activité, jamais en vocal.

## Vocal

| N° | Élément | Ouverture | Comportement | Priorité |
|---|---|---|---|---|
| 29 | Menu du micro | clic droit sur le micro | appareil, casque ou enceintes, réduction de bruit, sans quitter l'appel | P1 |
| 31 | Vue Grille | bouton Grille | partage en grand, tuiles dessous, image dans l'image, spectateurs | P1 |
| 55 | Gestes | bouton main de la barre d'appel, ou `G` | dix gestes, chiffres 1 à 0, clic pour lancer, le menu reste ouvert avec Maj | P1 |
| 53 | Décor du salon | menu du salon vocal | cinq pièces, tout le monde change ensemble, réservé aux administrateurs | P1 |
| 32 | Qualité de connexion | clic sur la latence | courbe sur 60 s, pertes, débit, trajet direct ou relayé | P2 |

Même menu sur l'icône casque, avec les sorties. Double-clic sur une tuile : plein écran.

États d'une personne en vocal, image 44 : parle, silence, micro coupé, son coupé, coupée par un administrateur, partage, connexion faible.

## Application

| N° | Élément | Ouverture | Comportement | Priorité |
|---|---|---|---|---|
| 35 | Aller à | Ctrl+K | salons, vocaux, personnes, serveurs, tolère les fautes de frappe | P1 |
| 41 | Notifications et icône de la barre des tâches | | répondre, rejoindre, décrocher, couper le micro | P1, réponse directe P2 |
| 42 | Raccourcis | Ctrl+/ | recherche, modification, conflit signalé | P2 |
| 43 | Coupure réseau | automatique | messages en attente, délai entre essais de 1 à 30 s | P1 |
| 44 | Planche des états | | boutons, champs, salons, voix, confirmation, vide, bulles | P1 |

Les notifications passent par celles du système. Boutons et réponse directe dépendent du système : sous Linux, vérifier ce que le bureau annonce et se replier sur une notification simple. L'aspect de l'image 41 est une cible, pas une garantie.

Raccourcis globaux, même en jeu : micro, son, appuyer pour parler, soundboard, partage, cacher la surcouche. Sous Linux avec Wayland, passer par le portail GlobalShortcuts et prévenir si le bureau ne le propose pas.

## Surcouche en jeu

Images 65 à 67. Une petite fenêtre montre les bonshommes du vocal par-dessus le jeu ; celui qui parle s'anime.

| Élément | Règle |
|---|---|
| Quand | en vocal, un jeu reconnu ouvert, sa fenêtre devant. Le système signale le changement ; macOS, qui ne signale pas les déplacements, est relu deux fois par seconde. Ne dépend ni de « Montrer à quoi je joue », ni des jeux masqués |
| Fenêtre | à la taille de la liste. Laisse passer la souris, la molette et le clavier, ne prend jamais le focus, absente d'Alt+Tab |
| Jamais | entrer dans le jeu, lire sa mémoire, demander des droits administrateur, se cacher des captures d'écran, couvrir l'écran |
| Mouvement | 30 images par seconde au plus quand quelqu'un parle, aucune quand tout le monde se tait |
| Réglages | page « En jeu » : six places, tout le vocal ou ceux qui parlent, trois tailles, discrétion, noms, touche pour la cacher |
| Limites | invisible en plein écran exclusif. Impossible avec GNOME sous Wayland : la page le dit. Ailleurs sous Wayland, un jeu natif de Wayland n'est pas vu, ceux de XWayland le sont |

Aucun anti-triche n'a donné son avis : elle n'utilise que ce que le système offre à toute application, sans garantie.

## Volontairement absents

Fils, forums, annonces, scènes, boosts, boutique, quêtes, niveaux, événements, bots, rôles sur mesure. Inutiles à 10 personnes.
