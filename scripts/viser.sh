#!/usr/bin/env bash
# Essai décisif du pilote de duel : cibles calculées, vrai Betaflight, six vols à la fois au plus.
# Usage : scripts/viser.sh [vols par cible, 20] [niveau, moyen]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
VOLS="${1:-20}"
NIVEAU="${2:-moyen}"
ENSEMBLE="${ENSEMBLE:-6}"
(cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless)
DOSSIER="$PWD/travail/viser"
rm -rf "$DOSSIER"
mkdir -p "$DOSSIER"
vol() {
  timeout 120 scripts/isoler.sh rust/target/release/drone-headless viser "$1" \
    --niveau "$NIVEAU" --graine "$2" --dossier "$DOSSIER/$1-$2" >"$DOSSIER/$1-$2.txt" 2>&1 ||
    echo "✘ manqué (code $?)" >>"$DOSSIER/$1-$2.txt"
}
ECHEC=0
for CIBLE in immobile ligne huit; do
  for ((n = 1; n <= VOLS; n++)); do
    while [ "$(jobs -rp | wc -l)" -ge "$ENSEMBLE" ]; do wait -n || true; done
    vol "$CIBLE" "$n" &
  done
  wait
  REUSSIS="$(cat "$DOSSIER/$CIBLE"-*.txt | grep -c '^✔ Touche' || true)"
  # Seuils du plan : 19 sur 20 pour une cible immobile, 18 sur 20 sinon.
  EXIGES=$((VOLS * 9))
  [ "$CIBLE" != immobile ] || EXIGES=$((VOLS * 19 / 2))
  echo "$CIBLE, $NIVEAU : $REUSSIS sur $VOLS ; $(cat "$DOSSIER/$CIBLE"-*.txt | grep -c Silences || true) avec un silence de Betaflight"
  grep -h 'Touche' "$DOSSIER/$CIBLE"-*.txt | sort | sed 's/^/  /'
  [ "$((REUSSIS * 10))" -ge "$EXIGES" ] || ECHEC=1
done
exit "$ECHEC"
