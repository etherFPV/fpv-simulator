#!/usr/bin/env bash
# Prépare ce qui accompagne le jeu empaqueté, sans Unreal : simulateur, Betaflight, sources et licences.
# Usage : scripts/composants.sh          remplit travail/composants
#         scripts/composants.sh essai    puis contrôle les fichiers, recompile les sources fournies et vole avec
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
RACINE="$PWD"
if ! command -v cargo-about >/dev/null || ! command -v patchelf >/dev/null; then
  [ -z "${COMPOSANTS_NIX:-}" ] || { echo "cargo-about ou patchelf absent, même dans nix-shell" >&2; exit 1; }
  export COMPOSANTS_NIX=1
  exec nix-shell --run "scripts/composants.sh ${1:-}"
fi
S="$RACINE/travail/composants"
CARGO="${CARGO_HOME:-$HOME/.cargo}"
BF="$RACINE/external/betaflight"
scripts/build-betaflight.sh
COMMIT="$(git -C "$BF" rev-parse HEAD)"
ETIQUETTE="$(git -C "$BF" describe --tags --exact-match)"
NOM="betaflight-$ETIQUETTE"
ARCHIVE="$NOM-sources.tar.gz"
# Hors de git, le Makefile de Betaflight ne sait pas lire sa version : elle est donnée.
COMMANDE="make TARGET=SITL REVISION=${COMMIT:0:9} FC_VERSION_PATCH_LEVEL=${ETIQUETTE##*.}"
# `patchelf` laisse l'ancien texte dans le fichier : il est recouvert, à longueur égale.
EFFACER='s{/nix/store/[^\0]*}{"X" x length $&}ge'
PATCHELF="patchelf --set-interpreter /lib64/ld-linux-x86-64.so.2 --remove-rpath betaflight_SITL.elf"
rm -rf "$S/Simulateur" "$S/Betaflight" "$S/LICENCES" "$S"/betaflight-* "$S/essai"
mkdir -p "$S/Simulateur" "$S/Betaflight" "$S/LICENCES"

# Simulateur, sans nom de compte ni dossier de cette machine. Dossier de compilation à part : ces
# options feraient tout recompiler dans le dossier habituel.
(cd rust && RUSTFLAGS="--remap-path-prefix=$CARGO=/cargo --remap-path-prefix=$RACINE=/jeu" \
  CARGO_PROFILE_RELEASE_STRIP=debuginfo CARGO_TARGET_DIR="$S/rust" cargo build -q --release --locked -p drone-cabi)
cp "$S/rust/release/libdrone_cabi.so" "$S/Simulateur/"
patchelf --remove-rpath "$S/Simulateur/libdrone_cabi.so"
perl -0777 -pi -e "$EFFACER" "$S/Simulateur/libdrone_cabi.so"

# Betaflight : programme, licence, explication.
cp "$BF/obj/main/betaflight_SITL.elf" "$BF/LICENSE" "$S/Betaflight/"
(cd "$S/Betaflight" && $PATCHELF && perl -0777 -pi -e "$EFFACER" betaflight_SITL.elf)
sed -e "s|@ETIQUETTE@|$ETIQUETTE|g; s|@COMMIT@|$COMMIT|g; s|@ARCHIVE@|$ARCHIVE|g; s|@COMMANDE@|$COMMANDE|g; s|@PATCHELF@|$PATCHELF|g" \
  -e "s|@OUTILS@|gcc $(gcc -dumpfullversion)|g" empaquetage/BETAFLIGHT.txt >"$S/Betaflight/LISEZMOI.txt"

# Sources exactes, par `git archive` : ni fichier compilé, ni journal git, qui contient un nom.
mkdir "$S/$NOM"
git -C "$BF" archive "$COMMIT" | tar -x -C "$S/$NOM"
while read -r etat module _; do
  case "$etat" in -*) continue ;; [!0-9a-f]*) echo "Betaflight : sous-module $module modifié" >&2; exit 1 ;; esac
  mkdir -p "$S/$NOM/$module"
  git -C "$BF/$module" archive "$etat" | tar -x -C "$S/$NOM/$module"
  # Repère lu par le Makefile : sans lui, il télécharge le sous-module.
  : >"$S/$NOM/$module/.git"
done < <(git -C "$BF" submodule status | sed 's/^ //')
cp scripts/build-betaflight.sh shell.nix "$S/Betaflight/LISEZMOI.txt" "$S/$NOM/"
tar -C "$S" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$(git -C "$BF" log -1 --format=%ct)" -czf "$S/$ARCHIVE" "$NOM"
rm -rf "${S:?}/$NOM"

# Licences. Chaque fichier manquant arrête le script.
cp LICENSE NOTICE empaquetage/TIERS.txt "$S/LICENCES/"
cp Plugins/DroneUi/Resources/Polices/OFL.txt "$S/LICENCES/OFL-B612.txt"
(cd rust/crates/drone-cabi && cargo about generate --locked --fail -c "$RACINE/empaquetage/about.toml" "$RACINE/empaquetage/about.hbs" -o "$S/LICENCES/RUST.txt")

if [ "${1:-}" = essai ]; then
  echec() { echo "ÉCHEC : $1" >&2; exit 1; }
  # Aucun chemin de cette machine, ni en ASCII ni en UTF-16.
  for f in Simulateur/libdrone_cabi.so Betaflight/betaflight_SITL.elf Betaflight/LISEZMOI.txt LICENCES/RUST.txt; do
    for codage in s l; do
      # Sans `grep -q` : il coupe `strings`, et l'échec du tube cacherait la trouvaille.
      n="$(strings -a -e "$codage" "$S/$f" | grep -cF -e /home/ -e /nix/store -e "$RACINE" -e "$(id -un)" || true)"
      [ "$n" = 0 ] || echec "$n chemins ou noms de la machine dans $f"
    done
  done
  # Chaque bibliothèque liée est citée.
  while read -r nom version; do
    grep -qF "  $nom ${version#v} " "$S/LICENCES/RUST.txt" || echec "licence absente : $nom $version"
  done < <(cd rust && cargo tree -p drone-cabi -e normal --prefix none --locked --target x86_64-unknown-linux-gnu | awk '!/\(proc-macro\)|\(\// { print $1, $2 }' | sort -u)
  # Sources fournies : compilées dans un dossier vide et sans réseau, elles redonnent le programme livré.
  mkdir "$S/essai"
  tar -xf "$S/$ARCHIVE" -C "$S/essai"
  (cd "$S/essai/$NOM" && "$RACINE/scripts/isoler.sh" $COMMANDE -j) >"$S/essai/make.txt" 2>&1 ||
    echec "sources de Betaflight, voir $S/essai/make.txt"
  (cd "$S/essai/$NOM/obj/main" && $PATCHELF && perl -0777 -pi -e "$EFFACER" betaflight_SITL.elf)
  cmp "$S/essai/$NOM/obj/main/betaflight_SITL.elf" "$S/Betaflight/betaflight_SITL.elf" ||
    echec "les sources fournies ne redonnent pas le Betaflight livré"
  # Les fichiers livrés eux-mêmes volent, avec les bibliothèques système de steam-run.
  # TMPDIR : steam-run ne partage pas /tmp.
  TMPDIR="${XDG_CACHE_HOME:-$HOME/.cache}" DRONE_LIB="$S/Simulateur/libdrone_cabi.so" DRONE_ELF="$S/Betaflight/betaflight_SITL.elf" DRONE_LANCEUR=steam-run \
    timeout 300 scripts/essai-c.sh vol || echec "vol avec les fichiers livrés"
  echo "Composants : aucun chemin de la machine, licences complètes, sources fidèles, vol réussi"
fi
du -sh "$S/Simulateur" "$S/Betaflight" "$S/LICENCES" "$S/$ARCHIVE"
