![Le salon vocal d'OndCord](https://github.com/Courdetenis/ondcord-natif/raw/alpha-0.7.1/docs/images/salon.jpg)

Une petite version de corrections, surtout utile sous Linux. Sous Windows, rien ne change par rapport à l'Alpha 0.7.

> **Sous Linux, mets à jour.** Rien ne change côté serveur : l'Alpha 0.7.1 marche avec un serveur 0.6 ou plus récent.

## Télécharger

| Système | Fichier |
|---|---|
| Windows 11, avec installation | [**Installeur**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Windows-Installeur.exe) |
| Windows 11, sans installation | [**Portable**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Windows-Portable.exe) |
| Linux x86-64 | [**AppImage**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Linux.AppImage) |
| macOS 14 ou plus récent, Apple et Intel | [**DMG**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-macOS.dmg) |

Les empreintes des fichiers sont dans `SHA256SUMS.txt`.

### Première ouverture

- **Windows** : les fichiers ne sont pas signés. Si SmartScreen s'affiche, choisis « Informations complémentaires », puis « Exécuter quand même ».
- **Linux** : rends le fichier exécutable avec `chmod +x OndCord-Alpha-0.7.1-Linux.AppImage`, puis lance-le.
- **macOS** : glisse OndCord dans Applications. La première ouverture s'autorise dans Réglages Système, Confidentialité et sécurité. Autorise aussi le micro, et l'enregistrement de l'écran pour le partage et le profil « Enceintes ». macOS peut redemander ces autorisations après une mise à jour.

## Corrigé

- **Linux** : deux failles dans des composants du système utilisés par OndCord, `zbus` (RUSTSEC-2026-0752) et `zgvariant` (RUSTSEC-2026-0751). Elles pouvaient bloquer l'application, la fermer ou lui faire consommer de la mémoire. L'Alpha 0.6 et l'Alpha 0.7 les ont encore.
- **macOS** : en ajoutant un jeu à la main, OndCord choisit toujours le même programme quand l'application n'indique pas clairement lequel lancer. Avant, le choix pouvait changer.

## La surcouche en jeu

Arrivée avec l'[Alpha 0.7](https://github.com/Courdetenis/ondcord-natif/releases/tag/alpha-0.7), elle montre qui parle par-dessus le jeu. Si tu ne la vois pas, ouvre Réglages, En jeu : choisis la grande taille et monte la visibilité de ceux qui se taisent. C'est aussi là qu'elle se coupe.

## À savoir

- **Le plein écran exclusif cache la surcouche.** Dans les réglages du jeu, choisis « plein écran fenêtré » ou « sans bordure ».
- **Anti-triche** : la surcouche s'est affichée sur Rocket League, sans que cela prouve qu'un anti-triche l'accepte. Dans le doute, coupe-la pour ce jeu.
- Le passage des clics et l'effet sur les images par seconde ne sont pas encore mesurés dans un vrai jeu.
- Sous Linux et macOS, rien n'est essayé sur une vraie machine. Avec GNOME sous Wayland, la surcouche est impossible.
- **Revenir à l'Alpha 0.6** remet les réglages de l'application à zéro. Le compte, les messages et le bonhomme sont sur le serveur et ne bougent pas.
