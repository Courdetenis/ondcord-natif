#!/usr/bin/env bash
# Construit OndCord pour Linux, dans essais/OndCord-Linux : le programme seul et l'AppImage.
# Pour Windows : artefacts ondcord-windows et ondcord-windows-installeur de la CI.
set -euo pipefail
cd "$(dirname "$0")/.."
./outils/stereo.sh build --release -p ondcord
binaire="${CARGO_TARGET_DIR:-target}/release/ondcord"
# Le journal de LiveKit garde le chemin de ses sources : preuve que la copie corrigée est dedans.
grep -qa 'stereo/livekit/src' "$binaire" || { echo "Le SDK corrigé n'est pas dans $binaire" >&2; exit 1; }
sortie=essais/OndCord-Linux
mkdir -p "$sortie"
install "$binaire" "$sortie/OndCord"

# Outil officiel d'AppImage (MIT) et le petit programme placé en tête du fichier.
outils="$PWD/target/appimage"
telecharger() { # adresse, empreinte SHA-256
    local fichier="$outils/${1##*/}"
    if ! sha256sum -c --status <<<"$2  $fichier" 2>/dev/null; then
        curl -fsSL --proto '=https' -o "$fichier" "$1"
        sha256sum -c --quiet <<<"$2  $fichier"
    fi
}
mkdir -p "$outils"
telecharger https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
telecharger https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$outils/appimagetool-x86_64.AppImage"

# Aucune bibliothèque dedans : pilotes, Vulkan, PipeWire et Wayland sont ceux du système.
app=$(mktemp -d)
trap 'rm -rf -- "$app"' EXIT
chmod 755 "$app"
install -D "$binaire" "$app/usr/bin/ondcord"
ln -s usr/bin/ondcord "$app/AppRun"
python3 paquets/identite.py linux "$app"
ln -s fr.ondcord.OndCord.svg "$app/.DirIcon"
ARCH=x86_64 "$outils/appimagetool-x86_64.AppImage" --appimage-extract-and-run --no-appstream \
    --runtime-file "$outils/runtime-x86_64" "$app" "$sortie/OndCord.AppImage"
echo "Prêt : $sortie/OndCord et $sortie/OndCord.AppImage"
