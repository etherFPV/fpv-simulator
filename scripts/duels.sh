#!/usr/bin/env bash
# Série de duels entiers sans Unreal, deux vrais Betaflight chacun, trois duels à la fois au plus.
# Usage : scripts/duels.sh [duels, 20] [niveau de la place 0, moyen] [niveau de la place 1, moyen]
# Deux niveaux égaux : échoue hors de 2 à 9 touches par duel, ou si un camp a plus de 65 % des touches.
# GRAINES="18 19 20" : ces graines-là, dans un dossier à part. ENSEMBLE=n : duels à la fois.
# REGLES=fichier : autres règles ; PAQUET=dossier.dsmap : carte hors du catalogue.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
DUELS="${1:-20}"
A="${2:-moyen}"
B="${3:-moyen}"
ENSEMBLE="${ENSEMBLE:-3}"
REGLES="${REGLES:-rust/crates/drone-headless/essais/duel-bando.toml}"
(cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-headless -p drone-pilot)
DOSSIER="$PWD/travail/duels/$(basename "$REGLES" .toml)/$A-$B"
DOSSIER+="${GRAINES:+-graines}"
GRAINES="${GRAINES:-$(seq -s " " "$DUELS")}"
DUELS="$(wc -w <<<"$GRAINES")"
rm -rf "$DOSSIER"
mkdir -p "$DOSSIER"
duel() {
  timeout 600 scripts/isoler.sh rust/target/release/drone-headless duel "$REGLES" \
    --niveau "$A" --contre "$B" --graine "$1" ${PAQUET:+--paquet "$PAQUET"} --dossier "$DOSSIER/$1" >"$DOSSIER/$1.txt" 2>&1 ||
    echo "✘ sans résultat (code $?)" >>"$DOSSIER/$1.txt"
}
for n in $GRAINES; do
  while [ "$(jobs -rp | wc -l)" -ge "$ENSEMBLE" ]; do wait -n || true; done
  duel "$n" &
done
wait
grep -H '^[✔✘]' "$DOSSIER"/*.txt | sed 's|.*/||' | sort -V
FINIS="$(cat "$DOSSIER"/*.txt | grep -c '^✔ Duel fini' || true)"
echo "$A contre $B : $FINIS duels finis sur $DUELS ; $(cat "$DOSSIER"/*.txt | grep -c Silences || true) avec un silence de Betaflight"
echo "points d'inactivité, hors des touches : $(cat "$DOSSIER"/*.txt | awk '/Points d.inactivité/ { a += $(NF-2); b += $NF } END { printf "%d à %d", a, b }')"
cat "$DOSSIER"/*.txt | sed -n 's/^✔ Duel fini : \(place \)*\([^ ,]*\).*, \([0-9]*\) à \([0-9]*\) en .*/\3 \4 \2/p' |
  awk -v pareils="$([ "$A" = "$B" ] && echo 1)" '
    { a += $1; b += $2; if ($3 == "0") g++; if ($3 == "1") p++; t = $1 + $2; if (t < 2 || t > 9) hors++ }
    END {
      part = a + b ? 100 * (a > b ? a : b) / (a + b) : 100
      printf "touches %d à %d, %.0f %% pour le meilleur camp ; gagnés %d, perdus %d ; hors de 2 à 9 touches : %d\n", a, b, part, g, p, hors
      if (pareils && (hors || part > 65)) { print "✘ critère manqué : 2 à 9 touches par duel, 65 % au plus pour un camp"; exit 1 }
    }'
[ "$FINIS" -eq "$DUELS" ]
