#!/usr/bin/env bash
# Essais de scripts/unreal.sh avec un faux jeu : un jeu planté, figé ou sorti en erreur, un essai raté,
# absent ou coupé sont refusés. Environ 10 s, sans Unreal ni son verrou.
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
    for t in $(grep -rhoE '"DroneSim\.[A-Za-z.]+"' "$E/depot/Plugins/DroneSim/Source" | tr -d '"'); do
      R=Success
      case "$PANNE:$t" in absent:DroneSim.Mondes) continue ;; rate:DroneSim.Mondes) R=Fail ;; esac
      echo "Test Completed. Result={$R} Name={${t##*.}} Path={$t}"
    done
    # Un essai raté que le C++ ne nomme pas.
    [ "$PANNE" != autre ] || echo 'Test Completed. Result={Fail} Name={X} Path={DroneSim.X}'
    [ "$PANNE" = coupe ] || echo '**** TEST COMPLETE. EXIT CODE: 0 ****'
    [ "$PANNE" != essais-figes ] || sleep 60
    exit ;;
esac
for a; do case "$a" in -DroneCapture=*) echo image >"${a#*=}" ;; esac; done
printf '%s\n' 'DRONESIM_DEMO t=0 hauteur=0.00' 'LogDroneSim: Portique 1' DRONESIM_MUR 'DRONESIM_CHOC ecart_cm=0.1' \
  'DRONESIM_DEGAT piece=0' 'DRONESIM_SON secondes=12 crete=0.5'
case "$PANNE" in plante) echo 'Fatal error!' ;; code) exit 1 ;; fige) sleep 60 ;; esac
JEU
chmod +x "$E/moteur/Engine/Binaries/Linux/UnrealEditor"
essai() { PANNE="$1" DELAI=3 UNREAL_SEUL=1 UE_ROOT="$E/moteur" timeout 40 "$E/depot/scripts/unreal.sh" essai >"$E/dit.txt" 2>&1; }
rate() { echo "ÉCHEC : $1" >&2; cat "$E/dit.txt" >&2; exit 1; }
essai rien || rate "bon essai refusé"
while IFS='|' read -r panne dit; do
  essai "$panne" && rate "accepté : $panne"
  grep -q "$dit" "$E/dit.txt" || rate "« $dit » attendu : $panne"
done <<'FIN'
plante|a planté
code|sorti avec le code 1
fige|figé, arrêté après 3 s
essais-figes|figé, arrêté après 3 s
absent|essai DroneSim.Mondes
rate|essai DroneSim.Mondes
autre|essai raté ou série coupée
coupe|essai raté ou série coupée
FIN
echo OK
