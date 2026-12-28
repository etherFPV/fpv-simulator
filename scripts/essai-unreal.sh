#!/usr/bin/env bash
# Essais de scripts/unreal.sh et de scripts/ui.sh avec un faux jeu : un jeu planté, figé ou sorti en erreur, un essai raté,
# absent ou coupé sont refusés. Environ 20 s, sans Unreal ni son verrou.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Pas dans /tmp : steam-run y met le sien.
mkdir -p "$RACINE/travail"
E="$(mktemp -d -p "$RACINE/travail")"
trap 'rm -rf "$E"' EXIT
mkdir -p "$E/depot/travail" "$E/moteur/Engine/Binaries/Linux"
cp -r "$RACINE/scripts" "$RACINE/Plugins" "$E/depot/"
[ ! -d "$RACINE/.nix" ] || cp -a "$RACINE/.nix" "$E/depot/"
cat >"$E/moteur/Engine/Binaries/Linux/UnrealEditor" <<'JEU'
#!/usr/bin/env bash
# Faux jeu. PANNE : ce qui va mal. Les noms des essais viennent du C++, comme le contrôle.
E="$(dirname "$0")/../../../.."
case "$*" in
  *RunTests*)
    case "$*" in *'RunTests DroneUi.'*) P=DroneUi ;; *) P=DroneSim ;; esac
    for t in $(grep -rhoE "\"$P\.[A-Za-z.]+\"" "$E/depot/Plugins/$P/Source" | tr -d '"'); do
      R=Success
      case "$PANNE:$t" in absent:*.Mondes) continue ;; rate:*.Mondes) R=Fail ;; esac
      echo "Test Completed. Result={$R} Name={${t##*.}} Path={$t}"
    done
    # Un essai raté que le C++ ne nomme pas.
    [ "$PANNE" != autre ] || echo 'Test Completed. Result={Fail} Name={X} Path={DroneSim.X}'
    [ "$PANNE" = coupe ] || echo '**** TEST COMPLETE. EXIT CODE: 0 ****'
    case "$PANNE" in essais-figes) sleep 60 ;; essais-plantent) echo 'Fatal error!' ;; essais-code) exit 139 ;; esac
    exit ;;
esac
# Leçon en anglais : la plus lente. La française, sans bilan, échoue tout de suite.
case "$PANNE:$*" in attente:*-DroneAnglais*) sleep 2; touch "$E/fini" ;; esac
for a; do case "$a" in -DroneCapture=*) echo image >"${a#*=}" ;; esac; done
printf '%s\n' 'DRONESIM_DEMO t=0 hauteur=0.00' 'LogDroneSim: Portique 1' DRONESIM_MUR 'DRONESIM_CHOC ecart_cm=0.1' \
  'DRONESIM_DEGAT piece=0' 'DRONESIM_SON secondes=12 crete=0.5'
case "$PANNE" in plante) echo 'Fatal error!' ;; code) exit 1 ;; fige) sleep 60 ;; esac
JEU
chmod +x "$E/moteur/Engine/Binaries/Linux/UnrealEditor"
essai() { PANNE="$1" DELAI=3 UNREAL_SEUL=1 UE_ROOT="$E/moteur" timeout 40 "$E/depot/scripts/$SCRIPT.sh" "${2:-essai}" >"$E/dit.txt" 2>&1; }
rate() { echo "ÉCHEC : $1" >&2; cat "$E/dit.txt" >&2; exit 1; }
for SCRIPT in unreal ui; do essai rien || rate "bon essai refusé : $SCRIPT"; done
while IFS='|' read -r panne dit scripts; do
  for SCRIPT in ${scripts:-unreal ui}; do
    essai "$panne" && rate "accepté par $SCRIPT.sh : $panne"
    grep -q "$dit" "$E/dit.txt" || rate "« $dit » attendu de $SCRIPT.sh : $panne"
  done
done <<'FIN'
plante|a planté|unreal
code|sorti avec le code 1|unreal
fige|figé, arrêté après 3 s|unreal
essais-plantent|a planté
essais-code|sorti avec le code 139
essais-figes|figé, arrêté après 3 s
absent|essai .*Mondes
rate|essai .*Mondes
autre|ÉCHEC
coupe|ÉCHEC
FIN
SCRIPT=unreal
mkdir -p "$E/depot/extensions/etherfpv.base/data"
cp -r "$RACINE/extensions/etherfpv.base/data/lessons" "$E/depot/extensions/etherfpv.base/data/"
essai attente essai-lecon && rate "leçon sans bilan acceptée"
[ -e "$E/fini" ] || rate "un vol continue après l'échec d'un autre"
echo OK
