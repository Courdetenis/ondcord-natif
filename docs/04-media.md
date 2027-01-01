# Audio et vidéo

C'est la partie risquée du projet. Elle se prouve en phase 1, avant l'interface.

## Voix

### Chaîne d'entrée

Micro → 48 kHz mono, blocs de 10 ms → anti-écho → filtre de WebRTC → RNNoise → porte → gain → Opus → LiveKit.

RNNoise (`nnnoiseless`) est un réseau de neurones : il enlève les bruits qui bougent, et sa chance de parole ouvre la porte à la place du détecteur de WebRTC. « Douce » et « Forte » le gardent toutes les deux et règlent le filtre de WebRTC. « Aucune » s'en passe. Il ajoute 10 ms de retard.

Banc : `crates/audio/src/essais/banc_bruit.rs`. Il lit deux voix, `voix0.wav` et `voix1.wav` (mono, 48 kHz, 16 bits), dans le dossier `ONDCORD_VOIX`. Les voix fabriquées des autres essais ne conviennent pas au réseau : leurs consonnes sont du bruit pur, qu'il enlève.

### Deux façons de faire

**A. `PlatformAudio` du SDK LiveKit.** Le SDK gère les périphériques et applique le traitement de WebRTC. Simple. Limite : la référence de l'anti-écho est seulement ce que le SDK joue lui-même.

**B. Chaîne maison.** Capture et lecture natives, module APM du SDK utilisé seul, avec `process_reverse_stream` pour lui donner la référence de notre choix, puis envoi par `NativeAudioSource`.

Commencer par A. Passer à B pour le profil « Enceintes » si A ne suffit pas.

### Le cas des enceintes

Trois sons sortent des enceintes : les voix des amis, la soundboard, et le reste du système (jeu, musique).

- Les voix et la soundboard doivent passer par le même mixage que la référence de l'anti-écho. **Un son de soundboard joué par une autre sortie audio reviendrait dans le micro.**
- Pour annuler aussi le jeu et la musique, la référence doit être tout ce que joue la sortie : loopback WASAPI sous Windows, source « monitor » de PipeWire sous Linux. Seule la façon B le permet.
- Micro et enceintes sur deux appareils différents : leurs horloges dérivent. Mesurer le retard en continu et rééchantillonner.

### Tests obligatoires

1. Un interlocuteur parle, micro ouvert à côté des enceintes, volume moyen puis fort
2. Deux personnes parlent en même temps
3. De la musique passe sur les enceintes
4. Un son de soundboard est joué
5. Micro sur interface USB, enceintes sur la carte mère
6. Changement de volume système pendant l'appel

Enregistrer l'entrée et la sortie de chaque test en WAV pour pouvoir comparer.

### Réglages

- Opus 64 kb/s mono pour la voix, FEC et DTX activés. 128 kb/s stéréo pour le son d'un partage, sans aucun traitement de voix.
- Profil « Casque » : traitement léger. Profil « Enceintes » : anti-écho complet.
- Fil audio prioritaire, tampons sans verrou, pas d'allocation.

## Son du partage sans les voix

**Windows 11.** Loopback WASAPI par processus, avec `ActivateAudioInterfaceAsync` :
- écran entier : `PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE` avec le processus d'OndCord
- fenêtre : `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE` avec le processus du jeu

Exige Windows build 20348 ou plus, donc Windows 11. Le SDK LiveKit ne fournit pas cette fonction : elle est à écrire.

**Linux.** Pas d'équivalent tout prêt. Avec PipeWire, relier à notre nœud de capture chaque flux de sortie sauf ceux d'OndCord, et suivre les flux qui apparaissent ou disparaissent. Reconnaître nos flux par une propriété posée sur nos nœuds, pas par leur nom.

Test : pendant un partage avec son, un ami parle et joue un son. Rien des deux ne doit s'entendre dans l'enregistrement du partage.

## Partage d'écran, émission

Codec : H.264, 1080p à 60 images par seconde, 8 Mb/s, pas de B-frames, latence minimale, une image clé sur demande. Pas de simulcast.

**Ce que fait le SDK 0.15.0 (vérifié dans son code)**

- Encodage matériel sous Linux : NVENC (si les en-têtes CUDA sont présents à la compilation) et VAAPI
- **Aucun encodeur matériel sous Windows**
- Un chemin pour les images déjà encodées, sur toutes les plateformes : `NativeVideoSource::new_encoded`, `capture_encoded_frame`, `take_keyframe_request`

**Stratégie commune : encoder nous-mêmes et publier par le chemin pré-encodé.**

| | Windows 11 | Linux |
|---|---|---|
| Capture | Windows Graphics Capture, textures D3D11 | portail ScreenCast, PipeWire, DMA-BUF |
| Conversion NV12 | processeur vidéo D3D11 | GPU |
| Encodage | encodeur H.264 matériel de Media Foundation (NVIDIA, AMD et Intel) | NVENC, sinon VAAPI |
| Secours | encodage logiciel du SDK, signalé à l'écran | idem |

Alternative à comparer dans le prototype : GStreamer, avec la source `source-gstreamer` de `livekit-capture`. Beaucoup moins de code, mais une dépendance lourde à livrer sous Windows. Décider sur mesures.

L'image reste dans la mémoire de la carte graphique de la capture à l'encodage. Mesurer le coût dans un vrai jeu.

## Partage d'écran, réception

- Le SDK décode H.264 par NVIDIA sous Linux si CUDA est présent. Sinon, dont toujours sous Windows, le décodage est logiciel. Mesurer d'abord : un flux 1080p60 peut rester acceptable.
- Ne s'abonner à une vidéo que si elle est visible. Rien n'est décodé fenêtre masquée.

### Afficher la vidéo dans GPUI : risque principal

**L'élément `surface()` de GPUI 0.3.0 n'existe que sur macOS et iOS.** Sous Windows et Linux, il n'y a pas d'affichage direct d'une texture vidéo. Le même chemin affiche la scène 3D, rendue hors écran par `scene3d`. Trois pistes à comparer dans le prototype `rendu-video` :

1. **Surface native séparée** placée au-dessus ou au-dessous de l'interface : fenêtre enfant D3D11 sous Windows, sous-surface Wayland ou fenêtre X11 sous Linux. La plus performante. Difficulté : superposer les boutons, redimensionner sans décalage.
2. **Correctif de GPUI** : ajouter une source de texture à `gpui_platform_windows` et `gpui_platform_linux`, dans un fork épinglé et le plus petit possible.
3. **Image recopiée à chaque trame** avec `paint_image`. Simple, mais environ 500 Mo/s de copies en 1080p60, et le cache d'images de GPUI doit être vidé à chaque trame. Seulement comme secours.

La scène 3D peut se contenter de la piste 3 si besoin : 1120 × 516 à 30 images par seconde représentent environ 70 Mo/s de copies.

Critère de choix : 1080p60 fluide sous le budget CPU de `03-architecture.md`, sans fuite de mémoire en 30 minutes.

## Webcam

Media Foundation sous Windows, V4L2 ou PipeWire sous Linux. 720p à 30 images par seconde, chemin image brute du SDK. Après le partage d'écran.

## Raccourcis globaux

Appui et relâchement sont nécessaires pour parler avec une touche.

- Windows : Raw Input
- Wayland : portail GlobalShortcuts, dont la prise en charge dépend du bureau
- X11 : XInput2

Si le bureau ne le permet pas, l'application le dit et propose la détection de voix.

## Mesures à afficher

Page Performances et journal de test : images par seconde capturées, encodées, reçues, affichées ; temps d'encodage ; débit ; pertes ; gigue ; latence ; encodeur utilisé ; CPU, GPU et RAM du processus.
