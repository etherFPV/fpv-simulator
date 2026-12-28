#!/usr/bin/env bash
# Lance une commande avec son propre écran virtuel, calculé par la carte graphique.
# Unreal ne démarre pas sans écran branché, et une fenêtre d'essai gênerait qui utilise la machine.
# --debug : `weston-screenshooter` peut en prendre une image (scripts/essai-paquet.sh).
# Usage : scripts/ecran-virtuel.sh COMMANDE [arguments]
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "$RACINE/.nix" "$RACINE/travail"
[ -e "$RACINE/.nix/weston" ] || nix build "nixpkgs#weston.out" --out-link "$RACINE/.nix/weston"
NOM="drone-simul-$$"
JOURNAL="$RACINE/travail/ecran-virtuel.txt"
"$RACINE/.nix/weston/bin/weston" --backend=headless --renderer=gl --shell=kiosk --width=1920 --height=1080 \
  --refresh-rate=60000 --socket="$NOM" --idle-time=0 --no-config --debug >"$JOURNAL" 2>&1 &
ECRAN=$!
trap 'kill "$ECRAN" 2>/dev/null || true' EXIT
for _ in $(seq 100); do
  [ -S "$XDG_RUNTIME_DIR/$NOM" ] && break
  kill -0 "$ECRAN" 2>/dev/null || break
  sleep 0.1
done
[ -S "$XDG_RUNTIME_DIR/$NOM" ] || { echo "ÉCHEC : pas d'écran virtuel, voir $JOURNAL" >&2; exit 1; }
env -u DISPLAY WAYLAND_DISPLAY="$NOM" SDL_VIDEODRIVER=wayland SDL_VIDEO_DRIVER=wayland "$@"
