# Passage aux maquettes V8

Les 57 images de `maquettes/` comparées à l’application (`ondcord --apercu <scène>`, 1440 × 900). Source exacte : `maquettes/html/`. Planches côte à côte : `docs/images/v8/`.

| Maquette | État |
|---|---|
| 01-chat | à compléter à la fusion |
| 02-vocal-soundboard | conforme |
| 03-ajout-son | conforme ; en plus : le choix de la réaction des bonshommes (demandé par 01-produit) et le volume du son |
| 04-lancer-partage | conforme (Windows) |
| 05-partage-ecran | conforme ; seuls ceux qui parlent sont nommés, « Retour au salon » apparaît au survol |
| 06-amis-profil | à compléter à la fusion |
| 07-reglages-audio | conforme ; en plus : la croix et la page Confidentialité |
| 08-creation-serveur | conforme ; en plus : « J’ai un code » ; le fond du fromage est plus pâle en bas que sur l’image |
| 09-feu-de-camp-clair | conforme ; Alexis et Zélie échangent leurs places, et « Le Canapé 5 sur 10 » sous le campement (salon d’un autre serveur) n’est pas repris |
| 10-design-system | conforme (exemple `galerie`, page 1) |
| 11-bienvenue | à compléter à la fusion |
| 12-bonhomme-famille | à compléter à la fusion |
| 13-bonhomme-visage | à compléter à la fusion |
| 14-bonhomme-accessoires | à compléter à la fusion |
| 15-micro-et-casque | à compléter à la fusion |
| 16-webcam | à compléter à la fusion |
| 17-pret | à compléter à la fusion |
| 18-feu-de-camp-nuit | comme la 09 |
| 19-salon-clair | conforme |
| 20-reglage-apparence | conforme ; vignettes peintes par le moteur |
| 21-menu-serveur | conforme sauf « Mon profil sur ce serveur » et « Copier le lien du serveur » (absents du protocole) |
| 22-menu-message | à compléter à la fusion |
| 23-emojis | à compléter à la fusion |
| 24-stickers | à compléter à la fusion |
| 25-ecrire-un-message | à compléter à la fusion |
| 26-types-de-messages | à compléter à la fusion |
| 27-carte-de-profil | à compléter à la fusion |
| 28-mon-statut | à compléter à la fusion |
| 29-menu-micro | conforme (menu du bas de colonne) ; les valeurs choisies sont celles de l’exemple |
| 30-clic-droit-en-vocal | écart : « Déplacer vers », « Couper son micro pour tous », « Sortir du vocal » et la latence de la personne sont absents du protocole ; « Exclure » et « Bannir » en plus ; la photo ouvre le menu depuis la colonne, pas depuis le bonhomme |
| 31-vue-grille | conforme ; sans le nom du jeu, les spectateurs ni « Image dans l’image » sur le partage (non fournis) ; coins de la vidéo selon GPUI |
| 32-qualite-connexion | conforme en exemple ; en vrai, la latence et la courbe n’apparaissent que si j’envoie une image (partage ou webcam), et « Trajet » est absent (rien ne le mesure) |
| 33-recherche | à compléter à la fusion |
| 34-boite-de-reception | à compléter à la fusion |
| 35-aller-a | à compléter à la fusion |
| 36-menu-salon | conforme |
| 37-infobulle-serveur | carte conforme ; sans la ligne du vocal en cours (`serveurs/colonne.rs`) ni les dossiers (phase 3) |
| 38-inviter | conforme ; les amis n’affichent pas « en commun » ni « ami de » |
| 39-membres-et-roles | conforme ; « Journal » et « Sauvegarde » absents, « Autocollants » au lieu de « Émojis et stickers » (pas d’émojis maison) |
| 40-creer-un-salon | écart voulu : cinq pièces au lieu de deux, noms de 40 signes (protocole) |
| 41-notifications-bureau | écart : notifications du système, pas la mise en page dessinée ; zone de notification et réponse directe en phase 3 |
| 42-raccourcis | absente (phase 3) ; les raccourcis réels sont dans les réglages |
| 43-coupure-reseau | bandeau ambre et « Réessayer » ; il reste au-dessus de toute la fenêtre, sans compte à rebours ni « essai 2 » (le client ne les donne pas). Fil de discussion : à compléter à la fusion |
| 44-planche-des-etats | composants conformes (exemple `galerie`, page 6) ; la planche ne reprend pas la présence, les bulles ni l’état vide |
| 45-menu-message-clair | à compléter à la fusion |
| 46-reactions | à compléter à la fusion |
| 47-menu-dossier | absente : les dossiers de serveurs ne sont pas au protocole (phase 3) |
| 48-recherche-filtres | à compléter à la fusion |
| 49-bonhomme-couleurs | à compléter à la fusion |
| 50-vocal-toit | conforme ; la ligne sous la soundboard est celle de l’exemple (« Kiwi joue Klaxon ») |
| 51-vocal-station | conforme ; qui parle diffère (exemple) |
| 52-vocal-lagon | conforme ; qui parle diffère (exemple) |
| 53-choisir-la-piece | conforme |
| 54-bonhomme-effets | à compléter à la fusion |
| 55-gestes | conforme |
| 56-planche-de-la-vie | contrôle : planche des bonshommes, rien à changer dans ces écrans |
| 57-bonhomme-tenue | à compléter à la fusion |

Sombre et clair, et clavier : vérifiés par les tests et les scènes `-clair`, pas image par image sous Linux ni macOS.
