#!/usr/bin/env bash
# Menus du simulateur (plugin DroneUi), avec un faux simulateur : ni Betaflight, ni radio.
# Usage : scripts/ui.sh compiler
#         scripts/ui.sh essai      essais sans affichage
#         scripts/ui.sh captures   essais avec image, et captures dans travail/captures-ui
#         scripts/ui.sh demo       ouvre les menus dans une fenêtre
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
J="$RACINE/travail/ui"
lancer() {
  # NSS et NSPR : voir scripts/editor.sh.
  mkdir -p "$RACINE/.nix"
  for p in nss nspr; do
    [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"
  done
  UE_EXTRA_LIBS="$RACINE/.nix/nss/lib:$RACINE/.nix/nspr/lib" "$RACINE/scripts/isoler.sh" steam-run bash -c \
    'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
    "$UE_ROOT/Engine/Binaries/Linux/UnrealEditor" "$RACINE/DroneSimul.uproject" /Engine/Maps/Entry -game \
    -nosplash -nosound '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$RACINE/travail/unreal/ddc" "$@"
}
# essais NOM [options] : lance les essais dont le nom commence par NOM ; un échec, ou aucun essai, fait échouer.
essais() {
  mkdir -p "$J" "$RACINE/travail/captures-ui"
  lancer -unattended -stdout -FullStdOutLogOutput "-ExecCmds=Automation RunTests $1;Quit" "${@:2}" >"$J/$1.txt" 2>&1 || true
  grep -ahoE 'DRONEUI.*|Test Completed.*|LogAutomationController: Error.*' "$J/$1.txt" || true
  # La dernière ligne prouve que la série est allée au bout.
  grep -aq 'Result={Success}' "$J/$1.txt" && grep -aq 'TEST COMPLETE. EXIT CODE: 0' "$J/$1.txt" ||
    { echo "ÉCHEC : voir $J/$1.txt" >&2; exit 1; }
}
case "${1:-}" in
  compiler) exec "$RACINE/scripts/unreal.sh" compiler ;;
  essai) essais DroneUi. -nullrhi ;;
  captures)
    IMAGE=(-RenderOffscreen -windowed -ResX=1920 -ResY=1080)
    essais DroneUiImage.Captures "${IMAGE[@]}"
    # À part : une autre fenêtre prendrait le clavier au jeu.
    essais DroneUiImage.Demonstration -DroneUiDemo "${IMAGE[@]}"
    ;;
  demo) lancer -DroneUiDemo -windowed -ResX=1920 -ResY=1080 "${@:2}" ;;
  *) sed -n 3,6p "$0" >&2; exit 2 ;;
esac
