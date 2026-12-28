#!/usr/bin/env bash
# Prépare ce qui accompagne le jeu empaqueté, sans Unreal : simulateur, Betaflight, sources et licences.
# Usage : scripts/composants.sh          remplit travail/composants, après contrôle des fichiers
#         scripts/composants.sh essai    en plus, suit la recette du LISEZMOI et vole avec les fichiers
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
RACINE="$PWD"
if ! command -v cargo-about >/dev/null || ! command -v cargo-zigbuild >/dev/null; then
  [ -z "${COMPOSANTS_NIX:-}" ] || { echo "cargo-about ou cargo-zigbuild absent, même dans nix-shell" >&2; exit 1; }
  export COMPOSANTS_NIX=1
  exec nix-shell --run "scripts/composants.sh ${1:-}"
fi
echec() { echo "ÉCHEC : $1" >&2; exit 1; }
# Rempli à part, puis renommé : un échec laisse les composants précédents intacts.
S="$RACINE/travail/composants.partiel"
CARGO="${CARGO_HOME:-$HOME/.cargo}"
BF="$RACINE/external/betaflight"
# Version de la glibc exigée par Unreal 5.9 [Mesuré] : le reste du jeu n'en demande pas une plus récente.
GLIBC=2.28
CIBLE=x86_64-unknown-linux-gnu
scripts/build-betaflight.sh
COMMIT="$(git -C "$BF" rev-parse HEAD)"
ETIQUETTE="$(git -C "$BF" describe --tags --exact-match)"
NOM="betaflight-$ETIQUETTE"
ARCHIVE="$NOM-sources.tar.gz"
rm -rf "$S"
mkdir -p "$S/Simulateur" "$S/Betaflight" "$S/LICENCES" "$S/$NOM/glibc"

# Simulateur, sans nom de compte ni dossier de cette machine. Dossier de compilation à part : ces
# options feraient tout recompiler dans le dossier habituel. Séparateur \x1f : un chemin peut avoir des espaces.
(cd rust && CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$CARGO=/cargo"$'\x1f'"--remap-path-prefix=$RACINE=/jeu" \
  CARGO_PROFILE_RELEASE_STRIP=debuginfo CARGO_TARGET_DIR="$RACINE/travail/composants-rust" \
  cargo zigbuild -q --release --locked -p drone-cabi -p drone-pilot -p drone-headless --target "$CIBLE.$GLIBC")
# `drone-pilot` : le programme des adversaires, un par drone. `drone-headless` : le vol automatique de l'atelier.
cp "travail/composants-rust/$CIBLE/release/"{libdrone_cabi.so,drone-pilot,drone-headless} "$S/Simulateur/"

# Sources exactes de Betaflight, par `git archive` : ni fichier compilé, ni journal git, qui contient un nom.
git -C "$BF" archive "$COMMIT" | tar -x -C "$S/$NOM"
modules="$(git -C "$BF" submodule status)"
grep -q ' src/config ' <<<"$modules" || echec "Betaflight : liste des sous-modules illisible"
while read -r etat module _; do
  case "$etat" in -*) continue ;; [!0-9a-f]*) echec "Betaflight : sous-module $module modifié" ;; esac
  mkdir -p "$S/$NOM/$module"
  git -C "$BF/$module" archive "$etat" | tar -x -C "$S/$NOM/$module"
  # Repère lu par le Makefile : sans lui, il télécharge le sous-module.
  : >"$S/$NOM/$module/.git"
done <<<"$modules"
cp empaquetage/betaflight.nix "$S/$NOM/shell.nix"
sed "s|@REVISION@|${COMMIT:0:9}|; s|@CORRECTIF@|${ETIQUETTE##*.}|" empaquetage/betaflight.sh >"$S/$NOM/build-betaflight.sh"
chmod +x "$S/$NOM/build-betaflight.sh"
# shellcheck disable=SC2016
glibc="$(nix-shell --pure empaquetage/betaflight.nix --run 'printf "%s\n" $GLIBC_SOURCES')"
while read -r f; do cp --no-preserve=mode "$f" "$S/$NOM/glibc/$(basename "$f" | sed -E 's/^[a-z0-9]{32}-//')"; done <<<"$glibc"
GLIBC_BF="$(basename "$S/$NOM"/glibc/glibc-*.tar.xz .tar.xz)"
sed "s|@ETIQUETTE@|$ETIQUETTE|g; s|@COMMIT@|$COMMIT|g; s|@ARCHIVE@|$ARCHIVE|g; s|@GLIBC@|${GLIBC_BF#glibc-}|g" \
  empaquetage/BETAFLIGHT.txt >"$S/Betaflight/LISEZMOI.txt"
cp "$BF/LICENSE" "$S/Betaflight/"
cp "$S/Betaflight/LISEZMOI.txt" "$S/$NOM/"
tar -C "$S" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$(git -C "$BF" log -1 --format=%ct)" -czf "$S/$ARCHIVE" "$NOM"
# Le programme livré est compilé à partir de ces sources, par le script livré avec elles.
"$S/$NOM/build-betaflight.sh" >"$S/make.txt" 2>&1 || { tail -5 "$S/make.txt" >&2; echec "compilation de Betaflight"; }
cp "$S/$NOM/obj/main/betaflight_SITL.elf" "$S/Betaflight/"
rm -rf "${S:?}/$NOM" "$S/make.txt"

# Licences. Chaque fichier manquant arrête le script.
cp LICENSE NOTICE empaquetage/TIERS.txt "$S/LICENCES/"
cp Plugins/DroneUi/Resources/Polices/OFL.txt "$S/LICENCES/OFL-B612.txt"
cp empaquetage/EZ-TREE.txt "$S/LICENCES/EZ-TREE.txt"
cp "$(cd rust && rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$S/LICENCES/RUST-STD.html"
# Liée dans la bibliothèque par zig.
cp --no-preserve=mode "$(dirname "$(readlink -f "$(command -v zig)")")/../lib/zig/libunwind/LICENSE.TXT" "$S/LICENCES/LIBUNWIND.txt"
for f in COPYING.LESSERv2 LICENSES; do
  tar -xOf "$S/$ARCHIVE" "$NOM/glibc/$GLIBC_BF.tar.xz" | tar -xJO "$GLIBC_BF/$f" >"$S/LICENCES/GLIBC-$f"
done
(cd rust && cargo about generate --workspace --locked --fail -c "$RACINE/empaquetage/about.toml" "$RACINE/empaquetage/about.hbs" -o "$S/LICENCES/RUST.txt")

# Contrôle des licences : chaque bibliothèque liée est citée, aucun modèle n'est resté à remplir.
# `[yyyy] [name of copyright owner]` n'est pas cherché : c'est le mode d'emploi, dans le texte officiel d'Apache.
# Même raison pour le texte officiel de la LGPL, seul fichier écarté.
crates="$(cd rust && cargo tree -p drone-cabi -p drone-pilot -p drone-headless -e normal --prefix none --locked --target "$CIBLE" | awk '!/\(proc-macro\)|\(\// { print $1, $2 }' | sort -u)"
grep -q '^blake3 ' <<<"$crates" || echec "liste des bibliothèques Rust illisible"
while read -r nom version; do
  grep -qF "  $nom ${version#v} " "$S/LICENCES/RUST.txt" || echec "licence absente : $nom $version"
done <<<"$crates"
for f in "$S"/LICENCES/[!T]*; do
  [ -s "$f" ] || echec "licence vide : $(basename "$f")"
  grep -qwF "$(basename "$f")" empaquetage/TIERS.txt || echec "TIERS.txt ne cite pas $(basename "$f")"
done
! grep -rniE --exclude=GLIBC-COPYING.LESSERv2 '(<|&lt;|\[)(year|owner|copyright holders?|name of author|fullname|organization)(>|&gt;|\])' "$S/LICENCES" ||
  echec "licence avec un champ à remplir"

# Contrôle des fuites, en ASCII et en UTF-16. Archive et sections compressées sont ouvertes avant.
# Les programmes sont lus aussi tels quels : `objcopy` retire ce qui suit la fin du fichier ELF.
V="$S/verif"
mkdir -p "$V/ouverts"
cp -r "$S/Simulateur" "$S/Betaflight" "$S/LICENCES" "$V/"
for f in libdrone_cabi.so drone-pilot drone-headless; do objcopy --decompress-debug-sections "$V/Simulateur/$f" "$V/ouverts/$f"; done
objcopy --decompress-debug-sections "$V/Betaflight/betaflight_SITL.elf" "$V/ouverts/betaflight_SITL.elf"
mkdir "$V/sources"
tar -xf "$S/$ARCHIVE" -C "$V/sources"
tar -xf "$V/sources/$NOM/glibc/$GLIBC_BF.tar.xz" -C "$V/sources"
noms=("$RACINE" "$(id -un)" "$(uname -n)")
# Le nom de git est celui, public, de l'organisation : il figure dans NOTICE. Son adresse, non.
adresse="$(git config user.email || true)"
[ -z "$adresse" ] || noms+=("$adresse")
chercher() { # DOSSIER TEXTE... : échoue si un texte s'y trouve
  local dossier="$1" codage n motifs=()
  shift
  for n in "$@"; do motifs+=(-e "$n"); done
  for codage in s l; do
    # Dans un fichier : un échec de `strings` doit arrêter, et ne pas passer pour une absence.
    (cd "$dossier" && find . -type f -print0 | xargs -0 strings -a -f -e "$codage") >"$S/textes.txt" || echec "strings n'a pas lu $dossier"
    [ "$codage" = l ] || [ -s "$S/textes.txt" ] || echec "aucun texte lu dans $dossier"
    ! grep -F "${motifs[@]}" "$S/textes.txt" | cut -d: -f1 | sort | uniq -c | grep . >&2 || echec "nom ou chemin de la machine dans $dossier"
  done
}
chercher "$V" "${noms[@]}"
rm -rf "$V/sources"
chercher "$V" /home/ /nix/store
rm -rf "$V" "$S/textes.txt"

# Autres Linux.
demande="$(readelf --dyn-syms -W "$S"/Simulateur/{libdrone_cabi.so,drone-pilot,drone-headless} | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)"
[ "$(printf '%s\n' "$demande" "GLIBC_$GLIBC" | sort -V | tail -1)" = "GLIBC_$GLIBC" ] || echec "le simulateur demande $demande"
entetes="$(readelf -lW "$S/Betaflight/betaflight_SITL.elf")"
! grep -q INTERP <<<"$entetes" || echec "Betaflight n'est pas statique"

if [ "${1:-}" = essai ]; then
  # La recette du LISEZMOI, à la lettre, dans un dossier vide et sans réseau.
  mkdir "$S/essai"
  cp "$S/$ARCHIVE" "$S/essai/"
  recette="$(sed -n '/^Recompiler/,/^Résultat/s/^  //p' "$S/Betaflight/LISEZMOI.txt")"
  (cd "$S/essai" && env -i HOME="$HOME" PATH="$PATH" "$RACINE/scripts/isoler.sh" bash -euc "$recette") >"$S/make.txt" 2>&1 ||
    { tail -5 "$S/make.txt" >&2; echec "recette du LISEZMOI"; }
  cmp "$S/essai/$NOM/obj/main/betaflight_SITL.elf" "$S/Betaflight/betaflight_SITL.elf" ||
    echec "les sources fournies ne redonnent pas le Betaflight livré"
  rm -rf "$S/essai" "$S/make.txt"
  # Les fichiers livrés eux-mêmes volent, avec les bibliothèques système de steam-run.
  # TMPDIR : steam-run ne partage pas /tmp.
  TMPDIR="${XDG_CACHE_HOME:-$HOME/.cache}" DRONE_LIB="$S/Simulateur/libdrone_cabi.so" DRONE_PILOTE="$S/Simulateur/drone-pilot" DRONE_ELF="$S/Betaflight/betaflight_SITL.elf" DRONE_LANCEUR=steam-run \
    timeout 300 scripts/essai-c.sh vol || echec "vol avec les fichiers livrés"
  # Atelier : vol automatique avec ces mêmes fichiers, lancé hors du dépôt.
  (cd rust && cargo build -q --release -p hangar-cli)
  HANGAR="${CARGO_TARGET_DIR:-$RACINE/rust/target}/release/drone-hangar"
  ATELIER="$(mktemp -d -p "${XDG_CACHE_HOME:-$HOME/.cache}")"
  trap 'rm -rf "$ATELIER"' EXIT
  "$HANGAR" create essai --from generic-5in --workspace "$ATELIER" >/dev/null
  (cd "$ATELIER" && timeout 240 steam-run "$HANGAR" validate essai --workspace "$ATELIER" \
    --headless "$S/Simulateur/drone-headless" --betaflight "$S/Betaflight/betaflight_SITL.elf") >"$S/atelier.txt" 2>&1 ||
    { tail -20 "$S/atelier.txt" >&2; echec "vol automatique hors du dépôt"; }
  rm "$S/atelier.txt"
  echo "Composants : recette fidèle, vol réussi"
fi
rm -rf travail/composants
mv "$S" travail/composants
echo "Composants : aucun nom ni chemin de la machine, licences complètes, $demande"
du -sh travail/composants/*
