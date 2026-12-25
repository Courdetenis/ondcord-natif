# Partage Linux

Prototype NVENC pour Linux avec NVIDIA, CUDA, EGL et PipeWire. Le chemin VAAPI reste à faire. Depuis la racine, avec Python 3 et les bibliothèques de la CI, compiler en annonçant la stéréo du partage. Le script appelle compiler.sh avec une copie temporaire de LiveKit 0.15.0. Il ne modifie ni le registre ni le verrou.

```bash
./outils/stereo.sh build -p proto-capture-linux
b=target/debug/proto-capture-linux
"$b" raccourcis
env -u LIVEKIT_URL "$b" partager --source synthetique --fichier /dev/null --duree 15
```

Le dernier essai utilise une mire GPU sans réseau. Le portail GlobalShortcuts v2 est détecté sur KDE Wayland. La liaison demande un identifiant .desktop installé et une autorisation humaine avec `raccourcis --app IDENTIFIANT --demander --duree 30`. Appui et relâchement en jeu restent à vérifier.

## À deux avec un vrai jeu

Chaque personne doit disposer de LIVEKIT_URL et LIVEKIT_JETON dans son environnement, avec des identités distinctes pour le même salon. Utiliser un jeton court du serveur, jamais sa clé secrète. Le spectateur lance d'abord la commande suivante. Elle mesure le décodage sans afficher ni jouer le son.

```bash
target/debug/proto-capture-linux recevoir --duree 75
```

Puis l'émetteur choisit la fenêtre dans le portail. Pour l'audio, remplacer le nom du programme par celui du jeu et vérifier les liens PipeWire. Sans --application, tous les flux non marqués sont inclus, y compris les appels d'autres applications. Omettre --avec-son pour l'image seule.

```bash
target/debug/proto-capture-linux partager --avec-son --application NOM_DU_JEU --duree 60
```

Relever les images/s et les pertes, le débit demandé et réel, la mémoire et le CPU. Ici 100 % représente un cœur. Diviser par le nombre de processeurs logiques pour comparer au budget global. La latence entre deux PC exige des horloges synchronisées. Le mode --wav garde le son en mémoire jusqu'à la fin, le réserver aux essais courts avec accord de tous.

## Testé ici

- RTX 3060 Ti, mire 1080p60 seule pendant 8 s, après démarrage 60 i/s, 7,95 à 8,06 Mb/s, 312 Mio. Sur LiveKit local avec le son, environ 480 Mio côté émetteur et 563 Mio côté récepteur lors du premier comparatif. Le budget mémoire est dépassé.
- PipeWire privé, tons synthétiques de 440 Hz à gauche et 880 Hz à droite, chacun à −12 dB. Avec le SDK standard les deux tons sont à −18 dB des deux côtés. Le SDK omet le champ stereo de AddTrackRequest. Le renseigner pour ScreenshareAudio rétablit les deux voies à −12 dB. L'ancien relevé à −55 dB n'a pas été reproduit.
- Vidéo publiée avant le son, demande WebRTC à 1 s de 5,17 Mb/s sans son et 4,89 avec son, puis environ 8 Mb/s. Inverser les pistes et les publier ensemble n'a pas éliminé les collisions SDP. Deux connexions à l'émission les ont supprimées dans les journaux de test. Il faut conserver une connexion unique à la réception pour la stéréo. La baisse initiale existe aussi sans son. La chute historique à 1 Mb/s reste inexpliquée. Ne pas imposer 8 Mb/s contre la régulation réseau.

À tester par Alexis sur un vrai jeu, avec le portail et un ami. Comparer les FPS du jeu avant et pendant, vérifier que ni la voix de l'ami ni sa soundboard ne reviennent dans le partage.
