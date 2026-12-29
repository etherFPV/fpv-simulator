#!/usr/bin/env bash
# Essais de scripts/verifier.sh et de scripts/productivite.sh, avec un faux cargo, dans un faux dépôt :
# le nom des essais ratés est noté, et ceux qui reviennent sont montrés.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
E="$(mktemp -d)"
trap 'rm -rf "$E"' EXIT
rate() { echo "ÉCHEC : $1" >&2; cat "$E/dit.txt" "$CSV" >&2 || true; exit 1; }
D="$E/depot"
CSV="$D/travail/echecs.csv"
mkdir -p "$D/scripts" "$D/rust" "$D/Plugins/X/Source" "$D/Source" "$E/bin"
cp "$RACINE"/scripts/{verifier,productivite,charge}.sh "$D/scripts/"
printf '#!/bin/sh\n' >"$D/scripts/essai-c.sh"
: | tee "$D/scripts/essai-decors.py" >"$D/scripts/textes-vol.py"
# Vols factices : lents, pour voir si le contrôle les attend. Mesures factices : réussies.
printf '#!/bin/sh\n[ "$1" = vol ] || exit 0\nsleep 1; echo api-c >>"%s/finis"; exit "$(cat "%s/api-c" 2>/dev/null || echo 0)"\n' "$E" "$E" >"$D/scripts/essai-c.sh"
printf '#!/bin/sh\nsleep 1; echo vols >>"%s/finis"; exit "$(cat "%s/vols" 2>/dev/null || echo 0)"\n' "$E" "$E" >"$D/scripts/vols.sh"
printf '#!/bin/sh\n' | tee "$D/scripts/mesurer.sh" >"$D/scripts/isoler.sh"
mkdir -p "$D/external/betaflight/obj/main"
: >"$D/external/betaflight/obj/main/betaflight_SITL.elf"
touch "$D/rust/a" "$D/Plugins/X/Source/a" "$D/Source/a"
printf 'travail/\n' >"$D/.gitignore"
printf '#!/bin/sh\n[ "$1" != nextest ] || . "%s/nextest"\n' "$E" >"$E/bin/cargo"
printf '#!/bin/sh\n' >"$E/bin/cargo-nextest"
chmod +x "$D"/scripts/*.sh "$D/external/betaflight/obj/main/betaflight_SITL.elf" "$E"/bin/*
git -C "$D" init -q
git -C "$D" add .
git -C "$D" -c user.name=essai -c user.email=essai@example.org -c commit.gpgsign=false commit -qm essai
export PATH="$E/bin:$PATH"
controle() { echo "$1" >"$E/nextest"; "$D/scripts/verifier.sh" ${2:-} >"$E/dit.txt" 2>&1; }

controle 'echo "     Summary [ 1s] 2 tests run: 2 passed"' || rate "contrôle réussi refusé"
[ ! -e "$CSV" ] || rate "réussite notée comme un échec"
rm "$D/travail/rust-reussi.txt" # les essais suivants ne changent aucun fichier
# Comme nextest : chaque raté est dit deux fois, sur la sortie d'erreur.
RATES='for i in 1 2; do echo "        FAIL [   0.106s] ( 41/170) crate-a mod::un"; echo "     TIMEOUT [  15.001s] (4/170) crate-b::fichier deux"; done >&2; exit 100'
controle "$RATES" && rate "essai raté accepté"
[ "$(cut -d, -f4 "$CSV" | tr '\n' '|')" = "essai|crate-a mod::un|crate-b::fichier deux|" ] || rate "noms"
grep -q 'FAIL.*mod::un' "$E/dit.txt" || rate "sortie des essais cachée"
tail -1 "$CSV" | grep -qE "^20[^,]+,$(git -C "$D" rev-parse --short=9 HEAD),[0-9.]+,crate-b" || rate "date, commit ou charge"
controle 'echo "error: could not compile"; exit 101' && rate "compilation ratée acceptée"
tail -1 "$CSV" | grep -q 'aucun nom' || rate "échec sans nom non noté"
"$D/scripts/productivite.sh" | grep REVIENT && rate "un seul échec ne revient pas"
controle 'echo "        FAIL [   0.1s] (1/2) crate-a mod::un"; exit 100' && rate "essai raté accepté"
[ "$("$D/scripts/productivite.sh" | grep -c 'REVIENT 2 fois : crate-a mod::un ')" = 1 ] || rate "retour non montré"
[ "$("$D/scripts/productivite.sh" | grep -c REVIENT)" = 1 ] || rate "retour montré à tort"

# Seuls le C++ du jeu ou des documents changent après une réussite : Rust n'est pas refait. Autre fichier, ou aucune réussite : il l'est.
RATE='exit 100'
controle "$RATE" && rate "échec oublié : Rust doit être refait"
controle true || rate "contrôle réussi refusé"
echo // | tee "$D/Source/a" >"$D/Plugins/X/Source/a"
controle "$RATE" || rate "seul le C++ a changé : Rust refait"
echo 'UE_CLOG(Lire(), LogDroneSim, Display, TEXT("a"));' >"$D/Source/a"
controle "$RATE" && rate "C++ non contrôlé"
: >"$D/Source/a"
: >"$D/Plugins/X/Source/a"
# Documents : les textes ne comptent pas, les fiches lues par un essai comptent.
mkdir -p "$D/docs/superpowers/plans" "$D/docs/formation-a2"
echo x | tee "$D/docs/decisions.md" >"$D/docs/superpowers/plans/a.md"
controle "$RATE" || rate "seul un document a changé : Rust refait"
echo x >"$D/docs/formation-a2/fiche.toml"
controle "$RATE" && rate "fiche lue par un essai Rust non contrôlée"
rm -r "$D/docs"
echo x >"$D/rust/nouveau"
controle "$RATE" && rate "fichier Rust nouveau non contrôlé"
PREUVES="$D/.git/controles.txt"
rm -f "$PREUVES"
controle true || rate "contrôle réussi refusé"
[ ! -e "$PREUVES" ] || rate "commit prouvé malgré un fichier oublié"
rm "$D/rust/nouveau"
controle true || rate "contrôle réussi refusé"
# Complet : les trois séries sont attendues, et chacune fait échouer.
controle true complet || rate "contrôle complet réussi refusé"
grep -q ' complet ok$' "$PREUVES" || rate "preuve absente"
for serie in sitl api-c vols; do
  rm -f "$E"/{finis,api-c,vols}
  commande=true
  if [ "$serie" = sitl ]; then commande='case "$*" in *"not binary_id"*) exit 100 ;; esac'; else echo 1 >"$E/$serie"; fi
  controle "$commande" complet && rate "échec accepté : $serie"
  [ "$(sort "$E/finis" | tr '\n' ' ')" = "api-c vols " ] || rate "vols laissés en route : $serie"
done
echo OK
