#!/usr/bin/env bash
# Compile et lance le jeu dans Unreal.
# Usage : scripts/unreal.sh compiler
#         scripts/unreal.sh voler [options Unreal]   radio, manette ou clavier
#         scripts/unreal.sh essai [options Unreal]   vol automatique, isolé, avec image et mesures
#         scripts/unreal.sh latence                  délai pose-image selon les réglages d'affichage
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
PROJET="$RACINE/DroneSimul.uproject"
CARTE="/Engine/Maps/Entry?game=/Script/DroneSim.DroneGameMode"
lancer() {
  # NSS et NSPR : voir scripts/editor.sh.
  mkdir -p "$RACINE/.nix"
  for p in nss nspr; do
    [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"
  done
  UE_EXTRA_LIBS="$RACINE/.nix/nss/lib:$RACINE/.nix/nspr/lib" "${ISOLER[@]}" steam-run bash -c \
    'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
    "$UE_ROOT/Engine/Binaries/Linux/UnrealEditor" "$PROJET" "$@"
}
ISOLER=()
case "${1:-}" in
  compiler)
    (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build --release -p drone-cabi)
    # -NoHotReloadFromIDE : sinon échec si un éditeur est ouvert. -NoUBA : pas d'écoute réseau.
    exec steam-run "$UE_ROOT/Engine/Build/BatchFiles/Linux/Build.sh" DroneSimulEditor Linux Development \
      "-Project=$PROJET" -WaitMutex -NoHotReloadFromIDE -NoUBA
    ;;
  voler)
    lancer "$CARTE" -game -windowed -ResX=1920 -ResY=1080 "${@:2}"
    ;;
  essai)
    J="$RACINE/travail/unreal"
    mkdir -p "$J"
    rm -f "$J"/*.png "$J/journal.txt"
    ISOLER=("$RACINE/scripts/isoler.sh")
    # Tests du plugin et vol, en même temps. Réseau isolé : le cache d'Unreal doit être un dossier local.
    COMMUN=(-unattended -nosplash -stdout -FullStdOutLogOutput '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$J/ddc")
    (lancer "${COMMUN[@]}" -nosound -nullrhi -ExecCmds="Automation RunTests DroneSim;Quit" -abslog="$J/tests-ue.txt" >"$J/tests.txt" 2>&1 || true) &
    # Carte son factice : le son est calculé, mais personne ne l'entend.
    SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy lancer "$CARTE" -game -windowed -ResX=1280 -ResY=720 -DroneDemo "-DroneCapture=$J/vol.png" "${COMMUN[@]}" "${@:2}" -abslog="$J/journal-ue.txt" >"$J/journal.txt" 2>&1 || true
    wait
    grep -ahoE 'DRONESIM.*|Test Completed.*' "$J/journal.txt" "$J/tests.txt" || true
    # Portique passé, mur touché, et choc à moins de 1 cm de la surface visible.
    grep -aq 'Result={Success}.*Conversions' "$J/tests.txt" && grep -aq 'Result={Success}.*Triangles' "$J/tests.txt" &&
      grep -aq 'Result={Success}.*Son' "$J/tests.txt" && grep -aqE 'DRONESIM_SON secondes=[0-9]{2}.* crete=0\.[0-9]*[1-9]' "$J/journal.txt" &&
      [ -s "$J/vol.png" ] && grep -aq 'LogDroneSim.*Portique 1' "$J/journal.txt" &&
      grep -ao 'DRONESIM_CHOC.*' "$J/journal.txt" |
      awk '{ sub(/.*ecart_cm=/, ""); n++; if ($0 + 0 > 1) mauvais++ } END { exit !(n && !mauvais) }' ||
      { echo "ÉCHEC : voir $J" >&2; exit 1; }
    ;;
  latence)
    J="$RACINE/travail/unreal"
    mkdir -p "$J"
    ISOLER=("$RACINE/scripts/isoler.sh")
    # L'un après l'autre : deux rendus à la fois fausseraient la mesure. VSync n'est lu qu'au lancement.
    for v in 0 1; do
      SDL_AUDIODRIVER=dummy lancer "$CARTE" -game -fullscreen -ResX=1920 -ResY=1080 -DroneDemo -DroneLatence \
        "-ini:Engine:[SystemSettings]:r.VSync=$v" -unattended -nosplash -stdout -FullStdOutLogOutput \
        '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$J/ddc" -abslog="$J/latence-ue.txt" >"$J/latence-$v.txt" 2>&1 || true
      grep -aoE 'DRONESIM_LATENCE.*' "$J/latence-$v.txt" || { echo "ÉCHEC : voir $J/latence-$v.txt" >&2; exit 1; }
    done
    ;;
  *) sed -n 2,6p "$0" >&2; exit 2 ;;
esac
