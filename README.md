<div align="center">

<img src="docs/images/ondcord.svg" alt="" width="96">

# OndCord

**Un salon pour ta bande, sur ton propre serveur.**

Voix, partage d'écran, discussions et soundboard, pour dix personnes au maximum.<br>
Application native en Rust, pour Windows, Linux et macOS.

[![Alpha 0.7.1](https://img.shields.io/badge/Télécharger-Alpha_0.7.1-FF9ECF?style=for-the-badge&labelColor=17141C)](https://github.com/Courdetenis/ondcord-natif/releases/tag/alpha-0.7.1)
[![Installer un serveur](https://img.shields.io/badge/Installer-un_serveur-FFE066?style=for-the-badge&labelColor=17141C)](deploiement/LISEZ-MOI.md)

<img src="docs/images/salon.jpg" alt="Cinq bonshommes assis sur un canapé pendant un appel, avec la soundboard en dessous">

</div>

## Ce qu'on y fait

- **Parler.** Chacun a son bonhomme en 3D, dans une pièce choisie parmi cinq. Il bouge quand tu parles, et les autres le regardent.
- **Partager son écran.** Jusqu'en 1080p à 60 images par seconde, avec le son du jeu et sans les voix de l'appel.
- **Discuter.** Réponses, réactions, mentions, fichiers, GIF, autocollants, recherche et messages épinglés.
- **Faire du bruit.** 32 sons par serveur, ramenés au même volume. Les bonshommes y réagissent.
- **Rester chez soi.** Les messages, les fichiers et les comptes sont sur ton serveur.

<table>
<tr>
<td width="50%"><img src="docs/images/grille.jpg" alt="La vue Grille, dix bonshommes sur des tuiles de couleur"></td>
<td width="50%"><img src="docs/images/discussion.jpg" alt="Une discussion avec une vidéo, des réactions et une réponse en cours"></td>
</tr>
<tr>
<td align="center">La Grille, à dix</td>
<td align="center">Les discussions</td>
</tr>
</table>

<sub>Images de l'application avec des données d'exemple.</sub>

## Télécharger

| Système | Fichier |
|---|---|
| Windows 11, avec installation | [**Installeur**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Windows-Installeur.exe) |
| Windows 11, sans installation | [**Portable**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Windows-Portable.exe) |
| Linux x86-64 | [**AppImage**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-Linux.AppImage) |
| macOS 14 ou plus récent, Apple et Intel | [**DMG**](https://github.com/Courdetenis/ondcord-natif/releases/download/alpha-0.7.1/OndCord-Alpha-0.7.1-macOS.dmg) |

### Première ouverture

- **Windows** : les fichiers ne sont pas signés. Si SmartScreen s'affiche, choisis « Informations complémentaires », puis « Exécuter quand même ».
- **Linux** : rends le fichier exécutable avec `chmod +x OndCord-Alpha-0.7.1-Linux.AppImage`, puis lance-le.
- **macOS** : glisse OndCord dans Applications. La première ouverture s'autorise dans Réglages Système, Confidentialité et sécurité. Autorise aussi le micro, et l'enregistrement de l'écran pour le partage et le profil « Enceintes ». macOS peut redemander ces autorisations après une mise à jour.

OndCord demande ensuite l'adresse de ton serveur. Il n'existe pas de serveur public.

## Installer un serveur

Il faut une machine Linux avec Docker, allumée en permanence, et une adresse IPv4 publique. Le [guide d'installation](deploiement/LISEZ-MOI.md) explique chaque étape, de la box au premier compte.

## Où en est le projet

C'est une **alpha**. Elle sert à essayer, pas encore à remplacer ton logiciel habituel.

| | Windows 11 | Linux | macOS 14 |
|---|---|---|---|
| Construction et tests automatiques | oui | oui | oui |
| Appel entre de vraies machines | oui | oui | commencé |
| Anti-écho sur de vraies enceintes | à confirmer | à confirmer | à confirmer |

Les nouveautés sont dans les [notes de l'Alpha 0.7.1](https://github.com/Courdetenis/ondcord-natif/releases/tag/alpha-0.7.1). Le détail est dans [l'état du projet](docs/etat.md).

## Construire depuis les sources

Il faut [Rust](https://rustup.rs) et les outils de compilation C++ du système. Sous Linux, la liste des paquets est dans [la CI](.github/workflows/ci.yml).

```bash
git clone https://github.com/Courdetenis/ondcord-natif.git
cd ondcord-natif
./outils/compiler.sh run --release -p ondcord
```

| Dossier | Contenu |
|---|---|
| `crates/interface`, `crates/salon` | les écrans et le salon des bonshommes, avec GPUI |
| `crates/audio`, `crates/video` | la voix, l'anti-écho et les partages, avec LiveKit |
| `crates/capture-*` | la capture propre à chaque système |
| `crates/serveur`, `deploiement` | le serveur Axum et SQLite, dans Docker |
| `docs` | [architecture](docs/03-architecture.md), [audio et vidéo](docs/04-media.md), [design](docs/02-design.md) |

## Crédits

[GPUI](https://www.gpui.rs), [LiveKit](https://livekit.io), [WebRTC](https://webrtc.org), les icônes [Phosphor](https://phosphoricons.com) et les emojis [Fluent](https://github.com/microsoft/fluentui-emoji) de Microsoft.

Le code d'OndCord n'a pas encore de licence.
