#!/usr/bin/env bash
# Menus du simulateur (plugin DroneUi), avec un faux simulateur : ni Betaflight, ni radio.
# Usage : scripts/ui.sh compiler
#         scripts/ui.sh essai      essais sans affichage
#         scripts/ui.sh captures   essais avec image, et captures dans travail/captures-ui
#         scripts/ui.sh fenetre    vrai jeu quitté pendant l'essai d'une taille de fenêtre, puis relancé
#         scripts/ui.sh betaflight vrai Betaflight : un réglage choisi, appliqué et relu par les menus
#         scripts/ui.sh demo       ouvre les menus dans une fenêtre ; -DroneUiJour, -DroneUiLangue=en, -DroneUiTexte=1.5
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
  UE_EXTRA_LIBS="$RACINE/.nix/nss/lib:$RACINE/.nix/nspr/lib" "${ECRAN[@]}" "${LIMITE[@]}" "$RACINE/scripts/isoler.sh" steam-run bash -c \
    'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ \
    "$UE_ROOT/Engine/Binaries/Linux/UnrealEditor" "$RACINE/DroneSimul.uproject" "$NIVEAU" -game \
    -nosplash -nosound '-DDC=(EnginePak=InstalledEnginePak,Local)' "-LocalDataCachePath=$RACINE/travail/unreal/ddc" "$@"
}
LIMITE=()
ECRAN=()
# Le vrai jeu demande son mode de jeu ; sans lui, aucun menu ne s'ouvre.
NIVEAU=/Engine/Maps/Entry
case "${1:-}" in fenetre|betaflight) NIVEAU="$NIVEAU?game=/Script/DroneSim.DroneGameMode" ;; esac
# essais PREFIXE "NOMS" [options] : un échec, un essai absent ou plus de 3 minutes font échouer.
essais() {
  local sortie="$J/$1.txt" nom
  mkdir -p "$J" "$RACINE/travail/captures-ui"
  LIMITE=(timeout -k 10 180)
  lancer -unattended -stdout -FullStdOutLogOutput "-ExecCmds=Automation RunTests $1;Quit" "${@:3}" >"$sortie" 2>&1 || true
  grep -ahoE 'DRONEUI.*|Test Completed.*|LogAutomationController: Error.*' "$sortie" || true
  for nom in $2; do
    grep -aq "Result={Success}.*{$nom}" "$sortie" || { echo "ÉCHEC : essai $nom, voir $sortie" >&2; exit 1; }
  done
  # La dernière ligne prouve que la série est allée au bout.
  grep -aq 'TEST COMPLETE. EXIT CODE: 0' "$sortie" || { echo "ÉCHEC : voir $sortie" >&2; exit 1; }
}
case "${1:-}" in
  essai|captures|fenetre|betaflight)
    # Réglages et records d'essai, comme `unreal.sh essai-menus` : ceux du pilote ne sont ni lus ni changés.
    rm -rf "$J/config" "$J/donnees"
    export XDG_CONFIG_HOME="$J/config" XDG_DATA_HOME="$J/donnees" ;;
esac
case "${1:-}" in
  compiler) exec "$RACINE/scripts/unreal.sh" compiler ;;
  essai) essais DroneUi. "Ambiance Appareils Assistant Atelier AtelierBrouillon AtelierDuree AtelierEffet AtelierEtiquettes AtelierMessages AtelierOrigine AtelierRate AtelierRefus Brouillon Catalogue Commandes Decor EnVol Etat ImageRevient Listes Manche Meteo Modes Navigation Options Place Portiques Problemes Records Reglages Risque Style Textes VentMurs Vol" -nullrhi ;;
  captures)
    IMAGE=(-RenderOffscreen -windowed -ResX=1920 -ResY=1080)
    essais DroneUiImage.Captures Captures "${IMAGE[@]}"
    essais DroneUiImage.Entrees Entrees "${IMAGE[@]}"
    # À part : une autre fenêtre prendrait le clavier au jeu.
    essais DroneUiImage.Demonstration Demonstration -DroneUiDemo "${IMAGE[@]}"
    ;;
  fenetre)
    INI="$J/GameUserSettings.ini"
    mkdir -p "$J"
    # Sans -ResX : une taille donnée au lancement passerait devant celle du pilote. Version : celle d'Unreal 5.9.
    printf '[/Script/Engine.GameUserSettings]\nVersion=5\nResolutionSizeX=1280\nResolutionSizeY=720\nFullscreenMode=2\n' >"$INI"
    # Une vraie fenêtre : avec -RenderOffscreen, Unreal croit toujours être en plein écran et ne garde aucune taille.
    ECRAN=(env ECRAN_FENETRES=1 "$RACINE/scripts/ecran-virtuel.sh")
    essais DroneUiJeu.FenetreQuittee FenetreQuittee "-GameUserSettingsINI=$INI"
    [ "$(grep -cE '^ResolutionSize(X=1280|Y=720)' "$INI")" != 2 ] || { echo "ÉCHEC : Unreal n'a pas gardé la taille essayée, l'essai ne prouve rien, voir $INI" >&2; exit 1; }
    essais DroneUiJeu.FenetreRevenue FenetreRevenue "-GameUserSettingsINI=$INI"
    ;;
  betaflight)
    mkdir -p "$RACINE/travail/captures"
    essais DroneUiJeu.Betaflight Betaflight -RenderOffscreen -windowed -ResX=1920 -ResY=1080
    ! pgrep -f "$RACINE/external/betaflight/obj" >/dev/null || { echo "ÉCHEC : Betaflight tourne encore" >&2; exit 1; }
    ;;
  demo) lancer -DroneUiDemo -windowed -ResX=1920 -ResY=1080 "${@:2}" ;;
  *) sed -n 3,8p "$0" >&2; exit 2 ;;
esac
