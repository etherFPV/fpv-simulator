#!/usr/bin/env bash
# Essaie un jeu empaqueté comme chez un joueur : copié hors du dépôt, en lecture seule, dossier personnel
# vide, réseau isolé, son factice, écran virtuel.
# Usage : scripts/essai-paquet.sh JEU [PARTIE...]     JEU : le dossier jeu/ de scripts/empaqueter.sh
# Shipping, sans option d'essai : la manette virtuelle ouvre les menus et lance un vol, puis le même jeu
#   tué en vol, abîmé ou incomplet : aucun Betaflight ne reste, et le menu dit pourquoi il refuse.
#   Aussi : pièce, thème et drone de l'atelier gardés après une relance, conteneur posé dans Saved/Paks
#   ignoré, extension de la communauté puis extension signée (clé jetable) installées et volées.
# Development : vols automatiques de la pièce, de la bando et de deux tours chronométrés. La partie
#   `rendu` mesure les images par seconde : à demander, machine calme.
# Images et journaux : travail/essai-paquet/.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
S="$RACINE/travail/essai-paquet"
# preparer-extensions COPIE : une météo non signée, « Plein air » signée par une clé jetable, et le
# simulateur qui connaît cette clé. Le jeu livré, lui, n'en connaît aucune.
if [ "${1:-}" = preparer-extensions ]; then
  E="$2/extensions"
  mkdir -p "$E/ami/data"
  (umask 077 && openssl genpkey -algorithm ed25519 -out "$E/cle.pem") 2>/dev/null
  "$RACINE/scripts/signer-extension.sh" --publique "$E/cle.pem" essai-jetable >"$E/cles.toml"
  (cd "$RACINE/rust" && DRONE_CLES_PUBLIQUES="$E/cles.toml" CARGO_TARGET_DIR="$RACINE/travail/essai-paquet-rust" cargo build -q --release -p drone-cabi -p drone-headless)
  export DRONE_HEADLESS="$RACINE/travail/essai-paquet-rust/release/drone-headless"
  cp "$RACINE/travail/essai-paquet-rust/release/libdrone_cabi.so" "$E/"
  sed 's/^seed = .*/seed = 77/; s/"brise"/"brise-ami"/' "$RACINE/extensions/etherfpv.base/data/weather/brise.toml" >"$E/ami/data/brise.toml"
  printf '%s\n' 'format = "drone-extension"' 'schema = 1' 'id = "ami.meteo"' 'version = "1.0.0"' 'title = { fr = "Brise d’un ami", en = "Friend breeze" }' 'author = "Un ami"' 'license = "CC-BY-4.0"' \
    '' '[[content]]' 'kind = "weather"' 'id = "brise-ami"' 'title = { fr = "Brise d’un ami", en = "Friend breeze" }' 'path = "data/brise.toml"' >"$E/ami/extension.toml"
  "$DRONE_HEADLESS" contenu "$E/ami" --sceller --origine essai >/dev/null
  cp -r "$RACINE/extensions/etherfpv.plein-air" "$E/plein-air"
  "$RACINE/scripts/signer-extension.sh" "$E/plein-air" "$E/cle.pem" >/dev/null
  for e in ami plein-air; do "$DRONE_HEADLESS" extension faire "$E/$e" "$E/$e.dext"; done
  rm "$E/cle.pem"
  exit
fi
if [ -z "${UNREAL_SEUL:-}" ]; then
  [ -x "${1:-}/jouer.sh" ] || { sed -n 4p "$0" >&2; exit 2; }
  [ -w /dev/uinput ] || { echo "INCOMPLET : pas d'accès à /dev/uinput" >&2; exit 3; }
  (cd "$RACINE/rust" && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-radio --example manette)
  mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
  # Hors de /tmp, que steam-run ne partage pas.
  COPIE="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}" etherfpv-paquet.XXXXXX)"
  trap 'chmod -R u+w "$COPIE"; rm -rf "$COPIE"' EXIT
  # Espace et accents dans le dossier ; le jeu est lancé par un lien.
  JEU="$COPIE/Jeu installé"
  cp -r --reflink=auto "$(realpath "$1")" "$JEU"
  ln -s "Jeu installé/jouer.sh" "$COPIE/etherFPV"
  chmod -R a-w "$JEU"
  parties=(piece bando chrono record)
  [ ! -x "$JEU/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping" ] ||
    parties=(vol interieur reglages atelier saved-paks communaute signee tue contenu-change simulateur-abime sans-betaflight sans-contenu sans-simulateur)
  [ $# = 1 ] || parties=("${@:2}")
  case " ${parties[*]} " in *" communaute "* | *" signee "*) nix-shell "$RACINE/shell.nix" --run "$(printf '%q ' "$0" preparer-extensions "$COPIE")" ;; esac
  # Un écran par lancement : weston plante quand plusieurs jeux s'y suivent.
  # shellcheck disable=SC2016
  UNREAL_SEUL=1 flock -o -w 1200 -E 3 "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" \
    bash -c 'for p in "${@:4}"; do "$1" "$2" "$3" "$p" || exit; done' _ "$RACINE/scripts/ecran-virtuel.sh" "$0" "$COPIE" "${parties[@]}"
  echo "Images et journaux : $S"
  exit
fi
COPIE="$1"
JEU="$COPIE/Jeu installé"
rate() { echo "ÉCHEC : $1, voir $D" >&2; exit 1; }
arreter() { [ -z "${PID:-}" ] || { kill "$PID" 2>/dev/null; wait "$PID" || true; PID=; }
  rm -f "$COPIE/ordres"
  # Attendue : elle suivrait sinon le fichier suivant, et le jeu verrait deux manettes.
  [ -z "${MANETTE:-}" ] || { wait "$MANETTE" || true; MANETTE=; }
}
trap arreter EXIT
# Dossier personnel hors du dépôt : l'atelier refuse d'écrire dans un dépôt git.
nommer() { D="$S/$1" M="$COPIE/maisons/$1"; }
# joueur NOM [réglage…] : dossier personnel neuf, avec ces réglages. `demarrer` le garde alors.
joueur() {
  nommer "$1"
  shift
  rm -rf "$D" "$M"
  mkdir -p "$D" "$M/.config/drone-simul"
  [ $# = 0 ] || printf '%s\n' "$@" >"$M/.config/drone-simul/interface.toml"
  GARDE=1
}
# demarrer NOM [options] : lance le jeu, sans attendre.
demarrer() {
  nommer "$1"
  shift
  [ -n "${GARDE:-}" ] || rm -rf "$D" "$M"
  mkdir -p "$D" "$M"
  (cd "$JEU" && find . -type f -printf '%P %s %T@\n' | sort) >"$D/avant.txt"
  # Un fichier à la place du dossier des réglages : rien ne peut y être enregistré.
  [ -z "${BLOQUE:-}" ] || { mkdir "$M/.config"; : >"$M/.config/drone-simul"; }
  HOME="$M" XDG_CONFIG_HOME="$M/.config" XDG_DATA_HOME="$M/.local/share" XDG_CACHE_HOME="$M/.cache" SDL_AUDIODRIVER=dummy SDL_AUDIO_DRIVER=dummy \
    SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1 timeout -k 10 300 "$RACINE/scripts/isoler.sh" "$COPIE/etherFPV" -windowed -ResX=1920 -ResY=1080 -nosplash "$@" >"$D/journal.txt" 2>&1 &
  PID=$!
}
intact() { (cd "$JEU" && find . -type f -printf '%P %s %T@\n' | sort) | cmp -s - "$D/avant.txt" || rate "le jeu écrit dans son dossier"; }
photo() {
  local t="$D/photo"
  rm -rf "$t"
  mkdir "$t"
  (cd "$t" && XDG_PICTURES_DIR="$t" "$RACINE/.nix/weston-corrige/bin/weston-screenshooter" >/dev/null 2>&1) || rate "image d'écran"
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

CROIX=304 ROND=305 TRIANGLE=307 OPTIONS=315 # codes Linux d'une DualSense
manette() {
  : >"$COPIE/ordres"
  "$RACINE/rust/target/release/examples/manette" "$COPIE/ordres" >/dev/null &
  MANETTE=$!
}
# Avant-vol, avec un autre drone : les réglages ne s'enregistrent que si un choix change.
avant_vol() {
  ouvrir "$1"
  appuyer $CROIX
  sleep 1
  if [ -z "${GARDE:-}" ]; then
    bas 2
    droite
  fi
  photo avant-vol
  # Toujours « Voler » : la sélection s'arrête à la dernière ligne.
  bas 12
}
droite() { ordre axe 16 1; ordre axe 16 0; }
# ouvrir NOM : le jeu, son menu, et une manette branchée.
ouvrir() {
  manette
  demarrer "$1"
  menu
}
# Par le menu, comme un joueur : « Quitter » est la dernière ligne de l'accueil.
quitter() {
  for _ in 1 2 3 4; do appuyer $ROND; sleep 0.3; done
  bas 12
  appuyer $CROIX
  for _ in $(seq 40); do kill -0 "$PID" 2>/dev/null || break; sleep 0.5; done
  ! kill -0 "$PID" 2>/dev/null || { photo echec; rate "« Quitter » ne ferme pas le jeu"; }
  wait "$PID" || rate "le jeu se ferme avec une erreur"
  PID=
  arreter
}
reglage() { grep -qE "^$1\$" "$M/.config/drone-simul/interface.toml" || rate "réglage absent : $1"; }
# installer DEXT IDENTIFIANT : par l'écran « Extensions ».
installer() {
  mkdir -p "$M/.local/share/drone-simul/a-installer"
  cp "$COPIE/extensions/$1" "$M/.local/share/drone-simul/a-installer/"
  ouvrir "$(basename "$D")"
  bas 5
  appuyer $CROIX
  sleep 2
  photo extensions
  appuyer $CROIX
  sleep 0.5
  appuyer $CROIX
  sleep 0.5
  photo confirmer
  bas 1
  appuyer $CROIX
  sleep 5
  photo installee
  [ -s "$M/.local/share/drone-simul/extensions/$2/etat.toml" ] || rate "extension non installée"
  quitter
}
decoller() {
  avant_vol "$1"
  partir
}
partir() {
  appuyer $CROIX
  for _ in $(seq 30); do ! betaflight || break; sleep 1; done
  betaflight || { photo echec; rate "aucun vol lancé depuis le menu"; }
  # Betaflight refuse d'armer avant d'être prêt.
  sleep 12
  photo pret
  appuyer $TRIANGLE
  ordre axe 1 "${GAZ:-70}"
  sleep 2
  photo en-vol
  # L'image change entre le sol et le vol.
  ! cmp -s "$D/pret.png" "$D/en-vol.png" || rate "image figée"
}
# refuser NOM : aucun vol ne part ; l'image montre pourquoi, à relire.
refuser() {
  avant_vol "$1"
  appuyer $CROIX
  sleep 5
  photo refus
  ! betaflight || rate "un vol part quand même"
  arreter
}
# sans NOM CHEMIN : le même jeu, un fichier en moins.
sans() {
  local f="$JEU/DroneSimul/$2"
  chmod u+w "$(dirname "$f")" "$f"
  mv "$f" "$COPIE/retire"
  refuser "$1"
  mv "$COPIE/retire" "$f"
}
# abimer NOM CHEMIN : le même jeu, un octet changé au début d'un fichier, de même taille.
abimer() {
  local f="$JEU/DroneSimul/$2"
  chmod u+w "$(dirname "$f")" "$f"
  cp -p "$f" "$COPIE/retire"
  printf '#' | dd of="$f" conv=notrunc status=none
  refuser "$1"
  mv "$COPIE/retire" "$f"
}
# voler NOM ATTENDU [options]
voler() {
  local attendu="$2" nom="$1"
  shift 2
  demarrer "$nom" -unattended -stdout -FullStdOutLogOutput "-DroneDossier=$S/$nom/vol" "-DroneCapture=$S/$nom/vol.png" "$@"
  wait "$PID" || true
  PID=
  grep -aoE 'DRONESIM_(MODELE|MUR|TOUR|PARCOURS|RENDU|IMAGE_LONGUE|ECHEC|REFUS).*' "$D/journal.txt" | sort | uniq -c || true
  grep -aqE "$attendu" "$D/journal.txt" || rate "$nom : « $attendu » absent"
  ! betaflight || rate "Betaflight tourne encore"
  intact
}
case "$2" in
  vol)
    decoller vol
    appuyer $OPTIONS
    sleep 1
    photo pause
    arreter
    ! betaflight || rate "Betaflight tourne encore"
    intact
    grep -q 'mode = "time_trial"' "$M/.config/drone-simul/interface.toml" && grep -q 'reference-5inch-6s' "$M/.config/drone-simul/interface.toml" ||
      rate "choix absents du dossier du joueur"
    echo "Shipping : menus et vol à la manette, choix gardés dans le dossier du joueur, dossier du jeu intact"
    ;;
  tue)
    decoller tue
    # Le jeu lui-même, pas ce qui l'entoure : ses enfants doivent s'arrêter sans lui.
    for p in $(pgrep -f DroneSimul-Linux-Shipping); do
      case "$(readlink "/proc/$p/exe")" in "$JEU"/*/DroneSimul-Linux-Shipping) kill -KILL "$p" && touch "$D/tue" ;; esac
    done
    [ -e "$D/tue" ] || rate "programme du jeu introuvable"
    for _ in $(seq 20); do betaflight || break; sleep 0.1; done
    ! betaflight || rate "Betaflight survit au jeu tué"
    echo "Jeu tué en vol : aucun Betaflight ne reste"
    ;;
  contenu-change) abimer "$2" extensions/etherfpv.base/data/maps/anneau-10/1.0.0.dsmap/course.json ;;
  simulateur-abime) abimer "$2" Simulateur/libdrone_cabi.so ;;
  sans-betaflight) BLOQUE=1 sans "$2" Betaflight/betaflight_SITL.elf ;;
  sans-contenu) sans "$2" extensions/etherfpv.base ;;
  sans-simulateur) sans "$2" Simulateur/libdrone_cabi.so ;;
  interieur)
    joueur interieur 'map = "etherfpv.base/piece"' 'drone = "etherfpv.base/whoop-65-1s"' 'mode = "free"'
    # Gaz hauts : à 70, ce drone léger reste posé.
    GAZ=15 decoller interieur
    arreter
    intact
    echo "Shipping : vol du petit drone dans la pièce"
    ;;
  reglages)
    joueur reglages
    ouvrir reglages
    bas 3
    appuyer $CROIX
    sleep 0.5
    droite
    quitter
    reglage 'theme = "day"'
    mv "$D/menu.png" "$D/menu-nuit.png"
    ouvrir reglages
    reglage 'theme = "day"'
    ! cmp -s "$D/menu-nuit.png" "$D/menu.png" || rate "thème perdu"
    quitter
    intact
    echo "Shipping : thème choisi, gardé après une relance"
    ;;
  atelier)
    joueur atelier 'map = "etherfpv.base/bando"' 'mode = "free"'
    ouvrir atelier
    bas 2
    appuyer $CROIX
    sleep 3
    photo atelier
    # Batterie changée, puis « Garder ».
    bas 3
    droite
    sleep 3
    photo atelier-change
    bas 1
    appuyer $CROIX
    sleep 3
    photo atelier-garde
    bas 12
    appuyer $CROIX
    sleep 1
    photo avant-vol
    bas 12
    partir
    reglage 'drone = "local/.*"'
    arreter
    mkdir "$D/premier"
    mv "$D"/*.png "$D/premier/"
    decoller atelier
    reglage 'drone = "local/.*"'
    arreter
    intact
    echo "Shipping : drone composé à l'atelier, volé, retrouvé et revolé après une relance"
    ;;
  saved-paks)
    # Sans rien demander, Unreal charge ce qu'on y pose. Le piège remplace les textes du menu.
    joueur saved-paks
    piege="$D/piege"
    mkdir -p "$piege"
    python3 -c 'import json,sys; print(json.dumps({k: "PIEGE" for k in json.load(open(sys.argv[1]))}))' "$RACINE/Plugins/DroneUi/Resources/Textes/fr.json" >"$piege/fr.json"
    printf '"%s" "../../../DroneSimul/Plugins/DroneUi/Resources/Textes/fr.json"\n' "$piege/fr.json" >"$piege/liste.txt"
    "$RACINE/scripts/moteur.sh" 300 "${UE_ROOT:-$HOME/UnrealEngine/5.9}/Engine/Binaries/Linux/UnrealPak" "$piege/pakchunk99-piege_9_P.pak" "-Create=$piege/liste.txt" >"$piege/creation.txt" 2>&1 || rate "création du piège"
    # Sans .utoc ni .ucas à côté, Unreal refuse le conteneur : ceux du jeu, copiés, font l'affaire.
    for e in utoc ucas; do cp --reflink=auto "$JEU/DroneSimul/Content/Paks/DroneSimul-Linux.$e" "$piege/pakchunk99-piege_9_P.$e"; done
    ouvrir saved-paks
    quitter
    mv "$D/menu.png" "$D/menu-seul.png"
    # Même chemin que celui du jeu, à l'intérieur : le motif du jeu ne doit pas s'y tromper.
    for d in . DroneSimul/Content/Paks; do
      mkdir -p "$M/.config/Epic/DroneSimul/Saved/Paks/$d"
      cp --reflink=auto "$piege"/pakchunk99-* "$M/.config/Epic/DroneSimul/Saved/Paks/$d/"
      ouvrir saved-paks
      quitter
      ecart="$(nix-shell "$RACINE/shell.nix" --run "magick compare -metric AE -fuzz 10% '$D/menu-seul.png' '$D/menu.png' null: 2>&1" | sed 's/[ (].*//' || true)"
      awk -v n="$ecart" 'BEGIN { exit !(n ~ /^[0-9.e+]+$/ && n + 0 < 2000) }' || rate "Saved/Paks/$d chargé : $ecart points changés"
    done
    echo "Shipping : conteneur posé dans Saved/Paks ignoré"
    ;;
  communaute)
    joueur communaute
    installer ami.dext ami.meteo
    sed -i 's|^weather = .*|weather = "ami.meteo/brise-ami"|' "$M/.config/drone-simul/interface.toml" 2>/dev/null || true
    grep -qs brise-ami "$M/.config/drone-simul/interface.toml" || printf 'weather = "ami.meteo/brise-ami"\n' >>"$M/.config/drone-simul/interface.toml"
    decoller communaute
    arreter
    intact
    echo "Shipping : météo de la communauté installée par le menu, retrouvée après une relance, volée"
    ;;
  signee)
    joueur signee
    # Le jeu livré la refuse : il ne connaît pas la clé jetable.
    mkdir -p "$M/.local/share/drone-simul/a-installer"
    cp "$COPIE/extensions/plein-air.dext" "$M/.local/share/drone-simul/a-installer/"
    ouvrir signee
    bas 5
    appuyer $CROIX
    sleep 2
    photo refusee
    quitter
    [ ! -e "$M/.local/share/drone-simul/extensions/etherfpv.plein-air" ] || rate "clé inconnue acceptée"
    f="$JEU/DroneSimul/Simulateur/libdrone_cabi.so"
    chmod u+w "$(dirname "$f")" "$f"
    mv "$f" "$COPIE/retire"
    cp "$COPIE/extensions/libdrone_cabi.so" "$f"
    installer plein-air.dext etherfpv.plein-air
    printf '%s\n' 'map = "etherfpv.plein-air/bando-freestyle"' 'drone = "etherfpv.base/5inch-6s"' 'mode = "free"' >"$M/.config/drone-simul/interface.toml"
    decoller signee
    arreter
    mv "$COPIE/retire" "$f"
    echo "« Plein air » signée par une clé jetable : refusée par le jeu livré, installée par celui qui connaît la clé, carte de freestyle volée"
    ;;
  record)
    # Record écrit par un premier lancement, montré par le second avant la fin de son tour.
    joueur record
    tour() { GARDE=1 voler record 'DRONESIM_TOUR numero=1 ' -DroneDemo -DroneMode=contre-la-montre -DroneMeteo=calme -DroneCarte=anneau-10 -DroneTours=1 -DroneEssaiClasse "-DroneProfil=$M/.local/share/drone-simul" "$@"; }
    tour -DroneVitesse=3
    temps="$(grep -aoE 'DRONESIM_TOUR .*' "$D/journal.txt" | sed -E 's/.*affiche=([^ ]+).*/\1/')"
    tour -DroneVitesse=2.5
    grep -aqF "DRONESIM_RECORD affiche=$temps" <(sed '/DRONESIM_TOUR numero=1/,$d' "$D/journal.txt") || rate "record de $temps perdu"
    echo "Record de $temps gardé après une relance"
    ;;
  piece) voler piece 'DRONESIM_PARCOURS portiques=2 traversees=4 chocs=0' -DroneDemo -DroneModele=whoop-65-1s -DroneCarte=etherfpv.base/piece ;;
  bando)
    voler bando 'DRONESIM_DEMO t=2[0-9]\.[0-9] .*arme=1' -DroneDemo -DroneCarte=etherfpv.base/bando
    grep -aqE 'DRONESIM_MODELE FutRouge ecart_cm=[0-4]\.' "$D/journal.txt" || rate "décors absents"
    ;;
  chrono) voler chrono 'DRONESIM_TOUR numero=2 .*ecart=[+-].* raisons=$' -DroneDemo -DroneMode=contre-la-montre -DroneMeteo=calme -DroneCarte=anneau-10 -DroneTours=2 -DroneEssaiClasse ;;
  rendu*)
    # rendu : bando ; rendu-CARTE : une autre carte de base.
    carte="${2#rendu}"
    carte="${carte#-}"
    echo "Charge au départ : $(cut -d' ' -f1 /proc/loadavg)"
    voler "$2" 'DRONESIM_RENDU images=' -DroneRendu "-DroneCarte=etherfpv.base/${carte:-bando}" '-ini:Engine:[SystemSettings]:r.VSync=0'
    ;;
esac
