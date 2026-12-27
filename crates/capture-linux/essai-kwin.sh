#!/usr/bin/env bash
# Un vrai KWin sans écran ni fenêtre sur le bureau, pour l'essai `ecran_de_kwin`. Lancé par essai.sh,
# dans ses dossiers jetables. Un carré glisse sans arrêt, et le nœud de la capture va dans `bureau`,
# comme si la personne avait choisi cet écran.
set -euo pipefail
[[ "$XDG_RUNTIME_DIR" == *ondcord-bac ]]
trap 'kill $(jobs -p) 2>/dev/null || true; wait' EXIT
export WAYLAND_DISPLAY=ondcord-essai-kwin QT_QPA_PLATFORM=wayland XDG_SESSION_TYPE=wayland QT_FORCE_STDERR_LOGGING=1
# KWin réserve sa capture aux programmes qui la déclarent dans leur fiche.
mkdir -p "$XDG_DATA_HOME/applications"
cat >"$XDG_DATA_HOME/applications/ondcord-essai-kwin.desktop" <<INI
[Desktop Entry]
Type=Application
Name=Essai
Exec=$(readlink -f "$(command -v qml6)")
X-KDE-Wayland-Interfaces=zkde_screencast_unstable_v1
INI
env -u WAYLAND_DISPLAY XDG_CURRENT_DESKTOP=KDE kwin_wayland --virtual --width 1920 --height 1080 --no-lockscreen \
  --no-kactivities --no-global-shortcuts --socket "$WAYLAND_DISPLAY" >"$XDG_RUNTIME_DIR/kwin.log" 2>&1 &
until [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; do sleep 0.1; done
cat >"$XDG_RUNTIME_DIR/essai.qml" <<'QML'
import QtQuick
import org.kde.taskmanager as TaskManager

Window {
    visible: true
    visibility: Window.FullScreen
    color: "#ff0000"
    Rectangle {
        width: 200
        height: 200
        NumberAnimation on x { from: 0; to: 1000; duration: 2000; loops: Animation.Infinite }
    }
    TaskManager.ScreencastingRequest {
        outputName: Screen.name
        onNodeIdChanged: () => console.log("noeud", nodeId)
    }
}
QML
qml6 "$XDG_RUNTIME_DIR/essai.qml" 2>&1 | tee "$XDG_RUNTIME_DIR/qml.log" | while read -r ligne; do
  if [[ "$ligne" =~ noeud\ ([0-9]+) ]] && (( BASH_REMATCH[1] )); then echo "${BASH_REMATCH[1]} 1" >"$XDG_RUNTIME_DIR/bureau"; fi
done &
wait
