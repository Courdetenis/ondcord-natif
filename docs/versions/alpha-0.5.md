![Le salon vocal d'OndCord](https://github.com/Courdetenis/ondcord-natif/raw/alpha-0.5/docs/images/salon.jpg)

Première version publique d'essai d'OndCord. Il faut un serveur OndCord pour s'y connecter : demande l'adresse à la personne qui l'héberge, ou [installe le tien](https://github.com/Courdetenis/ondcord-natif/blob/alpha-0.5/deploiement/LISEZ-MOI.md).

## Télécharger

| Système | Fichier |
|---|---|
| Windows 11, avec installation | [**Installeur**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.5/OndCord-Alpha-0.5-Windows-Installeur.exe) |
| Windows 11, sans installation | [**Portable**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.5/OndCord-Alpha-0.5-Windows-Portable.exe) |
| Linux x86-64 | [**AppImage**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.5/OndCord-Alpha-0.5-Linux.AppImage) |
| macOS 14 ou plus récent, Apple et Intel | [**DMG**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.5/OndCord-Alpha-0.5-macOS.dmg) |

Les empreintes des fichiers sont dans `SHA256SUMS.txt`.

### Première ouverture

- **Windows** : les fichiers ne sont pas signés. Si SmartScreen s'affiche, choisis « Informations complémentaires », puis « Exécuter quand même ».
- **Linux** : rends le fichier exécutable avec `chmod +x OndCord-Alpha-0.5-Linux.AppImage`, puis lance-le.
- **macOS** : glisse OndCord dans Applications. La première ouverture s'autorise dans Réglages Système, Confidentialité et sécurité. Autorise aussi le micro, et l'enregistrement de l'écran pour le partage et le profil « Enceintes ». macOS peut redemander ces autorisations après une mise à jour.

## Nouveautés du 28 décembre 2026

### Voix

- **Écho sans casque.** Le gain automatique ne remonte plus l'écho ni le souffle, et le micro reste fermé quand il n'entend que les enceintes. Corrigé pour Windows, Linux et macOS.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-557051e-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/557051e)
- **Écho sur Mac en « Enceintes ».** L'anti-écho fonctionne aussi quand macOS ne livre pas le son du système.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-6740813-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/6740813)
- **Voix au casque.** Ta voix est moins hachée quand les autres parlent ou pendant un partage.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-903f97d-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/903f97d)
- **Coupure réseau.** Une personne qui revient ne garde plus deux places dans le mixage.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-e59b31d-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/e59b31d)

### macOS

- **Première version Mac.** Écran, son, webcam et raccourcis.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-e4d1519-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/e4d1519)
- **Une image disque** pour les Mac Apple et Intel.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-592106a-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/592106a)

### Discussions

- **Messages écrits pendant une coupure.** Ils partent seuls, dans l'ordre, au retour du réseau. Un bandeau prévient et propose « Réessayer ».<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-cd07b47-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/cd07b47)
- **Recherche dans l'en-tête**, avec les recherches récentes.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-6f2292c-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/6f2292c)
- **Réponse et pièces jointes** dans le cadre du champ d'écriture.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-9991ebc-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/9991ebc)
- **Bandeau des nouveaux messages** aux couleurs du thème.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-b728fd0-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/b728fd0)

### Appels

- **Grille en couleur.** Chaque bonhomme est en grand sur sa tuile.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-ebb8627-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/ebb8627)
- **Bonhommes détourés, avec leurs bras.** La bouche suit la parole.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-0c0b88e-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/0c0b88e)

### Mémoire et fiabilité

- **Partage reçu.** Une copie de chaque image en moins.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-ec56d70-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/ec56d70)
- **Affichage du partage.** L'image affichée est rendue avant de convertir la suivante.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-864d91a-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/864d91a)
- **Images reçues.** Leurs dimensions sont vérifiées.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-527d8a1-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/527d8a1)
- **Noms de fichiers.** Les caractères qui inversent la lecture sont retirés.<br>[![Voir le commit](https://img.shields.io/badge/Voir_le_commit-06ff5d2-FF9ECF?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/commit/06ff5d2)

[![Toutes les différences](https://img.shields.io/badge/Toutes_les_différences-du_jour-FFE066?labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/compare/66d67f8...alpha-0.5)

## À savoir

- La correction de l'écho est mesurée en simulation, pas encore sur un vrai Mac. Au casque, le profil « Casque » reste le bon choix.
- Un ventilateur très fort peut encore passer par moments. La touche pour parler l'évite.
- Sur Mac, l'application se construit et s'ouvre, mais la dernière série de tests automatiques n'a pas pu tourner. Les appels, le partage et la webcam manquent encore d'essais sur de vraies machines.
- Regarder un partage prend encore plus de mémoire que prévu.
- Le protocole n'a pas changé : un serveur déjà en version 2 du protocole n'a pas besoin de mise à jour.
