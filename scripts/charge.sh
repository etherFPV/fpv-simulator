# Charge due aux autres programmes. À lire avec « source », depuis mesurer.sh et verifier.sh.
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
