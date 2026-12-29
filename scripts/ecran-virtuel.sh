#!/usr/bin/env bash
# Lance une commande avec son propre écran virtuel, calculé par la carte graphique.
# Unreal ne démarre pas sans écran branché, et une fenêtre d'essai gênerait qui utilise la machine.
# --debug : `weston-screenshooter` peut en prendre une image (scripts/essai-paquet.sh).
# ECRAN_FENETRES=1 : fenêtres à leur taille, au lieu d'une seule en plein écran.
# Si weston s'arrête avant la fin, l'essai échoue, et son journal reste dans travail/weston-arrete-*.txt.
# Usage : scripts/ecran-virtuel.sh COMMANDE [arguments]
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "$RACINE/.nix" "$RACINE/travail"
# Weston corrigé : sans clavier ni souris, la version 16.0.0 relit la mémoire d'une fenêtre fermée et plante parfois.
# --fake-seat ne convient pas : Unreal capture alors la souris, et weston plante ailleurs.
[ -e "$RACINE/.nix/weston-corrige" ] || nix build --impure --out-link "$RACINE/.nix/weston-corrige" --expr "
  ((builtins.getFlake \"nixpkgs\").legacyPackages.\${builtins.currentSystem}.weston.overrideAttrs (o: {
    patches = (o.patches or [ ]) ++ [ $RACINE/scripts/weston/fenetre-fermee.patch ];
  })).out"
NOM="drone-simul-$$"
COQUE=kiosk
[ -z "${ECRAN_FENETRES:-}" ] || COQUE=desktop
# Un journal par écran : plusieurs essais peuvent tourner ensemble. Le dernier fini reste dans ecran-virtuel.txt.
JOURNAL="$RACINE/travail/ecran-virtuel-$$.txt"
"$RACINE/.nix/weston-corrige/bin/weston" --backend=headless --renderer=gl --shell="$COQUE" --width=1920 --height=1080 \
  --refresh-rate=60000 --socket="$NOM" --idle-time=0 --no-config --debug >"$JOURNAL" 2>&1 &
ECRAN=$!
finir() {
  local code=$? garde
  if ! kill "$ECRAN" 2>/dev/null; then
    garde="$RACINE/travail/weston-arrete-$(date +%Y%m%d-%H%M%S)-$$.txt"
    { cat "$JOURNAL"; coredumpctl info "$ECRAN" 2>&1 || true; } >"$garde"
    echo "ÉCHEC : l'écran virtuel s'est arrêté pendant l'essai, voir $garde" >&2
    [ "$code" != 0 ] || code=1
  fi
  mv -f "$JOURNAL" "$RACINE/travail/ecran-virtuel.txt"
  exit "$code"
}
trap finir EXIT
for _ in $(seq 100); do
  [ -S "$XDG_RUNTIME_DIR/$NOM" ] && break
  kill -0 "$ECRAN" 2>/dev/null || break
  sleep 0.1
done
[ -S "$XDG_RUNTIME_DIR/$NOM" ] || { echo "ÉCHEC : pas d'écran virtuel, voir travail/ecran-virtuel.txt" >&2; exit 1; }
env -u DISPLAY WAYLAND_DISPLAY="$NOM" SDL_VIDEODRIVER=wayland SDL_VIDEO_DRIVER=wayland "$@"
