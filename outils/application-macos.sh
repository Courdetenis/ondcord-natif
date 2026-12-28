#!/usr/bin/env bash
# Construit OndCord.app et OndCord.dmg dans essais/OndCord-macOS, pour les Mac Apple et Intel.
# À lancer sous macOS, avec Xcode. ONDCORD_CIBLES : une seule architecture pour aller plus vite.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
read -ra cibles <<<"${ONDCORD_CIBLES:-aarch64-apple-darwin x86_64-apple-darwin}"
binaires=()
for cible in "${cibles[@]}"; do
    ./outils/stereo.sh build --release -p ondcord --target "$cible"
    binaire="${CARGO_TARGET_DIR:-target}/$cible/release/ondcord"
    # Le journal de LiveKit garde le chemin de ses sources : preuve que la copie corrigée est dedans.
    grep -qa 'stereo/livekit/src' "$binaire" || { echo "Le SDK corrigé n'est pas dans $binaire" >&2; exit 1; }
    binaires+=("$binaire")
done
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)

sortie=essais/OndCord-macOS
app="$sortie/OndCord.app"
rm -rf -- "$app" "$sortie/OndCord.dmg"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${binaires[@]}" -output "$app/Contents/MacOS/OndCord"
sed "s/VERSION/$version/" paquets/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

travail=$(mktemp -d)
trap 'rm -rf -- "$travail"' EXIT
mkdir "$travail/OndCord.iconset"
for t in 16 32 128 256; do
    sips -s format png -z $t $t paquets/windows/ondcord.ico --out "$travail/OndCord.iconset/icon_${t}x$t.png" >/dev/null
    sips -s format png -z $((t * 2)) $((t * 2)) paquets/windows/ondcord.ico \
        --out "$travail/OndCord.iconset/icon_${t}x$t@2x.png" >/dev/null
done
iconutil -c icns "$travail/OndCord.iconset" -o "$app/Contents/Resources/OndCord.icns"

# Signature locale, gratuite : les Mac Apple refusent un programme sans aucune signature. Sans compte
# Apple payant, chacun doit autoriser l'application une fois dans Réglages Système.
codesign --force --sign - --identifier fr.ondcord.OndCord "$app"
codesign --verify --strict "$app"

mkdir "$travail/image"
cp -R "$app" "$travail/image/"
ln -s /Applications "$travail/image/Applications"
hdiutil create -quiet -volname OndCord -srcfolder "$travail/image" -format UDZO "$sortie/OndCord.dmg"
echo "Prêt : $app et $sortie/OndCord.dmg"
