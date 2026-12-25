# Prototype : partager un écran ou un jeu sous Windows 11

Question : peut-on publier un écran ou un jeu en 1080p60, encodé par la carte graphique, avec le son du PC mais sans celui d'OndCord ?

Le code n'a jamais tourné sous Windows avec une vraie carte graphique. Le diagnostic est fait pour tout révéler en une fois.

## Essai

À faire dans PowerShell, sans droits d'administrateur. Compter 15 minutes.

1. Copier `proto-capture-windows.exe` dans un dossier vide, puis ouvrir PowerShell dans ce dossier.

   ```powershell
   Unblock-File .\proto-capture-windows.exe
   ```

2. Mettre la fenêtre PowerShell sur l'écran principal, bien visible, et le son du PC à un niveau faible. Deux sons de test vont jouer.

   ```powershell
   .\proto-capture-windows.exe diagnostic
   ```

   Durée : 1 minute environ. Le résumé donne `RÉUSSI` ou `RATÉ` pour chaque étape. Si le programme s'arrête à l'étape N, relancer avec `diagnostic --depuis` suivi de N + 1.

3. Ouvrir `synthese-carte0.h264` avec VLC. **Noter** : la barre blanche défile-t-elle sans à-coups, le carré est-il bien rouge ?

4. Donner l'adresse du salon et un jeton (le prototype de serveur en fabrique un). Le jeton ne s'écrit jamais dans la commande ni dans le journal.

   ```powershell
   $url = Read-Host "Adresse, par exemple wss://livekit.exemple.fr"
   $env:ONDCORD_JETON = Read-Host "Jeton"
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

8. Renvoyer tous les fichiers `journal-*.txt` et les notes. Ils ne contiennent ni jeton, ni adresse du salon, ni nom d'utilisateur, ni titre de fenêtre.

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

- Le son du partage arrive en mono. Le SDK LiveKit 0.15.0 n'annonce pas la stéréo au serveur. Une ligne à ajouter dans le SDK suffit, vérifié avec `rejouer --ton 440`.
- La taille de la vidéo est fixée au démarrage. Une fenêtre agrandie ensuite garde cette taille.

Autres options : `.\proto-capture-windows.exe aide`.

## Construire depuis Linux

```sh
XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin RUSTFLAGS="-C target-feature=+crt-static" \
  ./outils/compiler.sh xwin build --release --target x86_64-pc-windows-msvc -p proto-capture-windows
```

`+crt-static` est obligatoire : le WebRTC précompilé du SDK LiveKit utilise la bibliothèque C statique, et l'édition de liens échoue sans cette option. L'exécutable se suffit à lui-même, sans « Visual C++ Redistributable ».

Fichier produit : `target/xwin/x86_64-pc-windows-msvc/release/proto-capture-windows.exe`.
