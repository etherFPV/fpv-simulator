#!/usr/bin/env bash
# Essai du viseur de duel : cibles calculées, vrai Betaflight, six vols à la fois au plus.
# Usage : scripts/viser.sh [vols par cible, 20] [niveau, moyen]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
VOLS="${1:-20}"
NIVEAU="${2:-moyen}"
ENSEMBLE="${ENSEMBLE:-6}"
(cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless)
DOSSIER="$PWD/travail/viser/$NIVEAU"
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
  CADENCE="$(cat "$DOSSIER/$CIBLE"-*.txt | sed -n 's/^  Par minute : //p' | sort -n |
    awk '{ v[NR] = $1 } END { print NR ? (v[int((NR + 1) / 2)] + v[int(NR / 2) + 1]) / 2 : "aucune" }')"
  echo "$CIBLE, $NIVEAU : $REUSSIS sur $VOLS ; $CADENCE touches par minute au milieu ; $(cat "$DOSSIER/$CIBLE"-*.txt | grep -c Silences || true) avec un silence de Betaflight"
  grep -h 'Touche' "$DOSSIER/$CIBLE"-*.txt | sort | sed 's/^/  /'
  # Seuils du plan : le débutant ne doit pas être trop fort, les autres doivent savoir toucher.
  if [ "$NIVEAU" = debutant ]; then
    [ "$CIBLE" = immobile ] ||
      awk -v c="$CADENCE" 'BEGIN { exit !(c != "aucune" && c <= 4) }' || ECHEC=1
  else
    EXIGES=$((VOLS * 9))
    [ "$CIBLE" != immobile ] || EXIGES=$((VOLS * 19 / 2))
    [ "$((REUSSIS * 10))" -ge "$EXIGES" ] || ECHEC=1
  fi
done
exit "$ECHEC"
