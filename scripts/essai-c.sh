#!/usr/bin/env bash
# En-tête C à jour, puis essai de la bibliothèque depuis un programme C.
# Usage : scripts/essai-c.sh [vol]   (vol : avec le vrai Betaflight, environ 25 s)
#         scripts/essai-c.sh entete  (réécrit l'en-tête)
# DRONE_LIB, DRONE_ELF et DRONE_LANCEUR : essayer d'autres fichiers, comme ceux de scripts/composants.sh.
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
(cd rust && cargo build -q -p drone-cabi -p map-cli)
# Hors du dépôt, sinon drone-map refuse.
CARTES="$(mktemp -d)"
trap 'rm -rf "$CARTES"' EXIT
"$CIBLE/debug/drone-map" create essai maps/tests/anneau-10.json --workspace "$CARTES" >/dev/null
DRONE_PAQUET="$("$CIBLE/debug/drone-map" generate essai --workspace "$CARTES" | cut -f2)"
export DRONE_PAQUET
gcc -std=c11 -Wall -Wextra -Werror -O1 "-I$CRATE/include" "$CRATE/tests/essai.c" -o "$SORTIE/essai" -ldl
if [ "$MODE" = vol ]; then
  rm -rf "$SORTIE/sitl"
  scripts/isoler.sh ${DRONE_LANCEUR:-} "$SORTIE/essai" "$LIB" "$DRONES"/{5inch-6s,whoop-65-1s}/physics.toml \
    "$ELF" "$PWD/$DRONES/5inch-6s/betaflight.txt" "$SORTIE/sitl"
  exit
fi
"$SORTIE/essai" "$LIB" "$DRONES"/{5inch-6s,whoop-65-1s}/physics.toml
