# Porte 1 : les essais à deux

Compter une heure, plus l'installation du serveur. Il faut le NAS, un ami, et un PC sous Windows 11. À la fin, quatre réponses : **oui**, **non**, ou **oui avec réserve**.

## Préparation

1. **Serveur.** Suivre [le guide du NAS](../deploiement/LISEZ-MOI.md). Il donne une adresse. Le logiciel d'essais demande aussi un code d'accès : celui de la première installation est gardé et réaffiché. Sur une installation neuve, ajouter une ligne `ONDCORD_CODE_ACCES=` suivie d'un code long dans `/opt/ondcord/.env`, puis `sudo docker compose up -d`.
2. **Windows.** Envoyer `essais/OndCord-Essais-Windows.zip` à l'ami. Tout décompresser, puis ouvrir `OndCord-Essais.exe`. Le programme n'est pas signé : si Windows affiche « Windows a protégé votre ordinateur », cliquer sur « Informations complémentaires », puis « Exécuter quand même ».
3. **Linux.** Ouvrir `essais/linux/OndCord-Essais`. Le partage demande une carte NVIDIA.
4. Entrer l'adresse et le code, puis « Se connecter ».

Le micro et la sortie sont ceux choisis par défaut dans le système. Fermer Discord. Le vocal enregistre le micro et le son du PC sur le disque de chacun : prévenir l'ami.

## Question 4 : la connexion (à faire en premier)

« Tester la connexion dans le navigateur », taper le code, lancer le test : à la maison, chez l'ami, et en 4G avec un téléphone.

**Oui** si `UDP : passe` aux trois endroits.

## Question 1 : la voix avec l'ami sur enceintes

Les deux cliquent sur « Entrer en vocal ». L'ami est sur enceintes.

- Parler seul : est-ce que tu t'entends revenir ?
- Parler en même temps : des mots sont-ils coupés ?
- L'ami lance de la musique : l'entends-tu ?
- L'ami monte fort le volume en pleine phrase : combien de secondes d'écho ? Environ 6 secondes en simulation.

L'ami quitte le vocal, passe sur « Anti-écho : LiveKit », revient, et vous recommencez pour comparer.

**Oui** si l'écho ne gêne pas et que les deux se comprennent en parlant ensemble.

## Question 2 : partager un jeu

« Partager mon écran ». Sous Linux, KDE demande quoi partager. Sous Windows, choisir dans la liste : une fenêtre partage seulement le son de son jeu, un écran partage tout sauf OndCord. L'autre clique sur « Regarder un partage ».

Noter les images par seconde du jeu sans, puis avec le partage. À faire depuis Linux, puis depuis Windows 11.

**Oui** si l'image est fluide, que le jeu ne ralentit pas nettement, et que la voix de l'ami ne revient pas dans le partage.

## Question 3 : le PC de celui qui regarde

Le bandeau posé sur la vidéo donne le CPU, la mémoire et les images par seconde toutes les 10 secondes. Pour entendre le jeu, il faut être dans le vocal. Redimensionner la fenêtre, la réduire, la restaurer.

**Oui** si l'image est fluide et que le CPU reste sous 8 %.

## À renvoyer

Les quatre réponses et le fichier `journal.txt` (« Ouvrir le dossier »). Il ne contient ni le code ni les titres des fenêtres. Ne pas envoyer les enregistrements sans l'accord des deux.
