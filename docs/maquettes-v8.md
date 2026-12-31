# Passage aux maquettes V8

Les 57 images de `maquettes/` comparées à l’application (`ondcord --apercu <scène>`, 1440 × 900). Source exacte : `maquettes/html/`. Planches côte à côte : `docs/images/v8/`.

| Maquette | État |
|---|---|
| 01-chat | conforme ; absents : les salons vocaux d’exemple en plus (colonne), cadenas d’un salon privé ; la couleur des pseudos vient du bonhomme d’exemple (Nono plus violet) |
| 02-vocal-soundboard | à compléter à la fusion |
| 03-ajout-son | à compléter à la fusion |
| 04-lancer-partage | conforme (Windows) |
| 05-partage-ecran | conforme ; seuls ceux qui parlent sont nommés, « Retour au salon » apparaît au survol |
| 06-amis-profil | conforme ; en plus : la carte du vocal en cours sous les conversations |
| 07-reglages-audio | conforme ; en plus : la croix et la page Confidentialité |
| 08-creation-serveur | conforme ; en plus : « J’ai un code » ; le fond du fromage est plus pâle en bas que sur l’image |
| 09-feu-de-camp-clair | à compléter à la fusion |
| 10-design-system | conforme (exemple `galerie`, page 1) |
| 11-bienvenue | conforme ; illustration de `maquettes/html/r/` |
| 12-bonhomme-famille | conforme ; l’étiquette jaune n’est pas penchée |
| 13-bonhomme-visage | conforme ; curseurs en sept crans (recette de −3 à 3), « Sourcils » en plus sous les curseurs |
| 14-bonhomme-accessoires | conforme ; « Sur le visage » en plus sous les chapeaux |
| 15-micro-et-casque | conforme |
| 16-webcam | conforme |
| 17-pret | conforme ; en plus : les noms au-dessus des bonshommes, dessinés par la vue Salon |
| 18-feu-de-camp-nuit | à compléter à la fusion |
| 19-salon-clair | à compléter à la fusion |
| 20-reglage-apparence | conforme ; vignettes peintes par le moteur |
| 21-menu-serveur | conforme sauf « Mon profil sur ce serveur » et « Copier le lien du serveur » (absents du protocole) |
| 22-menu-message | conforme sauf « Marquer comme non lu » (le serveur n’avance que le repère), « Copier le lien » et « Garder pour plus tard » (absents du protocole) |
| 23-emojis | conforme sauf les émojis du serveur et le « + » (pas d’émojis maison au protocole) |
| 24-stickers | conforme ; le « + » de « Créer » est plein |
| 25-ecrire-un-message | conforme sauf masquer ou renommer une pièce, et l’avancement de l’envoi (données absentes) |
| 26-types-de-messages | bandeau, lien d’échec, « Révéler » conformes ; absents : message vocal, sondage, ligne « a épinglé » (protocole) ; code sans couleurs |
| 27-carte-de-profil | conforme sauf les pronoms et « + » de rôle (absents du protocole) |
| 28-mon-statut | conforme ; bandeau : la pièce où l’on est (l’image montre le campement) ; icônes de présence « record » et « prohibit » faute de disque et de sens interdit dans `assets/icones` |
| 29-menu-micro | à compléter à la fusion |
| 30-clic-droit-en-vocal | à compléter à la fusion |
| 31-vue-grille | à compléter à la fusion |
| 32-qualite-connexion | à compléter à la fusion |
| 33-recherche | résultats conformes ; les puces restent sous le champ, pas dedans |
| 34-boite-de-reception | conforme ; « Pour plus tard » est vide (rien au protocole pour garder un message) |
| 35-aller-a | conforme |
| 36-menu-salon | conforme |
| 37-infobulle-serveur | carte conforme ; sans la ligne du vocal en cours (`serveurs/colonne.rs`) ni les dossiers (phase 3) |
| 38-inviter | conforme ; les amis n’affichent pas « en commun » ni « ami de » |
| 39-membres-et-roles | conforme ; « Journal » et « Sauvegarde » absents, « Autocollants » au lieu de « Émojis et stickers » (pas d’émojis maison) |
| 40-creer-un-salon | à compléter à la fusion |
| 41-notifications-bureau | écart : notifications du système, pas la mise en page dessinée ; zone de notification et réponse directe en phase 3 |
| 42-raccourcis | absente (phase 3) ; les raccourcis réels sont dans les réglages |
| 43-coupure-reseau | bandeau ambre et « Réessayer » ; il reste au-dessus de toute la fenêtre, sans compte à rebours ni « essai 2 » (le client ne les donne pas). Fil de discussion : à compléter à la fusion |
| 44-planche-des-etats | composants conformes (exemple `galerie`, page 6) ; la planche ne reprend pas la présence, les bulles ni l’état vide |
| 45-menu-message-clair | comme 22 |
| 46-reactions | conforme ; l’infobulle s’ouvre sous le curseur, pas au-dessus |
| 47-menu-dossier | absente : les dossiers de serveurs ne sont pas au protocole (phase 3) |
| 48-recherche-filtres | conforme |
| 49-bonhomme-couleurs | écart : douze couleurs au protocole, donc douze crans au lieu d’un dégradé libre ; « Motif » en plus |
| 50-vocal-toit | à compléter à la fusion |
| 51-vocal-station | à compléter à la fusion |
| 52-vocal-lagon | à compléter à la fusion |
| 53-choisir-la-piece | à compléter à la fusion |
| 54-bonhomme-effets | écart : une carte « Selon le perso » en plus ; les finitions montrées sur son bonhomme, pas sur un Esprit |
| 55-gestes | à compléter à la fusion |
| 56-planche-de-la-vie | contrôle : planche des bonshommes, rien à changer dans ces écrans |
| 57-bonhomme-tenue | écart : douze pastilles sans pipette (protocole) ; « Signature » en plus |

Sombre et clair, et clavier : vérifiés par les tests et les scènes `-clair`, pas image par image sous Linux ni macOS.
