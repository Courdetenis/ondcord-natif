#!/usr/bin/env bash
# Mesure l'envoi et la réception d'une vidéo, chacun dans son programme. Lancé par essai-video.sh dans
# le bac à sable de capture-linux, avec le programme d'essai de cette crate en premier argument.
set -euo pipefail
[[ "$XDG_RUNTIME_DIR" == *ondcord-bac ]]
trap 'kill $(jobs -p) 2>/dev/null || true; wait 2>/dev/null || true' EXIT
if [[ "$GENRE" == webcam ]]; then
  gst-launch-1.0 -q videotestsrc is-live=true pattern=ball ! video/x-raw,format=YUY2,width=1280,height=720,framerate=30/1 \
    ! pipewiresink mode=provide client-name=webcam \
    stream-properties="p,media.class=Video/Source,media.role=Camera,node.name=webcam,node.description=Webcam" &
else
  # Un écran 1440p à 60 images par seconde, dans la carte graphique. Il se ferme au bout d'une minute.
  while true; do ONDCORD_BUREAU=1 "$1" essais::bureau_a_part --exact --ignored >/dev/null; done &
fi
export WAYLAND_DISPLAY=ondcord-test-video XDG_SESSION_TYPE=wayland
kwin_wayland --virtual --width 1920 --height 1080 --no-lockscreen --no-kactivities \
  --no-global-shortcuts --socket "$WAYLAND_DISPLAY" >"$XDG_RUNTIME_DIR/kwin.log" 2>&1 &
until [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; do sleep 0.1; done
sleep 2
"$EXEMPLES/appeler" $((DUREE + 10)) "$GENRE" &
a=$!
"$EXEMPLES/regarder" "$DUREE" "$GENRE" &
b=$!
sleep 5
coups() { awk '{print $14 + $15}' "/proc/$1/stat"; }
memoire() { awk '/^VmRSS|^RssAnon|^VmSwap/ {printf "%s %.0f Mo  ", $1, $2 / 1024}' "/proc/$1/status"; }
avant=("$(coups $a)" "$(coups $b)" "$SECONDS")
while sleep 10 && [[ -r /proc/$a/stat && -r /proc/$b/stat ]]; do
  awk -v a=$(($(coups $a) - avant[0])) -v b=$(($(coups $b) - avant[1])) -v s=$((SECONDS - avant[2])) \
    -v c=$(($(getconf CLK_TCK) * $(nproc))) -v ma="$(memoire $a)" -v mb="$(memoire $b)" 'BEGIN {
    printf "%d s : envoi %.2f %% de la machine, %s; regard %.2f %%, %s\n", s, a / s / c * 100, ma, b / s / c * 100, mb }'
done
wait $b
