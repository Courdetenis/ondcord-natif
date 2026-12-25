# Prototype : partager un écran ou un jeu sous Windows 11

Question : peut-on publier un écran ou un jeu en 1080p60, encodé par la carte graphique, avec le son du PC mais sans celui d'OndCord ?

## Résultats du 25 décembre 2026

**Testé ici.** Sous Linux, les 15 tests de calcul et de lecture H.264 passent. Sous Wine, `rejouer` envoie au serveur LiveKit 1.14.1 local une mire H.264 de 600 images déjà encodée, en boucle. Un second client Linux décode les images et mesure le son, sans le jouer.

| Essai | Images envoyées | Réception stabilisée | Débit moyen de la mire | Aller-retour | Pertes | Demandes PLI |
|---|---:|---|---:|---:|---:|---:|
| Avant corrections, 15 s, tons 440 et 880 Hz | 897 | 1080p60 | 6,3 Mb/s | 1 ms | 0 % | 1 |
| Après corrections, même essai | 897 | 1080p60 | 6,3 Mb/s | 1 ms | 0 % | 2 |
| Après corrections, annonce stéréo, 15 s | 896 | 1080p60 | 6,3 Mb/s | 1 ms | 0 % | 2 |

Un autre essai sans son a repris la durée de 14 s et la même mire que le test interrompu. Les deux exécutables (ancien, puis corrigé) ont envoyé 835 puis 837 images, sans perte signalée, pour un aller-retour de 5 puis 1 ms.

Le premier essai du tableau a démarré avec une charge moyenne sur une minute de 3,29 pour 16 fils. La panne précédente (aucune image reçue, aller-retour de 4,6 s) ne s’est pas reproduite. Sa cause reste inconnue. Avec le SDK d’origine, les deux tons arrivent au même niveau à gauche et à droite (−32 dB). Avec l’annonce stéréo, à la 14e seconde, le 440 Hz arrive à −26 dB à gauche et −106 dB à droite, le 880 Hz à −109 dB à gauche et −26 dB à droite. La mire ne passe ni par WASAPI ni par l’encodeur matériel.

**Compilé seulement.** L’exécutable x86-64 inclut la capture Windows Graphics Capture, la conversion D3D11, l’encodage Media Foundation, les files audio WASAPI sans verrou et les raccourcis Raw Input.

**À tester par Alexis.** Sous Windows 11, vérifier en jeu la fluidité, la charge de la carte, le son par processus et les raccourcis.

## Essai

À faire dans PowerShell, sans droits d'administrateur. Compter 15 minutes.

1. Copier `proto-capture-windows.exe` dans un dossier vide, puis ouvrir PowerShell dans ce dossier.

   ```powershell
   .\proto-capture-windows.exe aide
   ```

2. Mettre la fenêtre PowerShell sur l'écran principal, bien visible, et le son du PC à un niveau faible. Deux sons de test vont jouer. Le diagnostic capture temporairement l’écran principal et le son du PC en local. Fermer les contenus privés avant de commencer. Utiliser un dossier vide pour chaque essai, les fichiers existants sont protégés.

   ```powershell
   .\proto-capture-windows.exe diagnostic
   ```

   Durée : 1 minute environ. Le résumé donne `RÉUSSI` ou `RATÉ` pour chaque étape. Si le programme s'arrête à l'étape N, relancer avec `diagnostic --depuis` suivi de N + 1.

3. Ouvrir `synthese-carte0.h264` avec VLC. **Noter** : la barre blanche défile-t-elle sans à-coups, le carré est-il bien rouge ?

4. Donner l'adresse du salon et un jeton (le prototype de serveur en fabrique un). Le jeton ne s'écrit jamais dans la commande ni dans le journal.

   ```powershell
   $url = Read-Host "Adresse, par exemple wss://livekit.exemple.fr"
   $jeton = Read-Host "Jeton" -AsSecureString
   $env:ONDCORD_JETON = [System.Net.NetworkCredential]::new("", $jeton).Password
   $jeton.Dispose()
   ```

5. Partager l'écran pendant une minute, avec une vidéo et de la musique. Quelqu'un regarde depuis un autre PC.

   ```powershell
   .\proto-capture-windows.exe partager --source ecran:0 --url $url --duree 60
   ```

   **Noter** : image nette, son présent, cadre jaune autour de l'écran ou non, retard ressenti.

6. Lancer un jeu, trouver sa fenêtre, puis la partager deux minutes en jouant.

   ```powershell
   .\proto-capture-windows.exe lister
   .\proto-capture-windows.exe partager --source fenetre:0x1234 --son jeu --url $url --duree 120
   ```

   **Noter** : images par seconde du jeu sans et avec le partage, son du jeu seul ou non, et dans le Gestionnaire des tâches (Performance, GPU) si « Video Encode » monte.

7. Vérifier le raccourci dans le jeu : appuyer plusieurs fois sur F8, une fois longuement.

   ```powershell
   .\proto-capture-windows.exe raccourci --touche F8 --duree 30
   ```

8. Effacer le jeton de la session, relire les journaux `journal-*.txt` et retirer toute information privée avant de transmettre les résultats.

   ```powershell
   Remove-Item Env:ONDCORD_JETON
   ```

## Lire les mesures

| Colonne | Sens |
|---|---|
| captées | Images reçues de Windows. Peu d'images si rien ne bouge : c'est normal |
| encodées | Images sorties de l'encodeur. Objectif : 60 quand l'écran bouge tout le temps |
| perdues | Encodeur ou carte graphique en retard. Objectif : 0 |
| écartées | Images en trop d'un écran plus rapide que 60 Hz. Normal |
| répétées | Dernière image renvoyée 4 fois par seconde quand rien ne bouge. Normal |
| encodage | Temps entre l'entrée et la sortie de l'encodeur. Objectif : moins de 16 ms |
| CPU | Part de toute la machine, pas d'un seul cœur |

## Si une étape rate

- **Encodeurs H.264 matériels** : installer le dernier pilote de la carte graphique. Une édition N de Windows demande le « Media Feature Pack » dans les fonctionnalités facultatives.
- **Capture de l'écran, aucune image** : la fenêtre PowerShell doit rester visible sur l'écran principal, elle fait bouger l'image.
- **Son par application** : demande Windows 11 et une sortie audio non coupée.
- **Raccourci** : Windows cache les touches quand une fenêtre lancée en administrateur est au premier plan. Certains anti-triche aussi.
- **Jeu en plein écran exclusif, image noire** : essayer le mode « fenêtré sans bordure », ou `--source ecran:0`.
- **Images perdues pendant un jeu** : relancer avec `--priorite 7`, puis limiter les images par seconde du jeu. Noter la différence.
- **HDR actif** : les couleurs partagées seront délavées. Ce prototype ne convertit pas le HDR.

## Limites connues

- Le SDK LiveKit 0.15.0 d’origine n’annonce pas la stéréo au serveur. La variante expérimentale renseigne `AddTrackRequest.stereo` seulement pour la piste audio du partage.
- La taille de la vidéo est fixée au démarrage. Une fenêtre agrandie ensuite garde cette taille.

Autres options : `.\proto-capture-windows.exe aide`.

## Construire depuis Linux

Version expérimentale stéréo avec le script de `main`. Le script utilise une copie de LiveKit 0.15.0 et ne modifie pas le registre Cargo.

```sh
XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin RUSTFLAGS="-C target-feature=+crt-static" \
  ./outils/stereo.sh xwin build --release --target x86_64-pc-windows-msvc -p proto-capture-windows
```

Version de référence avec le SDK d’origine (réception en mono). Les deux commandes écrivent au même emplacement.

```sh
XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin RUSTFLAGS="-C target-feature=+crt-static" \
  ./outils/compiler.sh xwin build --release --target x86_64-pc-windows-msvc -p proto-capture-windows
```

`+crt-static` est obligatoire : le WebRTC précompilé du SDK LiveKit utilise la bibliothèque C statique, et l'édition de liens échoue sans cette option. L'exécutable se suffit à lui-même, sans « Visual C++ Redistributable ».

Fichier produit : `target/xwin/x86_64-pc-windows-msvc/release/proto-capture-windows.exe`.
