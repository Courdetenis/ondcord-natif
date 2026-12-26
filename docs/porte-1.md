# Porte 1 : les essais à deux

Compter une heure et demie. Il faut le serveur sur le NAS, un ami, et un PC sous Windows 11. À la fin, quatre réponses : **oui**, **non**, ou **oui avec réserve**.

Prévenir l'ami : l'essai de voix enregistre son micro et le son de son PC, sur son propre disque. Fermer Discord et tout ce qui est privé.

## Préparation

1. Installer le serveur en suivant [le guide du NAS](../prototypes/serveur/LISEZ-MOI.md). Garder l'adresse `https://DOMAINE_API` et le code d'accès.
2. **Windows (l'ami et le PC Windows 11).** Sur la page GitHub du dépôt : Actions, dernière exécution verte de `main`, fichier `ondcord-essais-windows` en bas de page (compte GitHub nécessaire, sinon le lui envoyer). Décompresser dans un dossier vide, y ouvrir PowerShell. Les programmes ne sont pas signés : Windows peut afficher un avertissement.
3. **Linux.** À la racine du dépôt :

```bash
./outils/stereo.sh build --release -p proto-capture-linux
```

```bash
./outils/compiler.sh build --release --locked -p proto-audio
```

Chaque commande ci-dessous demande le code d'accès au clavier, puis obtient un jeton neuf. Un jeton sert dix minutes pour entrer et donne à chacun une identité différente. Remplacer `https://DOMAINE_API`. Taper `ADRESSE` tel quel : le script le remplace.

## Question 4 : la connexion (à faire en premier)

Ouvrir `https://DOMAINE_API/`, taper le code, lancer le test : en 4G, puis à la maison, puis chez l'ami.

**Oui** si `UDP : passe` aux trois endroits.

## Question 1 : la voix avec l'ami sur enceintes

Linux :

```bash
./prototypes/jeton.sh https://DOMAINE_API target/release/proto-audio appel --identite alexis --facon b --sans-temoin --dossier essai-b
```

Windows :

```powershell
powershell -ExecutionPolicy Bypass -File jeton.ps1 https://DOMAINE_API .\proto-audio.exe appel --identite ami --facon b --sans-temoin --dossier essai-b
```

L'ami est sur enceintes. `q` puis Entrée pour finir.

- Parler seul : est-ce que tu t'entends revenir ?
- Parler en même temps : des mots sont-ils coupés ?
- L'ami lance de la musique : l'entends-tu ?
- L'ami monte fort le volume en pleine phrase : combien de secondes d'écho ? C'est le point faible mesuré, environ 6 secondes en simulation.

Puis recommencer avec `--facon a --dossier essai-a` pour comparer. En cas de retour gênant avec B, essayer aussi `--facon b --anti-echo sdk`.

**Oui** si l'écho ne gêne pas et que les deux se comprennent en parlant ensemble.

## Question 2 : partager un jeu en 1080p60

Lancer d'abord la question 3 chez celui qui regarde.

Linux (KDE demande quelle fenêtre partager ; `NOM_DU_JEU` est le nom du programme du jeu) :

```bash
./prototypes/jeton.sh https://DOMAINE_API target/release/proto-capture-linux partager --avec-son --application NOM_DU_JEU --duree 120
```

Windows 11, d'abord le contrôle de la carte graphique (il capture une minute d'écran et de son, sur le PC seulement), puis la liste des fenêtres, puis le partage :

```powershell
.\proto-capture-windows.exe diagnostic
```

```powershell
.\proto-capture-windows.exe lister
```

```powershell
powershell -ExecutionPolicy Bypass -File jeton.ps1 https://DOMAINE_API .\proto-capture-windows.exe partager --source fenetre:0x1234 --son jeu --url ADRESSE --duree 120
```

Noter les images par seconde du jeu sans, puis avec le partage. Garder les lignes affichées. Essayer aussi F8 en jeu : `.\proto-capture-windows.exe raccourci --touche F8 --duree 30`.

**Oui** si le partage reste vers 60 images par seconde, que le jeu ne ralentit pas nettement et que la voix de l'ami ne revient pas dans le partage.

## Question 3 : le PC de celui qui regarde

Aucun prototype ne reçoit **et** affiche à la fois. L'essai se fait en deux moitiés, plus un contrôle à l'œil.

1. Recevoir et décoder, sous Linux seulement. 100 % vaut ici un cœur : diviser par le nombre de fils du processeur.

```bash
./prototypes/jeton.sh https://DOMAINE_API target/release/proto-capture-linux recevoir --duree 150
```

2. Afficher, sous Windows, avec une mire :

```powershell
.\proto-rendu-video.exe --piste texture --format nv12 --duree 120 --releve 30
```

Cliquer sur le bouton posé sur la vidéo, redimensionner, réduire puis restaurer la fenêtre.

3. Juger l'image à l'œil : dans un navigateur, `https://meet.livekit.io`, onglet `Custom`, avec l'adresse `wss://DOMAINE_VOIX` et un jeton copié dans le presse-papiers par la commande suivante. Le CPU du navigateur ne compte pas pour OndCord. Ce site appartient à LiveKit et n'a pas été essayé ici.

```powershell
powershell -ExecutionPolicy Bypass -File jeton.ps1 https://DOMAINE_API cmd /c 'echo %LIVEKIT_JETON%|clip'
```

**Oui** si l'image est fluide et que les deux moitiés additionnées restent sous 8 % du processeur.

## À renvoyer

Les quatre réponses, les lignes affichées par les programmes, et les choix de `decisions.md`. Relire les journaux avant de les envoyer. Ne jamais envoyer le code d'accès, un jeton ou le `.env`.
