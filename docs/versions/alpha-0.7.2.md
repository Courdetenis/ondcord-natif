![Le salon vocal d'OndCord](https://github.com/Courdetenis/ondcord-natif/raw/alpha-0.7.2/docs/images/salon.jpg)

Le micro ne souffle plus au moindre bruit, et les bonshommes ne disparaissent plus du salon.

> **Tout le monde doit mettre à jour.** Le souffle se corrige chez la personne dont le micro souffle, pas chez ceux qui l'écoutent. Rien ne change côté serveur : l'Alpha 0.7.2 marche avec un serveur 0.6 ou plus récent.

## Télécharger

| Système | Fichier |
|---|---|
| Windows 11, avec installation | [**Installeur**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.2/OndCord-Alpha-0.7.2-Windows-Installeur.exe) |
| Windows 11, sans installation | [**Portable**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.2/OndCord-Alpha-0.7.2-Windows-Portable.exe) |
| Linux x86-64 | [**AppImage**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.2/OndCord-Alpha-0.7.2-Linux.AppImage) |
| macOS 14 ou plus récent, Apple et Intel | [**DMG**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.2/OndCord-Alpha-0.7.2-macOS.dmg) |

Les empreintes des fichiers sont dans `SHA256SUMS.txt`.

### Première ouverture

- **Windows** : les fichiers ne sont pas signés. Si SmartScreen s'affiche, choisis « Informations complémentaires », puis « Exécuter quand même ».
- **Linux** : rends le fichier exécutable avec `chmod +x OndCord-Alpha-0.7.2-Linux.AppImage`, puis lance-le.
- **macOS** : glisse OndCord dans Applications. La première ouverture s'autorise dans Réglages Système, Confidentialité et sécurité. Autorise aussi le micro, et l'enregistrement de l'écran pour le partage et le profil « Enceintes ». macOS peut redemander ces autorisations après une mise à jour.

## Corrigé

- **Souffle du micro** : un clavier ou un choc ouvrait le micro, et le souffle d'un casque passait avec. OndCord reconnaît maintenant la voix avec RNNoise, un petit réseau de neurones qui tourne sur ton PC. Avec un casque bruyant simulé, le micro s'ouvre pour rien 2 % du temps au lieu de 25 %.
- **Bonshommes** : ils pouvaient tous disparaître après quelques secondes d'appel, jusqu'à ce qu'on raccroche. Cela touchait toutes les pièces.

## Réduction de bruit

« Douce » est le réglage de départ et utilise déjà RNNoise. « Aucune » s'en passe. Si ton micro souffle encore, essaie « Forte » et coupe le gain automatique.

## À savoir

- La réduction de bruit est mesurée avec des voix et des bruits fabriqués, pas encore avec un vrai casque. Un début ou une fin de mot très faible peut se perdre. Elle ajoute 10 ms de retard.
- **Le plein écran exclusif cache la surcouche.** Dans les réglages du jeu, choisis « plein écran fenêtré » ou « sans bordure ».
- **Anti-triche** : la surcouche s'est affichée sur Rocket League, sans que cela prouve qu'un anti-triche l'accepte. Dans le doute, coupe-la pour ce jeu.
- Le passage des clics et l'effet sur les images par seconde ne sont pas encore mesurés dans un vrai jeu.
- Sous Linux et macOS, rien n'est essayé sur une vraie machine. Avec GNOME sous Wayland, la surcouche est impossible.
- **Revenir à l'Alpha 0.6** remet les réglages de l'application à zéro. Le compte, les messages et le bonhomme sont sur le serveur et ne bougent pas.
