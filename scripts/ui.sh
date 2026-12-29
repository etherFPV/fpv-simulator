#!/usr/bin/env bash
# Menus du simulateur (plugin DroneUi), avec un faux simulateur : ni Betaflight, ni radio.
# Usage : scripts/ui.sh compiler
#         scripts/ui.sh essai      essais sans affichage
#         scripts/ui.sh captures   essais avec image, et captures dans travail/captures-ui
#         scripts/ui.sh cout       temps d'une image de l'atelier, avec et sans le drone qui tourne : à demander, machine calme
#         scripts/ui.sh fenetre    vrai jeu quitté pendant l'essai d'une taille de fenêtre, puis relancé
#         scripts/ui.sh betaflight vrai Betaflight : port fermé en vol ; réglage choisi, appliqué, relu, refusé ; établi, logiciel ouvert, sauvegarde gardée ; sans image figée
#         scripts/ui.sh extensions vraies archives : une abîmée refusée, installer, version plus ancienne, version de secours, retirer sans perdre un record
#         scripts/ui.sh demo       ouvre les menus dans une fenêtre ; -DroneUiJour, -DroneUiLangue=en, -DroneUiTexte=1.5
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
J="$RACINE/travail/ui"
source "$RACINE/scripts/jeu.sh"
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
case "${1:-}" in fenetre|betaflight|extensions) NIVEAU="$NIVEAU?game=/Script/DroneSim.DroneGameMode" ;; esac
# essais PREFIXE "NOMS" [options] : un échec, un essai absent ou plus de 3 minutes font échouer.
essais() {
  local sortie="$J/$1.txt" nom code=0
  mkdir -p "$J" "$RACINE/travail/captures-ui"
  LIMITE=(timeout -k 10 "${DELAI:-180}")
  lancer -unattended -stdout -FullStdOutLogOutput "-ExecCmds=Automation RunTests $1;Quit" "${@:3}" >"$sortie" 2>&1 || code=$?
  grep -ahoE 'DRONEUI.*|Test Completed.*|LogAutomationController: Error.*' "$sortie" || true
  controler_sortie "$code" "$sortie" "${DELAI:-180}" || exit 1
  for nom in $2; do
    grep -aq "Result={Success}.*{$nom}" "$sortie" || { echo "ÉCHEC : essai $nom, voir $sortie" >&2; exit 1; }
  done
  # La dernière ligne prouve que la série est allée au bout.
  ! grep -aq 'Result={Fail' "$sortie" && grep -aq 'TEST COMPLETE. EXIT CODE: 0' "$sortie" || { echo "ÉCHEC : voir $sortie" >&2; exit 1; }
}
case "${1:-}" in
  essai|captures|cout|fenetre|betaflight|extensions)
    # Réglages et records d'essai, comme `unreal.sh essai-menus` : ceux du pilote ne sont ni lus ni changés.
    rm -rf "$J/config" "$J/donnees"
    export XDG_CONFIG_HOME="$J/config" XDG_DATA_HOME="$J/donnees" ;;
esac
case "${1:-}" in
  compiler) exec "$RACINE/scripts/unreal.sh" compiler ;;
  essai) essais DroneUi. "Ambiance Appareils Assistant Atelier AtelierBrouillon AtelierDessin AtelierDuree AtelierEffet AtelierEtiquettes AtelierForme AtelierMessages AtelierOrigine AtelierRate AtelierRefus Brouillon Catalogue Commandes Course Decor DroneConseille Duel EnVol Etabli Etat ExtensionsAccueil ExtensionsInstaller ExtensionsRefus ExtensionsRetirer ExtensionsTextes ImageRevient Isolement Lecons LeconsLiaison LeconsManette LeconsVol Listes Manche Meteo Modes Mondes Navigation Options Place Portiques Problemes Records Reglages Risque Style Textes VentMurs Vol" -nullrhi ;;
  captures)
    IMAGE=(-RenderOffscreen -windowed -ResX=1920 -ResY=1080)
    essais DroneUiImage.Captures Captures "${IMAGE[@]}"
    essais DroneUiImage.Entrees Entrees "${IMAGE[@]}"
    # À part : une autre fenêtre prendrait le clavier au jeu.
    essais DroneUiImage.Demonstration Demonstration -DroneUiDemo "${IMAGE[@]}"
    ;;
  cout) essais DroneUiCout. Atelier -RenderOffscreen -windowed -ResX=1920 -ResY=1080 ;;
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
    # Dossier à part : cet essai change des réglages, que les vols suivants de cette copie reprendraient.
    rm -rf "$J/jeu" "$J/ouvert"
    # Tient lieu du logiciel officiel, qui n'est pas dans le dépôt : il laisse une trace.
    mkdir -p "$J"
    printf '#!/bin/sh\n: >"%s"\n' "$J/ouvert" >"$J/logiciel"
    chmod +x "$J/logiciel"
    export DRONE_BETAFLIGHT_APP="$J/logiciel"
    essais DroneUiJeu.Betaflight Betaflight "-DroneDossier=$J/jeu" -RenderOffscreen -windowed -ResX=1920 -ResY=1080
    [ -e "$J/ouvert" ] || { echo "ÉCHEC : le logiciel n'a pas été ouvert" >&2; exit 1; }
    ! pgrep -f "$RACINE/external/betaflight/obj" >/dev/null || { echo "ÉCHEC : Betaflight tourne encore" >&2; exit 1; }
    ;;
  extensions)
    mkdir -p "$RACINE/travail/captures" "$J/config/drone-simul" "$XDG_DATA_HOME"
    (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless)
    HEADLESS="$RACINE/rust/target/release/drone-headless"
    # D'abord le refus : avec un profil hors du projet, le jeu s'arrête avant de l'ouvrir. Un reste d'installation y servirait de preuve : le jeu l'effacerait.
    HORS="$(mktemp -d -p "$HOME/.cache" drone-simul.XXXXXX)"
    trap 'rm -rf "$HORS"' EXIT
    mkdir -p "$HORS/extensions/.retire-temoin"
    LIMITE=(timeout -k 10 120)
    ! lancer -unattended -stdout -FullStdOutLogOutput -RenderOffscreen "-DroneProfil=$HORS" "-ExecCmds=Automation RunTests DroneUiJeu.Extensions;Quit" >"$J/isolement.txt" 2>&1 || { echo "ÉCHEC : essai accepté hors du projet, voir $J/isolement.txt" >&2; exit 1; }
    grep -aq 'DRONEUI_ISOLEMENT refusé' "$J/isolement.txt" && ! grep -aqE 'DRONESIM_CATALOGUE|Test Started' "$J/isolement.txt" && [ "$(find "$HORS" | wc -l)" = 3 ] ||
      { echo "ÉCHEC : refus trop tard ou absent, voir $J/isolement.txt" >&2; exit 1; }
    # Un vrai record, volé pour cet essai dans son dossier : retirer une extension ne doit pas y toucher.
    PROFILS="$XDG_DATA_HOME/drone-simul/profiles"
    timeout 100 "$RACINE/scripts/isoler.sh" "$HEADLESS" parcours "$RACINE/maps/tests/anneau-10.json" --mode contre-la-montre --tours 2 --profil "$XDG_DATA_HOME/drone-simul" \
      --betaflight "$RACINE/external/betaflight/obj/main/betaflight_SITL.elf" --dossier "$J/record" >"$J/record.txt" 2>&1 || { echo "ÉCHEC : record d'essai non volé, voir $J/record.txt" >&2; exit 1; }
    mv "$PROFILS/essai" "$PROFILS/joueur"
    printf 'map = "etherfpv.base/anneau-10"\ndrone = "etherfpv.base/5inch-6s"\nweather = "etherfpv.base/calme"\nmode = "time_trial"\n' >"$J/config/drone-simul/interface.toml"
    empreintes() { (cd "$PROFILS" && find . -type f ! -name '.*lock' -exec sha256sum {} + | sort -k 2); }
    empreintes >"$J/records-avant.txt"
    [ -s "$J/records-avant.txt" ] || { echo "ÉCHEC : aucun record d'essai" >&2; exit 1; }
    mkdir -p "$XDG_DATA_HOME/drone-simul/a-installer"
    for v in 1.0.0 1.1.0; do
      D="$J/archives/$v"
      rm -rf "$D"
      mkdir -p "$D/data"
      sed 's/^id = .*/id = "doux"/' "$RACINE/extensions/etherfpv.base/data/weather/calme.toml" >"$D/data/doux.toml"
      printf '%s\n' 'format = "drone-extension"' 'schema = 1' 'id = "ami.meteo"' "version = \"$v\"" 'author = "Ami"' 'license = "CC-BY-4.0"' \
        'title = { fr = "Vents d’ami", en = "Friend’s winds" }' '' '[[content]]' 'kind = "weather"' 'id = "doux"' 'title = { fr = "Doux", en = "Gentle" }' 'path = "data/doux.toml"' >"$D/extension.toml"
      "$HEADLESS" contenu "$D" --sceller --origine essai >/dev/null
      "$HEADLESS" extension faire "$D" "$XDG_DATA_HOME/drone-simul/a-installer/meteo-$v.dext" >/dev/null
    done
    # Coupée au milieu, comme un téléchargement interrompu.
    head -c 300 "$XDG_DATA_HOME/drone-simul/a-installer/meteo-1.0.0.dext" >"$XDG_DATA_HOME/drone-simul/a-installer/abimee.dext"
    essais DroneUiJeu.Extensions Extensions -RenderOffscreen -windowed -ResX=1920 -ResY=1080
    empreintes | diff "$J/records-avant.txt" - || { echo "ÉCHEC : les records ont changé" >&2; exit 1; }
    # Le catalogue du jeu suit : base, installée, remplacée, version de secours, retirée.
    suite="$(grep -aoE 'DRONESIM_CATALOGUE contenus=[0-9]+' "$J/DroneUiJeu.Extensions.txt" | sed 's/.*=//' | paste -sd ' ')"
    base="${suite%% *}"
    [ "$suite" = "$base $((base + 1)) $((base + 1)) $((base + 1)) $base" ] || { echo "ÉCHEC : contenus du jeu, l'un après l'autre : $suite" >&2; exit 1; }
    ;;
  demo) lancer -DroneUiDemo -windowed -ResX=1920 -ResY=1080 "${@:2}" ;;
  *) sed -n 3,10p "$0" >&2; exit 2 ;;
esac
