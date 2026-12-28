#!/usr/bin/env bash
# Niveaux des adversaires : chaque niveau vole 20 fois un tour, avec 20 graines. Il faut au moins 18
# arrivées par niveau et des temps médians dans l'ordre. Environ 2 min par carte ; hors du contrôle complet.
# Usage : [METEO=rafales] [TOURS=3] scripts/niveaux.sh [carte...]   (sans vent, un tour, anneau-10 et bando)
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[ $# -gt 0 ] || set -- anneau-10 bando
(cd rust && env -u CARGO_TARGET_DIR cargo build -q --release -p drone-pilot)
D="$PWD/travail/niveaux"
rm -rf "$D"
mkdir -p "$D"
# Entrée qui ne se ferme qu'avec ce script : chaque pilote s'arrête alors aussi.
mkfifo "$D/entree"
exec 7<>"$D/entree"
for carte in "$@"; do
  for niveau in debutant moyen bon; do
    for graine in $(seq 20); do
      # Vingt à la fois : environ trois cœurs.
      while [ "$(jobs -rp | wc -l)" -ge 20 ]; do wait -n || true; done
      nom="$carte-$niveau-$graine"
      rust/target/release/drone-pilot "$carte" --niveau "$niveau" --graine "$graine" --tours "${TOURS:-1}" ${METEO:+--meteo "$METEO" "$graine" 0} \
        --dossier "$D/$nom" <&7 2>&1 | grep -v ^POSE >"$D/$nom.txt" &
    done
  done
done
wait || true
ECHEC=0
for carte in "$@"; do
  avant=
  for niveau in debutant moyen bon; do
    temps="$(cat "$D/$carte-$niveau"-*.txt | awk '$1 == "ARRIVEE" { print $2 }' | sort -g)"
    arrivees="$(grep -c . <<<"$temps" || true)"
    mediane="$(awk '{ t[NR] = $1 } END { print NR ? (t[int((NR + 1) / 2)] + t[int(NR / 2) + 1]) / 2 : 0 }' <<<"$temps")"
    verdict=✔
    [ "$arrivees" -ge 18 ] && awk "BEGIN { exit !(${avant:-1e9} > $mediane) }" || { verdict=✘ ECHEC=1; }
    echo "$verdict $carte, $niveau : $arrivees arrivées sur 20, médiane $mediane s"
    grep -LE '^ARRIVEE' "$D/$carte-$niveau"-*.txt | while read -r f; do echo "    $(basename "$f" .txt) : $(tail -1 "$f")"; done
    avant="$mediane"
  done
done
exit "$ECHEC"
