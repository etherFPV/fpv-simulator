#!/usr/bin/env bash
# Mesure de temps : lance une commande seule et note l'état de la machine.
# Usage : scripts/mesurer.sh <commande...>
# Code 3 : NON MESURABLE, quel que soit le résultat affiché. Ce n'est pas une réussite.
# Une machine déjà occupée est refusée en 2 s, sans lancer la commande.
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
# Cœurs pris par d'autres programmes entre deux comptes.
autres() { echo "$1 $2" | awk '{ printf "%.1f", (($4 - $1) - ($5 - $2)) * 1e7 / ($6 - $3) }'; }
trop() { awk "BEGIN { exit !($1 > $LIMITE) }"; }
# Verrou commun à toutes les copies de travail ; verifier.sh le tient déjà pour ses mesures.
if [ -z "${VERROU_TENU:-}" ]; then
  exec 9>"$(git rev-parse --git-common-dir)/mesure.verrou"
  flock -w 300 -x 9 || { echo "NON MESURABLE : d'autres contrôles tournent depuis 5 min"; exit 3; }
fi
AVANT="$(compter)"
sleep 2
AUTRES="$(autres "$AVANT" "$(compter)")"
if trop "$AUTRES"; then
  echo "NON MESURABLE : machine déjà occupée ($AUTRES cœurs), commande non lancée"
  exit 3
fi
AVANT="$(compter)"
CODE=0
"$@" 9>&- || CODE=$?
AUTRES="$(autres "$AVANT" "$(compter)")"
echo "  machine : $AUTRES cœurs pris par d'autres programmes sur $(nproc), charge $(cut -d' ' -f1 /proc/loadavg)"
POURQUOI=
chrt -f 10 true 2>/dev/null || POURQUOI="priorité temps réel refusée par le système"
trop "$AUTRES" && POURQUOI="machine occupée par d'autres programmes"
[ "$CODE" != 3 ] || POURQUOI="${POURQUOI:-priorité temps réel non obtenue}"
if [ -n "$POURQUOI" ]; then
  echo "NON MESURABLE : $POURQUOI"
  [ "$CODE" = 0 ] || [ "$CODE" = 3 ] || echo "  La commande a aussi échoué (code $CODE) : lire sa sortie, ce peut être un vrai défaut."
  exit 3
fi
exit "$CODE"
