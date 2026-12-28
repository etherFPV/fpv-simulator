#!/usr/bin/env bash
# Essaie un jeu empaqueté comme chez un joueur : copié hors du dépôt, en lecture seule, dossier personnel
# vide, réseau isolé, son factice, écran virtuel.
# Usage : scripts/essai-paquet.sh JEU [PARTIE...]     JEU : le dossier jeu/ de scripts/empaqueter.sh
# Shipping, sans option d'essai : la manette virtuelle ouvre les menus et lance un vol, puis le même jeu
#   sans Betaflight, sans contenu et sans simulateur doit dire ce qui manque.
# Development : vols automatiques de la pièce, de la bando et de deux tours chronométrés. La partie
#   `rendu` mesure les images par seconde : à demander, machine calme.
# Images et journaux : travail/essai-paquet/.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
S="$RACINE/travail/essai-paquet"
if [ -z "${UNREAL_SEUL:-}" ]; then
  [ -x "${1:-}/jouer.sh" ] || { sed -n 4p "$0" >&2; exit 2; }
  [ -w /dev/uinput ] || { echo "INCOMPLET : pas d'accès à /dev/uinput" >&2; exit 3; }
  (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-radio --example manette)
  mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
  # Hors de /tmp, que steam-run ne partage pas.
  COPIE="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}" etherfpv-paquet.XXXXXX)"
  trap 'chmod -R u+w "$COPIE"; rm -rf "$COPIE"' EXIT
  cp -r --reflink=auto "$(realpath "$1")" "$COPIE/jeu"
  chmod -R a-w "$COPIE/jeu"
  parties=(piece bando chrono)
  [ ! -x "$COPIE/jeu/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping" ] || parties=(vol sans-betaflight sans-contenu sans-simulateur)
  [ $# = 1 ] || parties=("${@:2}")
  # Un écran par lancement : weston plante quand plusieurs jeux s'y suivent.
  # shellcheck disable=SC2016
  UNREAL_SEUL=1 flock -o -w 1200 -E 3 "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" \
    bash -c 'for p in "${@:4}"; do "$1" "$2" "$3" "$p" || exit; done' _ "$RACINE/scripts/ecran-virtuel.sh" "$0" "$COPIE" "${parties[@]}"
  echo "Images et journaux : $S"
  exit
fi
COPIE="$1"
JEU="$COPIE/jeu"
rate() { echo "ÉCHEC : $1, voir $D" >&2; exit 1; }
arreter() { [ -z "${PID:-}" ] || { kill "$PID" 2>/dev/null; wait "$PID" || true; PID=; }; rm -f "$COPIE/ordres"; }
trap arreter EXIT
# demarrer NOM [options] : lance le jeu, sans attendre.
demarrer() {
  D="$S/$1"
  shift
  rm -rf "$D"
  mkdir -p "$D/maison"
  (cd "$JEU" && find . -type f -printf '%P %s %T@\n' | sort) >"$D/avant.txt"
  HOME="$D/maison" XDG_CONFIG_HOME="$D/maison/.config" XDG_CACHE_HOME="$D/maison/.cache" SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy \
    SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1 timeout -k 10 300 "$RACINE/scripts/isoler.sh" "$JEU/jouer.sh" -windowed -ResX=1920 -ResY=1080 -nosplash "$@" >"$D/journal.txt" 2>&1 &
  PID=$!
}
intact() { (cd "$JEU" && find . -type f -printf '%P %s %T@\n' | sort) | cmp -s - "$D/avant.txt" || rate "le jeu écrit dans son dossier"; }
photo() {
  local t="$D/photo"
  rm -rf "$t"
  mkdir "$t"
  (cd "$t" && XDG_PICTURES_DIR="$t" "$RACINE/.nix/weston/bin/weston-screenshooter" >/dev/null 2>&1) || rate "image d'écran"
  mv "$t"/*.png "$D/$1.png"
  rmdir "$t"
}
# Une image unie, avant l'ouverture des menus, tient en quelques Ko.
menu() {
  for _ in $(seq 60); do
    kill -0 "$PID" 2>/dev/null || rate "le jeu s'est fermé"
    photo menu
    [ "$(stat -c %s "$D/menu.png")" -lt 100000 ] || { sleep 2; photo menu; return; }
    sleep 1
  done
  rate "menu jamais affiché"
}
ordre() { echo "$*" >>"$COPIE/ordres"; sleep 0.15; }
appuyer() { ordre bouton "$1" 1; ordre bouton "$1" 0; }
bas() { for _ in $(seq "$1"); do ordre axe 17 1; ordre axe 17 0; done; }
betaflight() { pgrep -f "$JEU/DroneSimul/Betaflight" >/dev/null; }

CROIX=304 TRIANGLE=307 OPTIONS=315 # codes Linux d'une DualSense
manette() {
  : >"$COPIE/ordres"
  "$RACINE/rust/target/release/examples/manette" "$COPIE/ordres" >/dev/null &
}
# sans CHEMIN : le même jeu, un fichier en moins ; l'image de l'avant-vol montre le texte.
sans() {
  local f="$JEU/DroneSimul/$1"
  chmod u+w "$(dirname "$f")" "$f"
  mv "$f" "$COPIE/retire"
  manette
  demarrer "$2"
  menu
  appuyer $CROIX
  sleep 1
  bas 6
  photo avant-vol
  appuyer $CROIX
  sleep 3
  ! betaflight || rate "un vol part quand même"
  arreter
  mv "$COPIE/retire" "$f"
}
# voler NOM ATTENDU [options]
voler() {
  local attendu="$2" nom="$1"
  shift 2
  demarrer "$nom" -unattended -stdout -FullStdOutLogOutput "-DroneDossier=$S/$nom/vol" "-DroneCapture=$S/$nom/vol.png" "$@"
  wait "$PID" || true
  PID=
  grep -aoE 'DRONESIM_(MODELE|MUR|TOUR|PARCOURS|RENDU|ECHEC|REFUS).*' "$D/journal.txt" | sort | uniq -c || true
  grep -aqE "$attendu" "$D/journal.txt" || rate "$nom : « $attendu » absent"
  ! betaflight || rate "Betaflight tourne encore"
  intact
}
case "$2" in
  vol)
    manette
    demarrer vol
    menu
    appuyer $CROIX
    sleep 1
    # Un autre drone : les réglages ne s'enregistrent que si un choix change.
    bas 2
    ordre axe 16 1
    ordre axe 16 0
    photo avant-vol
    bas 4
    appuyer $CROIX
    for _ in $(seq 30); do ! betaflight || break; sleep 1; done
    betaflight || { photo echec; rate "aucun vol lancé depuis le menu"; }
    # Betaflight refuse d'armer avant d'être prêt.
    sleep 12
    photo pret
    appuyer $TRIANGLE
    ordre axe 1 70
    sleep 2
    photo en-vol
    appuyer $OPTIONS
    sleep 1
    photo pause
    arreter
    ! betaflight || rate "Betaflight tourne encore"
    intact
    grep -q 'mode = "time_trial"' "$D/maison/.config/drone-simul/interface.toml" && grep -q 'reference-5inch-6s' "$D/maison/.config/drone-simul/interface.toml" ||
      rate "choix absents du dossier du joueur"
    # L'image change entre le sol et le vol.
    ! cmp -s "$D/pret.png" "$D/en-vol.png" || rate "image figée"
    echo "Shipping : menus et vol à la manette, choix gardés dans le dossier du joueur, dossier du jeu intact"
    ;;
  sans-betaflight) sans Betaflight/betaflight_SITL.elf "$2" ;;
  sans-contenu) sans extensions/etherfpv.base "$2" ;;
  sans-simulateur) sans Simulateur/libdrone_cabi.so "$2" ;;
  piece) voler piece 'DRONESIM_PARCOURS portiques=2 traversees=4 chocs=0' -DroneDemo -DroneModele=whoop-65-1s -DroneCarte=etherfpv.base/piece ;;
  bando)
    voler bando 'DRONESIM_DEMO t=2[0-9]\.[0-9] .*arme=1' -DroneDemo -DroneCarte=etherfpv.base/bando
    grep -aqE 'DRONESIM_MODELE FutRouge ecart_cm=[0-4]\.' "$D/journal.txt" || rate "décors absents"
    ;;
  chrono) voler chrono 'DRONESIM_TOUR numero=2 .*ecart=[+-].* raisons=$' -DroneDemo -DroneMode=contre-la-montre -DroneMeteo=calme -DroneCarte=anneau-10 -DroneTours=2 -DroneEssaiClasse ;;
  rendu) voler rendu 'DRONESIM_RENDU images=' -DroneRendu -DroneCarte=etherfpv.base/bando '-ini:Engine:[SystemSettings]:r.VSync=0' ;;
esac
