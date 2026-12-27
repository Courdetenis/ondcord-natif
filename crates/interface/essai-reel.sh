#!/usr/bin/env bash
# Deux applications contre un vrai serveur et un vrai LiveKit, sans rien prendre ni montrer sur la
# machine : le bac à sable de `capture-linux/essai.sh` fournit PipeWire, D-Bus, portail et faux bureau.
# usage : ./crates/interface/essai-reel.sh <ondcord-serveur> [partie...]
# Chaque partie repart de zéro et dure une minute au plus. Sans argument, toutes y passent.
set -euo pipefail
toutes=(parcours photo soundboard partage webcam touche notifications gif autocollants epingles)

if [[ "${1:-}" == --dans-le-bac ]]; then
  # Cargo passe le programme d'essai de `capture-linux` : c'est lui qui montre la mire.
  [[ "$XDG_RUNTIME_DIR" == *-ondcord-bac ]]
  export ONDCORD_MIRE=$2
  # Figée, la partie rate au lieu de tout retenir, et son serveur s'arrête avec elle.
  timeout --kill-after=5 120 "$ONDCORD_ESSAIS" "$ONDCORD_PARTIE" --exact --ignored --nocapture
  exit
fi
if [[ -n "${ONDCORD_ESSAIS:-}" ]]; then exec "$0" --dans-le-bac "$1"; fi

export ONDCORD_SERVEUR=$(realpath "${1:?chemin du binaire ondcord-serveur}")
shift
moi=$(realpath "$0")
cd "$(dirname "$moi")/../.."
# Sans optimisation, l'affichage prend plus de temps que n'en laisse une image.
essais=$(./outils/compiler.sh test --release -p interface --lib --no-run --message-format=json |
  sed -n 's/.*"executable":"\([^"]*\/interface-[^"]*\)".*/\1/p' | tail -1)
[[ -x "$essais" ]]

nom=ondcord-test-interface-$$
conteneur=
reel=$(mktemp -d --suffix=-ondcord-reel)
nettoyer() {
  if [[ -n "$conteneur" ]]; then docker rm --force "$conteneur" >/dev/null 2>&1 || true; fi
  rm -rf "$reel"
}
trap nettoyer EXIT
unset KLIPY_CLE
export LIVEKIT_CLE=essai LIVEKIT_SECRET=secret-d-essai-sans-valeur-0123456789
export LIVEKIT_URL_PUBLIQUE=ws://127.0.0.1:18880 LIVEKIT_URL_INTERNE=http://127.0.0.1:18880
export ONDCORD_ECOUTE=127.0.0.1:18080 ONDCORD_ESSAI=http://127.0.0.1:18080
export ONDCORD_ESSAI_SECRET="essai-sans-valeur-$RANDOM"
cat >"$reel/livekit.yaml" <<YAML
port: 18880
bind_addresses: ["127.0.0.1"]
rtc: { udp_port: 18882, tcp_port: 18881, use_external_ip: false, node_ip: 127.0.0.1 }
keys: { $LIVEKIT_CLE: $LIVEKIT_SECRET }
webhook: { api_key: $LIVEKIT_CLE, urls: ["$ONDCORD_ESSAI/webhooks/livekit"] }
logging: { level: warn }
YAML

rates=()
for partie in "${@:-${toutes[@]}}"; do
  [[ " ${toutes[*]} " == *" $partie "* ]] || { echo "Partie inconnue : $partie" >&2; exit 2; }
  debut=$SECONDS
  export ONDCORD_DONNEES=$(mktemp -d -p "$reel")
  echo "$ONDCORD_ESSAI_SECRET" | "$ONDCORD_SERVEUR" admin creer Premier
  if [[ -n "$conteneur" ]]; then docker rm --force "$conteneur" >/dev/null 2>&1 || true; fi
  # Réseau de la machine : LiveKit doit joindre le serveur pour annoncer les arrivées.
  conteneur=$(docker run --detach --name "$nom" --network host --volume "$reel/livekit.yaml:/livekit.yaml:ro" \
    livekit/livekit-server:v1.14.1 --config /livekit.yaml)
  curl --silent --fail --max-time 2 --retry 30 --retry-connrefused --retry-delay 1 http://127.0.0.1:18880 >/dev/null
  chemin="essai_reel::fonctions::$partie"
  [[ "$partie" == parcours ]] && chemin=essai_reel::parcours
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$moi" ONDCORD_ESSAIS="$essais" ONDCORD_PARTIE="$chemin" \
    ./crates/capture-linux/essai.sh bureau_a_part || rates+=("$partie")
  echo "== $partie : $((SECONDS - debut)) s"
done
((${#rates[@]} == 0)) || { echo "Parties ratées : ${rates[*]}" >&2; exit 1; }
