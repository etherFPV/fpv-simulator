#!/usr/bin/env bash
# Essais de scripts/empaqueter.sh et d'empaquetage/jouer.sh, avec un faux moteur, dans un faux dépôt
# qui a son propre verrou : échec muet, arrêt, script tué net, lancement par un lien.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
unset UNREAL_SEUL
mkdir -p "$RACINE/travail"
E="$(mktemp -d -p "$RACINE/travail" faux-depot.XXXXXX)"
UAT="$E/moteur/Engine/Build/BatchFiles/RunUAT.sh"
D="$E/depot"
VERROU="$D/.git/unreal.verrou"
BAT="$D/travail/paquet/projet/battement"
# Les lanceurs de cet essai, reconnus à leur dossier de travail. Leur `unshare` tué, tout le reste l'est.
lanceurs() { for p in $(pgrep -f "$1" || true); do [ "$(readlink "/proc/$p/cwd")" != "$D" ] || echo "$p"; done; }
fini() {
  # shellcheck disable=SC2046
  kill -KILL $(lanceurs 'scripts/empaqueter\.sh') $(lanceurs '^unshare -rmnp') 2>/dev/null || true
  rm -rf "$E"
}
trap fini EXIT
rate() { echo "ÉCHEC : $1" >&2; [ ! -e "$E/dit.txt" ] || tail -20 "$E/dit.txt" >&2; exit 1; }
# attendre SECONDES COMMANDE... : rend la main dès que la commande réussit.
attendre() {
  local fin=$((SECONDS + $1))
  shift
  until "$@"; do [ "$SECONDS" -lt "$fin" ] || return 1; read -rt 0.1 <> <(:) || true; done
}
libre() { flock -n "$VERROU" true; }

mkdir -p "$D/scripts" "$D/.nix" "$D/Plugins" "$(dirname "$UAT")" "$E/decors"
cp -r "$RACINE/Plugins/DroneSim" "$D/Plugins/"
mkdir "$E/decors/Manga"
echo a >"$E/decors/MI_NonRelie.uasset"
# Un faux fichier par décor que le code nomme : la liste suit le code.
while manque="$(python3 "$RACINE/scripts/decors-du-jeu.py" "$E/decors" 2>&1 >"$E/liste.txt" | sed -n 's/^décor absent : \([^,]*\),.*/\1/p')"; [ -n "$manque" ]; do echo a >"$E/decors/$manque.uasset"; done
[ "$(wc -l <"$E/liste.txt")" -ge 7 ] || rate "liste des décors"
# Un nom que decors.py ne fabrique pas rendrait le jeu impossible à empaqueter.
while read -r nom; do
  nom="${nom##*/}"
  grep -qw -e "$(sed -E 's/^(MI_|M_(Ciel)?|SM_((Arbre|Ombre|Lisiere)_)?)//' <<<"$nom")" "$RACINE/scripts/decors.py" || rate "décor jamais fabriqué : $nom"
done <"$E/liste.txt"
cp "$RACINE"/scripts/{empaqueter,moteur,controler-paquet}.sh "$RACINE"/scripts/{deplier,decors-du-jeu,decors}.py "$D/scripts/"
cp -r "$RACINE/empaquetage" "$D/"
[ ! -e "$RACINE/.nix/nss" ] || cp -P "$RACINE"/.nix/{nss,nspr} "$D/.nix/"
printf '#!/bin/sh\nmkdir -p travail/composants/Simulateur travail/composants/Betaflight\n' >"$D/scripts/composants.sh"
chmod +x "$D/scripts/composants.sh"
printf 'travail/\n.nix/\n' >"$D/.gitignore"
git -C "$D" init -q
git -C "$D" add .
git -C "$D" -c user.name=essai -c user.email=essai@example.org -c commit.gpgsign=false commit -qm essai
moteur() { printf '#!/usr/bin/env bash\n%s\n' "$1" >"$UAT"; chmod +x "$UAT"; }
export UE_ROOT="$E/moteur" DECORS="$E/decors"
lancer() { (cd "$D" && scripts/empaqueter.sh) >"$E/dit.txt" 2>&1; }

moteur 'echo "options : $*"; echo rien de reconnu; exit 7'
code=0
lancer || code=$?
[ "$code" = 1 ] && grep -q 'rien de reconnu' "$E/dit.txt" && grep -q 'ÉCHEC : empaquetage (code 7)' "$E/dit.txt" || rate "échec muet, code $code"
J="$D/travail/paquet/journal.txt"
grep -q 'PACKAGE=[^ ]*SM_FutRouge' "$J" && ! grep -q NonRelie "$J" || rate "choix des décors"
mv "$E/decors/MI_Sol.uasset" "$E/garde"
lancer && rate "décor absent accepté"
grep -q 'décor absent : MI_Sol' "$E/dit.txt" || rate "décor absent non dit"
mv "$E/garde" "$E/decors/MI_Sol.uasset"
moteur 'for i in $(seq 50); do echo "ligne $i"; done; echo "x error: cause"; exit 7'
lancer && rate "échec accepté"
grep -q 'x error: cause' "$E/dit.txt" && ! grep -q 'ligne 50' "$E/dit.txt" || rate "ligne d'erreur non montrée"

# Un faux Unreal qui ignore TERM et laisse un descendant détaché ; chacun bat tant qu'il vit.
VIF='trap "" TERM; bat() { while :; do echo "$1" >>/mnt/jeu/battement; sleep 0.1; done; }; export -f bat; setsid bash -c "bat detache" & bat direct'
muet() { local avant; avant="$(stat -c %s "$BAT")"; ! attendre 1 grandi "$avant"; }
grandi() { [ "$(stat -c %s "$BAT")" -gt "$1" ]; }
deux() { grep -qs detache "$BAT" && grep -qs direct "$BAT"; }
demarrer() {
  rm -f "$BAT"
  moteur "$VIF"
  (cd "$D" && exec scripts/empaqueter.sh) >"$E/dit.txt" 2>&1 &
  pid=$!
  attendre 60 deux || rate "le faux moteur ne part pas"
  ! libre || rate "verrou non tenu"
}
demarrer
kill -TERM "$pid"
code=0
wait "$pid" || code=$?
[ "$code" = 143 ] || rate "arrêt, code $code"
libre || rate "verrou encore tenu après l'arrêt"
muet || rate "un descendant vit encore après l'arrêt"

# Tué net : rien ne peut être nettoyé, mais le verrou reste tenu tant qu'Unreal vit.
demarrer
kill -KILL "$pid"
wait "$pid" 2>/dev/null || true
! libre || rate "verrou rendu alors qu'Unreal vit"
orphelin="$(lanceurs 'scripts/moteur\.sh 5400')"
[ -n "$orphelin" ] || rate "lanceur orphelin introuvable"
kill -TERM "$orphelin"
attendre 30 libre || rate "verrou jamais rendu"
muet || rate "un descendant vit encore"

# Le jeu lancé par un lien.
B="$E/jeu/DroneSimul/Binaries/Linux/DroneSimul-Linux-Shipping"
mkdir -p "$(dirname "$B")"
printf '#!/bin/sh\necho lancé "$@"\n' >"$B"
chmod +x "$B"
cp "$RACINE/empaquetage/jouer.sh" "$E/jeu/"
ln -s jeu/jouer.sh "$E/raccourci"
[ "$("$E/raccourci" -x 2>&1)" = "lancé DroneSimul -x" ] || rate "jouer.sh par un lien"
echo "Empaquetage : échec expliqué, arrêt complet, verrou tenu jusqu'à la fin, lancement par un lien"
