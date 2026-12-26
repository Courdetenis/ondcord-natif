# Anti-écho sur enceintes

**Conseil pour la porte 1** — essayer B réglé avec la référence système. C’est le meilleur compromis mesuré pour deux voix simultanées et les sons du PC. Surveiller les premières secondes et les changements de volume. En cas de retour gênant, comparer B avec `--anti-echo sdk`.

## Essai à deux

Depuis la racine du dépôt sous Linux, construire puis lister les périphériques.

```bash
./outils/compiler.sh build --release -p proto-audio
target/release/proto-audio peripheriques
```

Sous Windows 11, utiliser `proto-audio.exe` dans PowerShell. Compilation croisée depuis Linux avec le SDK Windows accepté et cargo-xwin installé :

```bash
XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR=target/xwin RUSTFLAGS="-C target-feature=+crt-static" ./outils/compiler.sh xwin build --target x86_64-pc-windows-msvc -p proto-audio
# Résultat dans target/xwin/x86_64-pc-windows-msvc/debug/proto-audio.exe
```

**L'appel enregistre le micro brut et les sons de la sortie, y compris les autres applications.** Prévenir l'ami et obtenir son accord. Fermer les applications privées. Garder les WAV localement. Chaque essai demande un dossier neuf.

Chaque personne utilise son propre jeton LiveKit dans `LIVEKIT_TOKEN`, accordé pour le même salon et une identité différente. Renseigner `LIVEKIT_URL` avec l'adresse média du serveur. Garder la clé et le secret sur le serveur. Une fois ces variables définies, lancer par exemple les deux commandes suivantes, chacune sur le PC correspondant.

```bash
target/release/proto-audio appel --identite alexis --facon b --sans-temoin --dossier essai-b
```

```powershell
.\proto-audio.exe appel --identite ami --facon b --sans-temoin --dossier essai-b
```

Le jeton fixe l'identité et le salon. Les appareils par défaut sont utilisés, ou ajouter `--micro "identifiant" --sortie "identifiant"`. Pour comparer, reprendre avec `--facon a --dossier essai-a`. Avec A, le SDK traite le micro et connaît seulement ses voix reçues. Avec B, les voix et la soundboard sont mélangées avant la sortie. L'anti-écho reçoit le retour stéréo complet de cette sortie, ou seulement ce mélange avec `--reference propre`.

1. L'ami sur enceintes laisse son micro ouvert. Lui parler seul, puis à deux, à volume habituel puis plus fort.
2. Essayer de la musique côté enceintes et un son local. Pour le second, ajouter `--son son.wav` au lancement, puis taper `s` et Entrée.
3. Essayer un micro USB et une autre carte pour les enceintes. Changer le volume en cours d'appel.
4. Taper `q` et Entrée. Relever les retours, mots coupés et secondes avant disparition de l'écho.

Comparer `1-micro.wav`, `2-reference.wav` et, pour B, `3-traite.wav`. Avec A, la deuxième piste est le retour système de contrôle. Le SDK ne donne pas sa référence interne. En laboratoire local, avec `LIVEKIT_API_KEY` et `LIVEKIT_API_SECRET` éphémères à la place du jeton, omettre `--sans-temoin` pour enregistrer aussi `recu-<nom>-<prise>.wav` après transmission. Le témoin est un participant supplémentaire.

## Banc sans périphérique

```bash
target/release/proto-audio banc --wav /tmp/ondcord-banc-$(date +%s)
```

Huit tirages synthétiques par scène, voix et pièces variables. Les cinq WAV par scène correspondent au premier tirage. A simule la référence limitée au SDK, B utilise la chaîne maison avec AEC3 standard, B réglé utilise le filtre de 30 blocs et les réglages de `apm.rs`. Médianes des atténuations d'écho en dB, plus haut est meilleur.

| Scène | A simulé | B standard | B réglé |
|---|---:|---:|---:|
| Voix au volume moyen | 52 | 52 | 36 |
| Voix au volume fort | 63 | 62 | 34 |
| Musique et voix | 15 | 41 | 37 |
| Soundboard | 0 | 54 | 47 |
| Dérive 100 ppm | 49 | 52 | 51 |
| Dérive 300 ppm | 28 | 52 | 41 |
| Volume augmenté de 12 dB | 30 | 28 | 15 |

En double parole à volume moyen, la voix locale perd plus de 10 dB pendant 26 %, 25 % et 5 % des instants parlés respectivement. À fort volume, ces chiffres passent à 49 %, 50 % et 17 %. Après la hausse de 12 dB, le dernier retour dépassant le seuil arrive à 5,7 s en médiane avec B réglé, contre 0,7 s avec B standard. Le traitement d'un bloc de 10 ms a pris en moyenne 102 µs pour B standard et 108 µs pour B réglé sur le Ryzen 7 5700X. Ces valeurs excluent le réseau.

## Appels testés ici

Linux, LiveKit 1.14.1 sur boucle locale, serveur PipeWire privé avec WirePlumber en mode `policy`, deux sorties fictives et un micro virtuel alimenté par la seconde sortie. Le robot émet une voix de synthèse. La commande `piece` simule la réverbération, un couplage de −16 dB et la voix locale entre 14 et 20 s. L'appel démarre environ une seconde après la pièce et dure 20 s. A utilise cette fois le vrai PlatformAudio du SDK.

| Mesure dans les WAV, en dBFS efficaces | A avant corrections | A après | B réglé avant | B réglé après |
|---|---:|---:|---:|---:|
| Micro, écho seul de 6 à 11 s | −37,7 | −37,7 | −37,6 | −37,5 |
| Signal reçu par le robot de 6 à 11 s | ≤ −100 | ≤ −100 | −82,4 | −85,6 |
| Signal reçu par le robot de 15 à 18 s | −16,7 | −16,4 | −25,4 | −25,6 |

Une prise par configuration, avec un plancher de mesure à −100 dBFS. Les horloges des WAV ne démarrent pas ensemble. Le gain du SDK et les silences du codec influencent le niveau reçu. La différence entre les prises ne prouve pas une amélioration. Les corrections portent sur les fins d'appel, la libération des pistes et la protection des enregistrements. Le traitement de l'écho est inchangé.

Pour rejouer ce scénario, **uniquement dans un serveur audio isolé** avec les nœuds fictifs indiqués, un LiveKit de laboratoire, sa clé temporaire et son secret dans l'environnement :

```bash
audio=target/release/proto-audio
for mode in a b; do
    dossier=$(mktemp -d)
    "$audio" piece --enceintes ondcord-test-enceintes --vers ondcord-test-retour --duree 23 --locale 14-20 --dossier "$dossier" &
    piece=$!
    "$audio" robot --identite robot --salon "test-$mode" --dossier "$dossier/robot" --duree 23 &
    robot=$!
    sleep 1
    "$audio" appel --identite alice --salon "test-$mode" --micro ondcord-test-micro --sortie ondcord-test-enceintes --facon "$mode" --duree 20 --dossier "$dossier"
    wait "$piece" "$robot"
done
```

**Compilé seulement** — Windows x86-64 MSVC, avec les avertissements de l'éditeur de liens concernant les symboles de débogage absents du SDK.

**À tester par Alexis** — vraie pièce, enceintes, double parole, musique, soundboard et appareils USB sous Linux et Windows 11. Vérifier surtout les mots coupés, le retour après un changement de volume et la dérive lors d'un appel prolongé. Le banc synthétique ne mesure pas ce que l'ami comprend.
