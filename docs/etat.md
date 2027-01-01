# Micro qui souffle et bonshommes qui disparaissent

Signalés par Alexis le 1er janvier 2027. Corrigés ici, pas encore publiés.

**Bonshommes.** Certaines textures sont partagées entre plusieurs bonshommes. Un portrait dessiné ou un départ les retirait de la carte graphique alors que la scène n'en avait plus de copie : elle passait à l'image fixe jusqu'au raccroché. Essai sur la carte graphique, cinq pièces : 30 échecs avant, aucun après. Une panne isolée ne suffit plus à passer à l'image fixe, il en faut trois de suite. Pas essayé dans un vrai appel.

**Souffle au moindre bruit.** Un choc ou un clavier ouvrait la porte 400 ms, et le souffle du micro passait avec. RNNoise juge maintenant si c'est une voix. Un choc pris un instant pour de la parole se referme aussi plus vite. Deux voix de synthèse de Windows, souffle fabriqué à -50 dBFS, un choc toutes les deux secondes, réduction « Douce » :

| | Avant | Après |
|---|---|---|
| Temps envoyé pendant les chocs, sans parole | 25 % | 2 % |
| Ce qui passe derrière un choc | -63 dBFS | -77 dBFS |
| Souffle entre les mots | -68 dBFS | -83 dBFS |
| Voix hachée, seul au casque | 0,4 % | 0,6 % |
| Voix perdue après la porte, seul au casque | 0,4 % | 2,4 % |
| Calcul, en part d'un cœur | 0,26 % | 0,62 % |
| Retard ajouté | | 10 ms |

Les 2 % de voix perdue sont des débuts et des fins de mots faibles. **À tester par Alexis :** un vrai casque, avec la personne qui avait le problème. Aucun micro n'a été enregistré.

# Surcouche en jeu (Alpha 0.7)

Consigne : [PROMPT-SURCOUCHE.md](../PROMPT-SURCOUCHE.md). Branche `surcouche`, partie de `jeux` (c93e421). Envoyée et publiée avec l'accord d'Alexis le 1er janvier 2027. Le NAS, c'est Alexis qui s'en occupe ; un serveur 0.6 suffit à la surcouche.

**Testé ici, sous Windows 11 :**

- Avec un faux bureau : elle apparaît et disparaît avec le jeu, le retour au bureau, le raccroché et le réglage ; elle ne dépend pas de « Montrer à quoi je joue » ; aucun dessin quand tout le monde se tait, 20 à 31 images par seconde quand quelqu'un parle ; arrivées, départs, ceux qui parlent seulement ; six places à 100, 150 et 200 % par le calcul, une et dix personnes ; un refus du système ne se répète pas.
- Deux applications contre un vrai serveur et un vrai LiveKit (`crates/interface/essai-a-deux.sh`) : fenêtre réduite, la voix de l'autre bouge son bonhomme, et lui seul, en 0,3 s.
- Vraie fenêtre sur le second écran : elle part 3 ms après le raccroché.
- Écrans 65, 66 et 67 face aux maquettes : `docs/images/v8/surcouche.jpg`.
- Préférences de la 0.6.1 avec cinq raccourcis : relues sans rien perdre.
- Client : 140 essais de l'interface, Clippy sans avertissement. Relecture par un agent qui n'a pas écrit le code : dix points, neuf corrigés ; le dernier, le retour à la 0.6.1, est dans les notes de version.

**Mesures, RTX 3060 Ti, version livrée, six personnes dont deux parlent, fenêtre principale réduite :**

| | Processeur du PC | Carte graphique | Mémoire |
|---|---|---|---|
| Sans surcouche | 0,24 % | 0,00 % | 396 Mo |
| Avec, deux parlent | 0,35 % | 0,07 % | 364 Mo |
| Avec, tout le monde se tait | 0,22 % | 0,00 % | 371 Mo |

Objectifs : 0,5 %, 2 % et 30 Mo de plus. La mémoire varie davantage d'un lancement à l'autre que ce que la surcouche ajoute. Pour refaire : `outils/surcouche.ps1 -Quoi seul`.

**Vingt minutes affichée**, avec une arrivée ou un départ toutes les cinq secondes : mémoire stable à 203 Mo, 729 à 737 ressources ouvertes. L'heure demandée n'a pas été faite : essais arrêtés par Alexis pour sortir la version.

**Pas encore essayé, faute d'un PC libre :** les clics, la molette et le clavier reçus par un jeu sous la surcouche, le focus gardé, et l'effet sur les images par seconde. Les styles de la fenêtre et sa transparence sont vérifiés, pas le passage des clics. À lancer sans toucher au PC pendant trois minutes : `outils/surcouche.ps1 -Quoi gestes`, puis `-Quoi cout`, avec les deux programmes décrits en tête du script. L'installeur a été installé, ouvert et désinstallé par la CI, pas sur ce PC.

**Corrigé dans l'Alpha 0.7.1 :** deux avis RustSec du 31 décembre 2026, sous Linux seulement. `zbus` passe en 5.19.3 et 6.12.0 (RUSTSEC-2026-0752), `zgvariant` en 2.1.0 (RUSTSEC-2026-0751). Les fichiers publiés de l'Alpha 0.7 ont encore les anciennes versions, comme l'Alpha 0.6.

**Linux, dans Docker, et macOS depuis Windows :** le code compile, Clippy sans avertissement pour la partie système. Rien n'y a été lancé : ni la pose, ni la transparence, ni le passage des clics.

**Vu par Alexis :** la surcouche s'affiche sur Rocket League, en fenêtre (1er janvier 2027).

**À tester par Alexis :** les clics et les images par seconde dans un vrai jeu, un jeu en plein écran exclusif (elle doit disparaître), un jeu avec anti-triche, et un écran à 150 %.

# Jeu en cours (Alpha 0.6.1)

Consigne : [PROMPT-JEUX.md](../PROMPT-JEUX.md). Branche `jeux`, partie de `main` (9ac43f2). Terminé le 1er janvier 2027, publié avec l'Alpha 0.7. Le NAS, c'est Alexis qui s'en occupe.

**Testé ici, sous Windows 11 :**

- Deux applications neuves contre un vrai serveur (`crates/interface/essai-a-deux.sh`, essai `jeux::jeux`), avec un faux jeu dans une fausse bibliothèque Steam : vu avec sa durée en 9 s, parti 20 s après la fermeture. Après une coupure réseau, il revient avec la même heure ; fermé pendant la coupure, il ne revient pas. Invisible, masqué ou réglage coupé : effacé chez l'autre en moins de 50 ms. Ce que le client envoie est relu en clair : des noms et des heures, aucun chemin ni autre programme.
- Compatibilité : application 0.6.1 avec l'image publiée du serveur 0.6, jeu sans durée ; code de l'application 0.6 avec le serveur 0.6.1, « Joue à Turbo Colline ». Le programme 0.6 publié n'a pas été lancé : il partage le coffre des mots de passe de Windows avec l'application d'Alexis.
- Écrans 58, 59, 60, 62 et 63 face aux maquettes, en sombre et en clair : `docs/images/v8/jeux.jpg`. La 64 est une planche de règles, face à l'écran en clair.
- Fichiers Steam et Epic d'exemple, entiers, coupés, absents, sur deux disques.
- Interface : 131 essais. Clippy sans avertissement. Relecture par un agent qui n'a pas écrit le code : douze défauts trouvés et corrigés, dont la restauration d'une sauvegarde 0.6, les jeux lancés par le Proton de Valve et le nom d'une personne pris pour un jeu.

**Mesures, sur ce PC, version non optimisée :** un relevé prend 3 ms toutes les 10 s, soit 0,03 % d'un cœur et 0,002 % du processeur. Le premier prend 29 ms. La mémoire passe de 6,1 à 6,3 Mo. Objectifs : 0,1 % et 5 Mo. Pour refaire : `./outils/compiler.sh test -p interface --lib jeu::tests::cout -- --ignored --nocapture`.

**Linux, dans Docker :** serveur (69 essais), détecteur et relevé des programmes essayés, Clippy sans avertissement. Aucun essai sur un vrai bureau, ni avec Proton ou Flatpak. **macOS :** le détecteur et le relevé compilent depuis Windows, rien n'y a été lancé. L'application entière sous Linux et macOS attend la CI.

**À tester par Alexis :** un vrai jeu Steam, un vrai jeu Epic, un jeu avec anti-triche.

# V8 en cours : reprendre ici

Consigne : [PROMPT-CLAUDE-V8.md](../PROMPT-CLAUDE-V8.md). Branche `v8`, partie de `macos` (924f21e). Rien n'est envoyé sur GitHub : l'accord d'Alexis est nécessaire.

| Étape | État |
|---|---|
| 0. Remettre le projet d'aplomb | faite |
| 1. Le vrai salon dans le vrai client | faite, image dans `docs/images/v8/etape-1.jpg` |
| 2. Tout le monde, partout | faite |
| 3. La vie du reste de l'application | faite |
| 4. Prêt pour mes amis (Alpha 0.6) | faite, Alpha 0.6 publiée |

**31 décembre 2026.** Version 0.6.0. Reste à faire, avec l'accord d'Alexis : envoyer la branche sur GitHub, laisser la CI construire Linux et macOS, puis publier avec l'étiquette `alpha-0.6` et mettre le NAS à jour.

**Testé ici, sous Windows 11 :**

- Deux applications contre un vrai serveur et un vrai LiveKit, par `crates/interface/essai-a-deux.sh` : compte et bonhomme créés par l'un et identiques chez l'autre dans la liste, le vocal, la Grille et le profil ; voix, coucou reçu en 11 à 68 ms, son, réaction sur un message, changement de pièce et de tenue, départ, puis tout retrouvé après relance. Sa voix est un son fabriqué, et le serveur tourne dans Docker sur la même machine.
- Mise à jour d'un vrai serveur Alpha 0.5 : comptes, messages et sons gardés, bonshommes convertis, retour en arrière possible.
- Installeur : installation, ouverture, mise à jour et désinstallation avec l'application ouverte. Les réglages restent.
- Les 57 maquettes, voir [maquettes-v8.md](maquettes-v8.md). Les planches ont été relues par un agent qui n'avait pas écrit le code.
- Les critères de `docs/09-animation.md` par des tests, sauf la fenêtre masquée : le rendu s'y arrête avant tout calcul, et la mesure est plus bas.

- Tests sous Windows, sans échec ; Clippy sans avertissement. Sous Linux dans Docker : serveur 66, protocole 10, moteur 3D 14, vue Salon 16. Le client complet sous Linux et macOS attend la CI.

**Mesures, RTX 3060 Ti, 1440 × 900, version livrée :**

| | Images/s | Carte graphique | CPU de la machine | Mémoire |
|---|---|---|---|---|
| Scène seule, 1 perso | 61 | 23 % à 1215 MHz | 1,1 % | 312 Mo |
| Scène seule, 5 persos | 61 | 24 % à 750 MHz | 1,0 % | 332 Mo |
| Scène seule, 10 persos | 61 | 26 % à 855 MHz | 1,7 % | 414 Mo |
| Application entière, 5 persos | non relevé | 15 % | 3,6 % | 362 Mo |
| Application entière, réduite | 0 | 0 % | 0,02 % | non relevé |

La carte ralentit d'elle-même : ramenée à 2100 MHz, la scène coûte 7 à 10 %, mais l'objectif de 15 % affichés n'est pas tenu. L'application entière dépasse aussi de peu ses objectifs à cinq (3 % de CPU, 350 Mo) : GPUI redessine toute la fenêtre à chaque image de la scène. Piste : garder les colonnes en cache.

**À tester par Alexis :** la voix et le partage entre deux vraies machines, le créateur avec le vrai micro, les cartes graphiques AMD et Intel, un vrai Linux et un vrai Mac. `crates/audio` et `crates/video` n'ont pas changé depuis l'Alpha 0.5 ; leurs mesures demandent Linux et n'ont pas été rejouées.

**Limites connues :** liste dans [les notes de l'Alpha 0.6](versions/alpha-0.6.md) et écarts dans `maquettes-v8.md`. L'aperçu du créateur tourne à 69 images par seconde au lieu de 60.

Sous Windows, un dossier `target` au chemin long casse la compilation de WebRTC : régler `CARGO_TARGET_DIR` sur un chemin court. `cmake` manque ici : le serveur se compile et se teste dans Docker.

Aperçu hors ligne du client : `--apercu-salon`, ou `--apercu <scène>` pour tout écran de `ecrans::scenes()`. Tout ce qui suit décrit l'Alpha 0.5, dont le code reste la base.

# État du projet

Mis à jour le 28 décembre 2026. L'historique des sessions précédentes est dans git.

## macOS et serveur, 28 décembre

- **Ordre retenu par Alexis** : macOS dans la CI, essais Windows, sécurité, performances et fuites, écarts V6 et vague E, puis phase 3.
- **macOS, testé dans la CI de la branche `macos`.** `OndCord.dmg` se construit pour Apple et Intel. L'application s'ouvre et tourne encore 15 secondes après.
- **macOS, compilé seulement.** Écran, son, webcam, encodage, touches globales, notifications et trousseau. Clippy et les tests sont passés sur Mac avec `04e37f3`. Sur `a715afd`, les essais du son passent et un essai réseau dépasse son délai trop court. Sa correction, `41a14c7`, n'a pas été rejouée sur Mac : GitHub n'en avait pas de libre.
- **macOS, à tester par Alexis sur un vrai Mac.** Toutes ces fonctions, un appel complet et l'anti-écho. La signature est locale : la première ouverture s'autorise dans Réglages Système.
- **Écho et souffle sans casque, testé ici en simulation.** Premier appel d'Alexis entre un PC et un MacBook : écho avec le gain automatique, souffle constant sans lui. Trois causes. Le gain passait avant la porte et remontait l'écho restant : cela touchait aussi Windows et Linux. La porte prenait un souffle variable pour de la voix, sur les trois systèmes. En « Enceintes » sur Mac, l'anti-écho n'avait plus de référence si l'enregistrement de l'écran était refusé, ou l'avait trop tard. Écho audible, avant puis après : 9 % et 0 % du temps avec le gain, 95 % et 0 % avec une référence en retard de 70 ms, 94 % et 0 % sans référence. Souffle variable à -40 dBFS, réduction « Douce » : 82 % et 25 %.
- **Écho, à tester par Alexis** sur le MacBook, dans les deux profils, avec et sans gain automatique, et sur des enceintes de PC. La voix part 80 ms plus tard en « Enceintes » sur Mac.
- **Alpha 0.5** : version 0.5.0. Une étiquette `alpha-…` publie les fichiers de la CI du même commit, voir `.github/workflows/publication.yml` et `docs/versions/`.
- **Serveur, testé ici sous Linux dans Docker.** 60 tests réussis, un ignoré, et Clippy strict. Les noms de fichiers perdent les caractères qui inversent le sens de lecture.
- **Relu sans essai.** Droits de chaque route, vues SQL, inscription, sauvegarde, restauration, installation, liens et téléchargements du client, blocs `unsafe` des trois plateformes, données reçues pendant un appel. Trois défauts corrigés : place de mixage gardée après une coupure, taille des images reçues, accès partagé dans le son de macOS. La place de mixage n'a pas de test automatique.
- **Windows et Linux, testé dans la CI de la branche `macos`** : compilation, Clippy, tests, puis installation, mise à jour et désinstallation sous Windows. La branche n'est pas fusionnée dans `main`.
- **Coupure réseau, testé ici.** Les messages écrits pendant la coupure partent seuls et dans l'ordre au retour du réseau. Bandeau de la maquette 43 vu en image. À tester par Alexis avec une vraie coupure.
- **Mémoire d'un partage reçu, testé ici sous Windows sans fenêtre.** Réception 1080p : pic propre de 12,5 à 9,5 Mio. Affichage : de 21,9 à 13,9 Mio. Les 711 Mio sous Linux restent à remesurer, et la cible de 350 Mio n'est pas atteinte. L'essentiel semble venir des bibliothèques NVIDIA et Vulkan, à vérifier avec `smaps`.

## Vérifications locales du 27 décembre, en cours

- **Testé ici.** Contrôles RustSec et licences des deux graphes Cargo, compatibilité du correctif D-Bus local (hors contrôle automatique), tests du cache et 59 tests serveur. La revue défensive reste partielle. Rapport de travail privé dans `target/audit/`.
- **Testé ici.** Après ouverture et fermeture de 100 fenêtres GPUI de test, le registre retenait 100 menus. Il en conserve zéro après correction. Les trois tests du composant passent.
- **Testé ici sous Wine.** Trois passages du scénario simulant un encodeur qui retient une image. Le test vérifie l’ordre exact sans temporisation.
- **Testé ici.** Lecture des sons du serveur. Le sinus de 250 ms, présent à gauche seulement, donnait 12 000 échantillons mono. Il donne 24 000 échantillons entrelacés. Le canal droit reste silencieux après mixage. 21 tests audio actifs réussis, puis appel à deux sur PipeWire privé avec coupure et reprise réseau.
- **Testé ici.** Le clavier atteint les curseurs des menus de volume avec haut et bas. Gauche et droite changent la valeur par pas de cinq. Le test vérifie les deux bornes. À 960 × 600 et 18 px, les deux boutons d’un message en échec tiennent sur la ligne suivante, en clair et en sombre.
- **Testé ici.** Les listes du menu commun rendent immédiatement le focus et s’effacent en 120 ms. Réouverture et réduction des animations testées. Les menus avec contrôles libres ou curseurs se ferment directement pour éviter de conserver des cibles de clic. Sept images de `36-fermeture` à 40 ms d’intervalle. Temps CPU médian de cinq rendus optimisés après échauffement, lancement et export PNG inclus, 856 ms avant et 870 ms après. Plages de mesures superposées, coût de l’animation seule indéterminé.
- **Compilé seulement pour Windows.** Capture, tests croisés et Clippy strict sur le client complet. La CI verte de `2922e90` précède ces changements.
- **À tester par Alexis.** NAS, inscription par e-mail, périphériques réels, appel et partage Windows 11, latence NVIDIA, AMD, Intel et HDR. Les paquets déjà préparés ne contiennent pas ces corrections.

### Mesures locales et portée

- Client optimisé, KWin virtuel, profil vierge, avant les retouches des menus. Pendant 30 minutes, les 61 relevés donnent 74 descripteurs ouverts, 30 fils et 60 Mio vidéo. CPU moyen de 0,028 % de la machine. La mémoire résidente passe de 225,2 Mio à 5 s à 228 Mio à 35 s puis 35,7 Mio à la fin. Environ 58 Mio de pages échangées en fin de mesure pendant des compilations. Refaire sans pression mémoire avant de conclure sur la cible de 220 Mio.
- Test GPUI optimisé sans rendu GPU, après un aller-retour d’échauffement entre général et clips. De 69 880 à 69 944 Kio résidents, stable du tour 10 au tour 100, quatre descripteurs, deux fils et aucune page échangée. Durée totale du test 0,64 s. Ce test court ne mesure pas la latence perçue.
- Partage 1440p de synthèse, pic RSS observé de 928 Mio, jusqu’à 50 fils et 287 descripteurs dans le processus des deux clients. Les 711 Mio historiques et la cible de 350 Mio concernent le récepteur seul. Le parcours vérifie aussi la poursuite du son et l’arrêt du décodage quand la fenêtre est cachée.
- Tests locaux du workspace, 288 réussis et 50 ignorés sur la dernière version, dont le test des 100 allers-retours exécuté séparément. Les dix parties de l’essai réel passent. Partage rejoué après cet ajout. Clippy strict Linux sur toutes les cibles. Aucune nouvelle CI distante lancée.
- Restent notamment les mesures longues en appel et en réception isolée, les autres cycles de 100, le démarrage, le défilement, les partages simultanés et les mesures serveur. Les trois audits restent ouverts.

## En bref

- **Phase 0 : finie.**
- **Phase 1 : les sept branches sont fusionnées dans `main`.** Les branches et leurs copies dans `.claude/worktrees/` sont conservées.
- **Porte 1 : à passer par Alexis**, avec [porte-1.md](porte-1.md). La partie technique de la phase 2 attend ses quatre réponses.
- **Design de l'application : construit en entier avant la partie technique**, à la demande d'Alexis. Les 20 maquettes et les écrans sans maquette existent dans `crates/interface/src/ecrans/`.
- **Application branchée au vrai serveur** le 27 décembre 2026 : comptes, serveurs, salons écrits et vocaux, invitations, messages, fichiers, amis, vocal. Voir [branchement.md](branchement.md). Essayée ici de bout en bout en local ; **NAS réel, vrais micros et Windows 11 à essayer par Alexis**.
- **Les sept fonctions du 27 décembre 2026 sont dans `main`** : partage d'écran, webcam, soundboard, touche pour parler, notifications, photo de profil, GIF. Contrats dans [media-branchement.md](media-branchement.md). Essayées avec mires, faux bureau et fausse caméra ; **vrai matériel à essayer par Alexis**.
  - **Ajoutés ensuite dans `main`** : autocollants par serveur, messages épinglés, clic sur une notification, parcours au clavier et noms pour les lecteurs d'écran. Parcours réel : 10 parties. Mise à jour d'une base de `eb50585` essayée dans Docker. Les migrations 0005 et 0006 s'appliquent au démarrage du serveur.
  - Clavier, il reste : un lien dans un message ne s'ouvre qu'à la souris ; Tab passe par chaque message avant le champ d'écriture. Focus visible et vrai lecteur d'écran jamais vérifiés.
  - **Animations** (`crates/interface/src/composants/mouvement.rs`, `crates/salon/src/vue.rs`) : pages, fenêtres, menus, panneaux, nouveaux messages, interrupteurs, repère du serveur choisi, boutons qui s'enfoncent, arrivée d'un bonhomme, élan et étiquette de qui parle. Une fois chacune, rien en boucle au repos. Les voir image par image : `FILM=1` avec l'exemple `ecrans`. Fermeture des fenêtres en 120 ms, survol progressif des lignes et des boutons à icône. Décor vivant (`crates/salon/src/lueurs.rs`) : flamme, guirlande, étoiles ; seule boucle au repos, coupée fenêtre cachée. Processeur mesuré, application entière, 1440 × 900, machine entière : campement de nuit 0,55 % sans et 0,86 % avec, salon de nuit 0,53 % et 0,66 %. « Animer les décors » et « Pause en jeu » (éteint au départ, ne fige que le décor) agissent vraiment. Il manque : fermeture des menus.
  - Les défauts des deux relectures sont corrigés. Parcours réel complet, sept fonctions comprises : `crates/interface/essai-reel.sh <binaire ondcord-serveur> [partie…]`.
  - Paquets : NAS par `outils/paquet-nas.sh` (soundboard essayée dans la vraie image) ; Linux et Windows par la CI de `main`, artefacts `ondcord-linux`, `ondcord-windows-installeur` et `ondcord-windows`, avec le son des partages en stéréo.
  - Reste de la phase 3 : performances (mémoire au-dessus de l'objectif en regardant un partage), accessibilité et clavier, mise à jour intégrée, Flatpak.
  - Voix, onde, webcams, partages et GIF continuent quand la fenêtre est visible sans être active, par exemple sur un second écran pendant un jeu. Ils s'arrêtent fenêtre réduite. Windows ne dit pas quand une fenêtre est entièrement recouverte : elle compte alors comme visible.
  - À trancher par Alexis : l'icône de l'application (onde sur fond rose), et F8 au lieu de « Verr. maj » pour la touche pour parler, que Windows ne sait pas réserver.
- **Premier essai à deux réussi le 27 décembre 2026** : connexion, voix, partage et second écran validés par Alexis. Reste l'ami sur enceintes. Défaut relevé : la voix s'abîme un peu pendant un partage avec le son du système. Ses demandes et les maquettes 21 à 48 sont réparties dans les vagues D et E de [06-plan.md](06-plan.md). **Vague D finie, fusionnée.** Le protocole passe en version 2 : serveur du NAS et applications se mettent à jour ensemble.
- **Maquettes V6** appliquées : thème Réglisse par défaut, cinq ambiances. Ce qui manque écran par écran : [maquettes-v8.md](maquettes-v8.md).
- **Vague D, à savoir** :
  - Voix hachée pendant un partage : en « Casque », l'anti-écho écoutait tout le son du PC. Il n'écoute plus que ce qu'OndCord joue. Appel local avec musique : 33 % de voix perdue avant, 0 % après.
  - Notifications d'un salon ou d'un serveur sans réglage : les mentions seulement. En silence : ni son ni bulle, la pastille garde les mentions. Une seule règle, `Etat::previent`.
  - Les sons déjà ajoutés à une soundboard gardent leur ancienne compression : les ajouter de nouveau. Conversion à 320 kb/s stéréo. Les sons du serveur sont maintenant décodés et mixés en stéréo. L’aperçu local reste mono.
  - Menu sous une modale signalé précédemment, non reproduit sur la création de salon. Le test sélectionne 100 fois une entrée au centre de la modale sans la fermer. Les autres modales restent à vérifier.
  - Le limiteur de sortie baisse tout le mélange quand un son dépasse.
- **Pas encore disponible** dans l'application : voir la liste des écarts V6.

- **Suite demandée par Alexis le 27 décembre 2026**, en vue d'ouvrir le logiciel au monde : audit de sécurité, audit de performances, audit des fuites de mémoire et des bugs, puis plus d'animations.
- **Paquets de `essais/`** : NAS `c6edd04`, applications `b46c547`, à installer ensemble. Pas encore essayés par Alexis.

## L'application

- Lancer : `./outils/compiler.sh run --release -p ondcord`. Elle demande l'adresse du serveur, un pseudo et un mot de passe ; « Créer un compte » demande pseudo, e-mail et mot de passe.
- Parcours complet en local, sans fenêtre ni son : `crates/interface/essai-reel.sh <binaire ondcord-serveur>`. Vocal seul : `crates/audio/essai-appel.sh <essai>`.
- Construire un écran, le photographier et le comparer : [ecrans.md](ecrans.md).
- Données d'exemple : pour les photos et les tests seulement. L'application lancée ne les montre jamais.
- État commun : `src/etat.rs`, rempli par `client-reseau`.
- Réglages locaux gardés dans le dossier de configuration du système. Taille du texte et contraste agissent.

## Niveaux de preuve

| Domaine | Testé ici | Compilé seulement | À tester par Alexis |
|---|---|---|---|
| interface | tests, 20 maquettes comparées une à une sur photos, petite fenêtre 960 × 600 | | souris, clavier, vraie fenêtre |
| salon | 16 tests, jour et nuit comparés aux maquettes 02, 09, 18, 19 | | rien à cette porte |
| serveur | 28 tests, vrai client, vrai LiveKit, box simulée, Debian 13 jetable, relecture de sécurité | | NAS réel, DuckDNS, Caddy, Cloudflare, 4G |
| client-reseau | 14 tests, 1 000 messages à travers une cinquantaine de coupures | | veille, passage Wi-Fi et câble, KWallet |
| capture-linux | mire NVENC, PipeWire privé, chaîne complète avec LiveKit local | | portail, vrai jeu, raccourcis, VAAPI absent |
| capture-windows | 15 tests de calcul ; envoi réseau sous Wine avec une vidéo déjà encodée | capture, encodeur, WASAPI, raccourcis | tout, sur un vrai Windows 11 |
| rendu-video | trois pistes sous KDE Wayland, 4 tests | D3D11 | Windows 11 |
| audio | 6 tests, banc synthétique, appels sur nœuds virtuels | WASAPI | vraies enceintes, vrai ami |

## Mesures

Ryzen 7 5700X, RTX 3060 Ti. CPU en part de la machine entière.

| Quoi | Mesure | Objectif |
|---|---|---|
| Partage émis, mire 1080p60, son exclu, après fusion | 60 i/s, 8 Mb/s, 0,4 % CPU, **476 Mio** | 5 %, 350 Mo |
| Partage reçu et décodé, sans affichage | 60 i/s, 0 perte, latence médiane 18 ms, 0,4 % CPU, **574 Mio** | 8 %, 350 Mo avec affichage |
| Affichage par texture, 30 min, KWin privé | 60 i/s, 0,2 à 0,3 % CPU, 0,7 % d'images perdues, 252 Mio dont 56 propres (constants) | sans fuite en 30 min : tenu |
| Partage reçu, décodé et affiché par le logiciel d'essais, mire 1080p60 | 60 i/s, 0,9 % CPU, **711 Mio** dont 113 propres | 8 %, 350 Mo |
| Application ouverte sur la connexion, au repos, KWin privé | 0,5 % d'un cœur, **231 Mio** | 220 Mo |
| Vue Salon seule à 5 | **212 Mio** | 220 Mo pour toute l'application |
| Double parole simulée, voix coupée de plus de 10 dB | façon A 26 %, B réglé 5 % du temps | |
| Écho après une hausse de volume de 12 dB, simulé | B réglé 5,7 s, B standard 0,7 s | |

**Les objectifs de RAM ne sont pas tenus.** À traiter en phase 2.

## Ce que la phase 1 a appris

- `ashpd` : GPUI impose `async-io`, incompatible avec la fonction `tokio` par défaut. Réglé dans le `Cargo.toml` racine. Chaque branche passait seule, la fusion l'a révélé.
- `libwebrtc.a` contient ses propres `pw_*` : appeler son initialisation avant libpipewire. Fait dans les deux prototypes Linux.
- Le SDK LiveKit 0.15.0 n'annonce pas la stéréo : le son du partage arrive en mono. `outils/stereo.sh` le corrige dans une copie temporaire.
- WebRTC sous Windows demande la bibliothèque C statique : réglé dans `.cargo/config.toml`.
- Sous Linux, deux connexions WebRTC en émission évitent les collisions SDP. En réception, garder la connexion unique, sinon pas de stéréo.
- Le décodeur NVIDIA du SDK garde une image de retard. capture-linux ajoute deux délimiteurs H.264 pour l'éviter. **capture-windows ne le fait pas** : à reprendre en phase 2.
- Le correctif de GPUI (`prototypes/rendu-video/correctif`) reste isolé dans le banc. L'intégrer à l'application demande l'accord d'Alexis, après l'essai sur Windows 11.

## Vocal et serveur : à reprendre

- En « Casque », l'anti-écho se tait tant que rien ne revient au micro. Simulation : voix hachée de 50 à 9 % en regardant un partage avec du son, de 27 à 16 % quand deux personnes parlent en même temps. En contrepartie, casque retiré en plein appel : 1 à 3 s d'écho. À juger à l'oreille.
- WebRTC charge le décodeur NVIDIA sans vidéo : environ 75 Mio de trop pendant un appel.
- Protocole sans route pour : ajouter un ami à un serveur existant, appels privés, transfert de propriété côté écran.
- Aucune commande ne supprime un compte ; 50 comptes au plus.
- Cache local en clair sur le disque, sans limite de taille.

## Non expliqué

- capture-windows : un essai du 25 décembre n'a reçu aucune image. Jamais reproduit.
- capture-linux : une chute ancienne à 1 Mb/s et un son à −55 dB. Jamais reproduits.

## Windows

La CI ouvre l'application et le logiciel d'essais sur Windows Server 2025, sans carte graphique, et les photographie (artefacts `photos-application-windows` et `photo-windows`). Elle n'essaie ni le son, ni la capture, ni la réception.

## Machine

- Compiler : `./outils/compiler.sh`, jamais `cargo` directement. Si sccache échoue : `RUSTC_WRAPPER=/usr/bin/env`.
- Exécutables Windows : artefact `ondcord-essais-windows` de la CI de `main`. En local : `XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin ./outils/compiler.sh xwin build ...`.
- Docker, si le groupe n'est pas actif : `echo 'docker ps' | newgrp docker`.
- Le zsh d'Alexis a des alias d'une lettre : écrire les scripts dans un fichier lancé avec `bash`.
- Logiciel des essais : `prototypes/rendu-video/src/essais.rs` et `reception.rs`. Il lance `proto-audio` et `proto-capture-*` placés à côté de lui. `./outils/essais-linux.sh` pour Linux, la CI pour Windows.
- Paquet du NAS : `./outils/paquet-nas.sh`, installé par `deploiement/installer.sh`, guide `deploiement/LISEZ-MOI.md`. Application Linux : `./outils/application-linux.sh`. Application Windows : artefact `ondcord-windows` de la CI.
- `prototypes/jeton.sh` donne un jeton à un prototype lancé en ligne de commande.
