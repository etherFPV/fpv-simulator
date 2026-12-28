#!/usr/bin/env bash
# Poursuites entières avec le vrai Betaflight, six à la fois au plus, chacune dans son réseau isolé.
# Usage : scripts/poursuites.sh CARTE.json NIVEAU [parties, 20] [victoires exigées, 0]
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
CARTE="$1"
NIVEAU="$2"
PARTIES="${3:-20}"
EXIGEES="${4:-0}"
ENSEMBLE="${ENSEMBLE:-6}"
(cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless)
DOSSIER="$PWD/travail/poursuites/$(basename "$CARTE" .json)-$NIVEAU"
rm -rf "$DOSSIER"
mkdir -p "$DOSSIER"
partie() {
  timeout 240 scripts/isoler.sh rust/target/release/drone-headless poursuite "$CARTE" \
    --niveau "$NIVEAU" --graine "$1" --dossier "$DOSSIER/$1" >"$DOSSIER/$1.txt" 2>&1 ||
    echo "✘ interrompue (code $?)" >>"$DOSSIER/$1.txt"
}
for ((n = 1; n <= PARTIES; n++)); do
  while [ "$(jobs -rp | wc -l)" -ge "$ENSEMBLE" ]; do wait -n || true; done
  partie "$n" &
done
wait
for ((n = 1; n <= PARTIES; n++)); do
  echo "$n : $(grep -a '  Écart' "$DOSSIER/$n.txt" || true) $(tail -1 "$DOSSIER/$n.txt")"
done
# Des parties toutes pareilles n'en valent qu'une : la graine doit changer le vol.
# Signature : la marge à chaque portique, au centimètre ; deux vols de même graine ont la même.
signature() { grep -ao 'margin_m: Some([0-9.-]*' "$1" | sed 's/.*(//' | xargs printf '%.2f '; echo; }
DIVERS="$(for ((n = 1; n <= PARTIES; n++)); do signature "$DOSSIER/$n.txt"; done | sort -u | wc -l)"
echo "$DIVERS parties différentes sur $PARTIES"
[ "$PARTIES" = 1 ] || [ "$((2 * DIVERS))" -ge "$PARTIES" ] || { echo "✘ la graine ne change rien" >&2; exit 1; }
echo "$(grep -al "Silences de Betaflight" "$DOSSIER"/*.txt | wc -l) parties avec un silence de Betaflight"
VICTOIRES="$(cat "$DOSSIER"/*.txt | grep -ac ' : Victoire' || true)"
echo "$VICTOIRES victoires sur $PARTIES, $NIVEAU, $CARTE"
! grep -aq '✘' "$DOSSIER"/*.txt && [ "$VICTOIRES" -ge "$EXIGEES" ]
