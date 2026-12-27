#!/usr/bin/env bash
# Compile et lance le jeu dans Unreal.
# Usage : scripts/unreal.sh compiler
#         scripts/unreal.sh voler [options Unreal]   radio, manette ou clavier
#         scripts/unreal.sh essai [options Unreal]   vol automatique, isolé, avec image et mesures
#         scripts/unreal.sh carte PAQUET [options]   vole une carte de drone-map generate ou publish
#         scripts/unreal.sh essai-carte              crée, génère deux fois et vole la carte d'essai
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
# Dossier d'essai vide. Réseau isolé : le cache d'Unreal doit être un dossier local.
preparer() {
  mkdir -p "$J"
  rm -f "$J"/*.png "$J/journal.txt"
  ISOLER=("$RACINE/scripts/isoler.sh")
  COMMUN=(-unattended -nosplash -stdout -FullStdOutLogOutput '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$RACINE/travail/unreal/ddc")
}
# Vol automatique. Carte son factice : le son est calculé, mais personne ne l'entend.
vol_essai() {
  SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy lancer "$CARTE" -game -windowed -ResX=1280 -ResY=720 -DroneDemo \
    "-DroneCapture=$J/vol.png" "${COMMUN[@]}" "$@" -abslog="$J/journal-ue.txt" >"$J/journal.txt" 2>&1 || true
}
# Son produit, portique passé, mur touché, et choc à moins de 1 cm de la surface visible.
controler_vol() {
  grep -aqE 'DRONESIM_SON secondes=[0-9]{2}.* crete=0\.[0-9]*[1-9]' "$J/journal.txt" &&
    [ -s "$J/vol.png" ] && grep -aq 'LogDroneSim.*Portique 1' "$J/journal.txt" &&
    grep -ao 'DRONESIM_CHOC.*' "$J/journal.txt" |
    awk '{ sub(/.*ecart_cm=/, ""); n++; if ($0 + 0 > 1) mauvais++ } END { exit !(n && !mauvais) }' ||
    { echo "ÉCHEC : voir $J" >&2; exit 1; }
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
  carte)
    lancer "$CARTE" -game -windowed -ResX=1920 -ResY=1080 "-DroneCarte=$(realpath "$2")" "${@:3}"
    ;;
  essai)
    J="$RACINE/travail/unreal"
    preparer
    (lancer "${COMMUN[@]}" -nosound -nullrhi -ExecCmds="Automation RunTests DroneSim;Quit" -abslog="$J/tests-ue.txt" >"$J/tests.txt" 2>&1 || true) &
    vol_essai "${@:2}"
    wait
    grep -ahoE 'DRONESIM.*|Test Completed.*' "$J/journal.txt" "$J/tests.txt" || true
    for t in Conversions Triangles Carte Son; do
      grep -aq "Result={Success}.*$t" "$J/tests.txt" || { echo "ÉCHEC : test $t, voir $J" >&2; exit 1; }
    done
    controler_vol
    ;;
  essai-carte)
    J="$RACINE/travail/unreal-carte"
    preparer
    (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build -q --release -p map-cli)
    # Hors du dépôt, sinon drone-map refuse ; hors de /tmp, que steam-run ne partage pas.
    mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
    CARTES="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}" drone-simul.XXXXXX)"
    trap 'rm -rf "$CARTES"' EXIT
    for k in 1 2; do
      "$RACINE/rust/target/release/drone-map" create essai "$RACINE/maps/tests/anneau-10.json" --workspace "$CARTES/$k" >/dev/null
      PAQUET="$("$RACINE/rust/target/release/drone-map" generate essai --workspace "$CARTES/$k" | cut -f2)"
    done
    diff -r "$CARTES/1/maps/.cache" "$CARTES/2/maps/.cache"
    vol_essai "-DroneCarte=$PAQUET"
    grep -ahoE 'DRONESIM.*|Carte générée.*' "$J/journal.txt" || true
    grep -aq 'Carte générée local/essai' "$J/journal.txt" || { echo "ÉCHEC : carte non chargée, voir $J" >&2; exit 1; }
    controler_vol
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
  *) sed -n 2,8p "$0" >&2; exit 2 ;;
esac
