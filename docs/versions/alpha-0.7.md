![Le salon vocal d'OndCord](https://github.com/Courdetenis/ondcord-natif/raw/alpha-0.7/docs/images/salon.jpg)

Pendant une partie, un coin de l'écran montre tes amis en vocal, et celui qui parle s'anime.

> **Chacun se met à jour quand il veut.** Rien ne change côté serveur : l'Alpha 0.7 marche avec un serveur 0.6 ou 0.6.1.

## Télécharger

| Système | Fichier |
|---|---|
| Windows 11, avec installation | [**Installeur**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7/OndCord-Alpha-0.7-Windows-Installeur.exe) |
| Windows 11, sans installation | [**Portable**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7/OndCord-Alpha-0.7-Windows-Portable.exe) |
| Linux x86-64 | [**AppImage**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7/OndCord-Alpha-0.7-Linux.AppImage) |
| macOS 14 ou plus récent, Apple et Intel | [**DMG**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7/OndCord-Alpha-0.7-macOS.dmg) |

Les empreintes des fichiers sont dans `SHA256SUMS.txt`.

### Première ouverture

- **Windows** : les fichiers ne sont pas signés. Si SmartScreen s'affiche, choisis « Informations complémentaires », puis « Exécuter quand même ».
- **Linux** : rends le fichier exécutable avec `chmod +x OndCord-Alpha-0.7-Linux.AppImage`, puis lance-le.
- **macOS** : glisse OndCord dans Applications. La première ouverture s'autorise dans Réglages Système, Confidentialité et sécurité. Autorise aussi le micro, et l'enregistrement de l'écran pour le partage et le profil « Enceintes ». macOS peut redemander ces autorisations après une mise à jour.

## Qui parle, par-dessus le jeu

- **Elle s'affiche toute seule** quand tu es en vocal et qu'un jeu reconnu est devant. Elle disparaît quand tu reviens au bureau, quand tu raccroches ou quand le jeu se ferme.
- **Elle est faite pour ne pas gêner** : elle laisse passer les clics, la molette et le clavier, et ne prend pas la main. Si un clic se perd dans ton jeu, coupe-la et dis-le.
- **Pour la couper** : Réglages, En jeu, « Voir qui parle par-dessus le jeu ».
- **Au même endroit** : six emplacements, trois tailles, tout le vocal ou seulement ceux qui parlent, les noms ou non, et une touche pour la cacher sans quitter le jeu.

Elle n'entre pas dans le jeu : OndCord pose une fenêtre ordinaire par-dessus, sans lire la mémoire du jeu ni demander de droits administrateur. Elle apparaît donc aussi dans les enregistrements et les partages de tout l'écran.

Le jeu en cours, arrivé avec l'Alpha 0.6.1, se règle dans Réglages, Confidentialité.

## À savoir

- **Le plein écran exclusif la cache.** Dans les réglages du jeu, choisis « plein écran fenêtré » ou « sans bordure ».
- **Anti-triche** : elle n'a pas encore été essayée avec un jeu protégé. Dans le doute, coupe-la pour ce jeu.
- **Linux** : avec GNOME sous Wayland, elle est impossible. La page « En jeu » le dit. Ailleurs sous Wayland, elle voit les jeux qui passent par XWayland, soit presque tous.
- Essayée sous Windows 11 sur un bureau, pas encore avec de vrais jeux, ni pour les clics, ni pour les images par seconde. Sous Linux et macOS, rien n'est essayé sur une vraie machine.
- **Revenir à une version précédente** remet les réglages de l'application à zéro : elle ne connaît pas la sixième touche. Le compte, les messages et le bonhomme sont sur le serveur et ne bougent pas.
