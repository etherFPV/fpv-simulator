#!/usr/bin/env bash
# Mesure de temps : lance une commande seule et note l'état de la machine.
# Usage : scripts/mesurer.sh <commande...>
# Code 3 : NON MESURABLE, quel que soit le résultat affiché. Ce n'est pas une réussite.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# Supposé : cœurs occupés par d'autres programmes au-delà desquels la mesure ne vaut rien.
LIMITE=2
# Temps de calcul de la machine, puis de nos seuls enfants, en centièmes de seconde.
compter() {
  local cpu moi
  read -ra cpu </proc/stat
  read -ra moi <"/proc/$$/stat"
  echo "$((cpu[1] + cpu[2] + cpu[3] + cpu[6] + cpu[7])) $((moi[15] + moi[16])) $(date +%s%N)"
}
AVANT="$(compter)"
CODE=0
"$@" || CODE=$?
APRES="$(compter)"
AUTRES="$(echo "$AVANT $APRES" | awk '{ printf "%.1f", (($4 - $1) - ($5 - $2)) * 1e7 / ($6 - $3) }')"
echo "  machine : $AUTRES cœurs pris par d'autres programmes sur $(nproc), charge $(cut -d' ' -f1 /proc/loadavg)"
POURQUOI=
chrt -f 10 true 2>/dev/null || POURQUOI="priorité temps réel refusée par le système"
awk "BEGIN { exit !($AUTRES > $LIMITE) }" && POURQUOI="machine occupée par d'autres programmes"
[ "$CODE" != 3 ] || POURQUOI="${POURQUOI:-priorité temps réel non obtenue}"
if [ -n "$POURQUOI" ]; then
  echo "NON MESURABLE : $POURQUOI"
  [ "$CODE" = 0 ] || [ "$CODE" = 3 ] || echo "  La commande a aussi échoué (code $CODE) : lire sa sortie, ce peut être un vrai défaut."
  exit 3
fi
exit "$CODE"
