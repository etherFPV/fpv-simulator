#!/usr/bin/env bash
# En-tête C à jour, puis essai de la bibliothèque depuis un programme C.
# Usage : scripts/essai-c.sh [vol]   (vol : avec le vrai Betaflight, environ 2 min)
#         scripts/essai-c.sh entete  (réécrit l'en-tête)
# DRONE_LIB, DRONE_ELF et DRONE_LANCEUR : essayer d'autres fichiers, comme ceux de scripts/composants.sh.
# DRONE_HEADLESS : en plus, le vol automatique de l'atelier, 90 s de vol sur une machine calme.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
CRATE=rust/crates/drone-cabi
CIBLE="${CARGO_TARGET_DIR:-$PWD/rust/target}"
MODE="${1:-}"
export DRONE_BASE="$PWD/extensions/etherfpv.base"
DRONES=extensions/etherfpv.base/data/drones
ENTETE="$CRATE/include/drone_sim.h"
SORTIE="$PWD/travail/essai-c"
LIB="${DRONE_LIB:-$CIBLE/debug/libdrone_cabi.so}"
ELF="${DRONE_ELF:-$PWD/external/betaflight/obj/main/betaflight_SITL.elf}"
mkdir -p "$SORTIE"
generer() { cbindgen --quiet --config "$CRATE/cbindgen.toml" --output "$1" "$CRATE"; }
if [ "$MODE" = entete ]; then
  generer "$ENTETE"
  exit
fi
generer "$SORTIE/drone_sim.h"
diff -u "$ENTETE" "$SORTIE/drone_sim.h" ||
  { echo "En-tête C périmé : lancer scripts/essai-c.sh entete" >&2; exit 1; }
(cd rust && cargo build -q -p drone-cabi -p map-cli -p drone-headless)
# Hors du dépôt, sinon drone-map refuse.
CARTES="$(mktemp -d)"
trap 'rm -rf "$CARTES"' EXIT
"$CIBLE/debug/drone-map" create essai maps/tests/anneau-10.json --workspace "$CARTES" >/dev/null
DRONE_PAQUET="$("$CIBLE/debug/drone-map" generate essai --workspace "$CARTES" | cut -f2)"
export DRONE_PAQUET
# Deux versions d'une extension d'inconnu, et une archive piégée.
export DRONE_ARCHIVES="$CARTES/archives"
mkdir -p "$DRONE_ARCHIVES" "$CARTES/ami/data/weather"
for V in 1.0.0:3.5 1.1.0:4.0; do
  sed "s/^id = .*/id = \"doux\"/; s/^wind_mps = .*/wind_mps = ${V#*:}/" "$DRONE_BASE/data/weather/brise.toml" >"$CARTES/ami/data/weather/doux.toml"
  printf '%s\n' 'format = "drone-extension"' 'schema = 1' 'id = "ami.meteo"' "version = \"${V%:*}\"" 'author = "Ami"' 'license = "CC-BY-4.0"' \
    "title = { fr = \"Vents d'ami\", en = \"Friend's winds\" }" '[[content]]' 'id = "doux"' 'kind = "weather"' \
    'path = "data/weather/doux.toml"' 'title = { fr = "Doux", en = "Gentle" }' >"$CARTES/ami/extension.toml"
  "$CIBLE/debug/drone-headless" contenu "$CARTES/ami" --sceller --origine essai >/dev/null
  "$CIBLE/debug/drone-headless" extension faire "$CARTES/ami" "$DRONE_ARCHIVES/ami-${V%:*}.dext"
done
echo piege >"$DRONE_ARCHIVES/piege.dext"
# Unreal lit cet en-tête en C++20, où des mots de plus sont réservés.
g++ -std=c++20 -Wall -Wextra -Werror -fsyntax-only -x c++ "$CRATE/include/drone_sim.h"
DOUBLES="$(awk '$2 ~ /^DS_EVENT_/ && vu[$3]++ { print $2 }' "$CRATE/include/drone_sim.h")"
[ -z "$DOUBLES" ] || { echo "Numéro d'événement déjà pris : $DOUBLES" >&2; exit 1; }
gcc -std=c11 -Wall -Wextra -Werror -O1 "-I$CRATE/include" "$CRATE/tests/essai.c" -o "$SORTIE/essai" -ldl
if [ "$MODE" = vol ]; then
  # Catalogue dont une carte se boucle en 5 s : un aller-retour à travers un portique.
  (cd rust && cargo build -q -p drone-headless -p drone-pilot)
  export DRONE_PILOTE="${DRONE_PILOTE:-$CIBLE/debug/drone-pilot}"
  carte() { "$CIBLE/debug/drone-map" "$@" --workspace "$CARTES" 2>/dev/null; }
  export DRONE_BASE_COURTE="$CARTES/base"
  cp -r "$DRONE_BASE" "$DRONE_BASE_COURTE"
  carte create anneau-10 "$CRATE/tests/aller-retour.json" >/dev/null
  PAQUET="$(carte publish anneau-10 1.0.0 --build "$(carte generate anneau-10 | cut -f1)" --extension etherfpv.base | tail -1)"
  cp "$PAQUET"/* "$DRONE_BASE_COURTE/data/maps/anneau-10/1.0.0.dsmap/"
  "$CIBLE/debug/drone-headless" contenu "$DRONE_BASE_COURTE" --sceller --origine essai >/dev/null
  # À garder : des réglages laissés par un passage coupé seraient repris, et l'essai suivant
  # échouerait. Ligne déjà perdue trois fois dans des fusions.
  rm -rf "$SORTIE/sitl"
  mkdir -p "$SORTIE/sitl"
  # Les vols attendent Betaflight, qui tourne en temps réel : tous ensemble, chacun dans son réseau et son dossier.
  scene() {
    local d="$SORTIE/sitl/$1" t=$SECONDS code=0 vol=()
    [ "$1" = sans_vol ] || vol=("$ELF" "$PWD/$DRONES/5inch-6s/betaflight.txt" "$d" "$1")
    [ "$1" != ports_ouverts ] || export ISOLEMENT=refuse
    timeout -k 10 200 scripts/isoler.sh ${DRONE_LANCEUR:-} "$SORTIE/essai" "$LIB" "$DRONES"/{5inch-6s,whoop-65-1s}/physics.toml \
      "${vol[@]}" >"$d.txt" 2>&1 || code=$?
    if [ "$code" = 0 ]; then echo "✔ $1 : $((SECONDS - t)) s"; else echo "✘ $1 : code $code, $((SECONDS - t)) s"; cat "$d.txt"; fi
    return "$code"
  }
  SCENES="$("$SORTIE/essai" scenes)"
  [ -n "$SCENES" ] || { echo "ÉCHEC : aucun vol dans l'essai C" >&2; exit 1; }
  VOLS=() RATE=0
  for s in sans_vol $SCENES; do
    scene "$s" &
    VOLS+=($!)
  done
  for v in "${VOLS[@]}"; do wait "$v" || RATE=1; done
  [ "$RATE" = 0 ] || exit 1
  # Le retour au départ est dans le journal : le rejeu donne le même vol.
  "$CIBLE/debug/drone-headless" rejeu "$SORTIE/sitl/sortir/sorti.dsvol" --carte "$CRATE/tests/aller-retour.json"
  exit
fi
"$SORTIE/essai" "$LIB" "$DRONES"/{5inch-6s,whoop-65-1s}/physics.toml
