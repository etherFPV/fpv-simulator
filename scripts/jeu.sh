# À lire avec « source », depuis unreal.sh et ui.sh.
# controler_sortie CODE JOURNAL DELAI : refuse un jeu figé, planté ou sorti en erreur.
controler_sortie() {
  case "$1" in
    0) ! grep -aqE 'Fatal error|Critical error|CommonUnixCrashHandler' "$2" || { echo "ÉCHEC : le jeu a planté, voir $2" >&2; return 1; } ;;
    124 | 137) echo "ÉCHEC : jeu figé, arrêté après $3 s, voir $2" >&2; return 1 ;;
    *) echo "ÉCHEC : le jeu est sorti avec le code $1, voir $2" >&2; return 1 ;;
  esac
}
