#!/usr/bin/env bash
# Rien de privé, rien de superflu et aucune licence absente dans le jeu empaqueté.
# Usage : scripts/controler-paquet.sh SORTIE PREPARE   SORTIE : jeu/ et l'archive de Betaflight ;
#                                                      PREPARE : contenu avant compression (Saved/Cooked/Linux)
#         scripts/controler-paquet.sh essai            faux paquet accepté, puis refusé une fois par règle
# Le message donne le fichier et la règle, jamais la valeur trouvée.
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export UE_ROOT="${UE_ROOT:-$HOME/UnrealEngine/5.9}"
# UnrealPak est un programme d'Unreal : même verrou que scripts/unreal.sh.
if [ -z "${UNREAL_SEUL:-}" ]; then
  UNREAL_SEUL=1 exec flock -o -w 1200 -E 3 \
    "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/unreal.verrou" "$0" "$@"
fi
LOCAL="${CONFIG_LOCALE:-$RACINE/Config}"
EXCEPTIONS="${EXCEPTIONS:-$RACINE/empaquetage/exceptions.txt}"
# UnrealPak écrit son journal dans le dossier du moteur : une couche en mémoire le reçoit, comme dans empaqueter.sh.
unrealpak() {
  local p
  mkdir -p "$RACINE/.nix"
  for p in nss nspr; do [ -e "$RACINE/.nix/$p" ] || nix build "nixpkgs#$p.out" --out-link "$RACINE/.nix/$p"; done
  UE_EXTRA_LIBS="$(realpath "$RACINE/.nix/nss")/lib:$(realpath "$RACINE/.nix/nspr")/lib" timeout -k 10 300 \
    unshare -rmn sh -c 'u=$1 g=$2; shift 2
      mount -t tmpfs tmpfs /mnt && mkdir /mnt/ecrits /mnt/travail &&
      mount -t overlay overlay -o "userxattr,lowerdir=$UE_ROOT,upperdir=/mnt/ecrits,workdir=/mnt/travail" "$UE_ROOT" &&
      exec unshare --map-user="$u" --map-group="$g" "$@"' _ "$(id -u)" "$(id -g)" \
    steam-run bash -c 'export LD_LIBRARY_PATH="$UE_EXTRA_LIBS:$LD_LIBRARY_PATH"; exec "$@"' _ "$UE_ROOT/Engine/Binaries/Linux/UnrealPak" "$@"
}
arret() { echo "CONTRÔLE IMPOSSIBLE : $1" >&2; exit 2; }
litteral() { sed 's/[][\.*^$+?(){}|]/\\&/g' <<<"$1"; }

# Dans un sous-programme : son dossier de travail est effacé quelle que soit la sortie.
controler() (
  local sortie prepare travail rate=0 n p f nom texte regle motif
  sortie="$(realpath "$1")"
  prepare="$(realpath "$2")"
  refus() { echo "REFUSÉ : $1 : $2" >&2; rate=1; }
  [ -d "$sortie/jeu" ] && [ -n "$(find "$prepare" -type f -print -quit)" ] || arret "dossier absent ou vide"
  travail="$(mktemp -d -p "$(dirname "$sortie")" controle.XXXXXX)"
  # shellcheck disable=SC2064
  trap "rm -rf '$travail'" EXIT

  # Présence : liste exacte du premier niveau, puis fichiers exigés.
  while read -r nom; do
    case "$nom" in jeu | betaflight-*-sources.tar.gz | jeu/DroneSimul | jeu/Engine | jeu/LICENCES | jeu/NOTICES.txt | jeu/jouer.sh) ;; *) refus "$nom" "inattendu au premier niveau" ;; esac
  done < <(cd "$sortie" && find . -mindepth 1 -maxdepth 1 -printf '%P\n' && find jeu -mindepth 1 -maxdepth 1)
  [ -n "$(find "$sortie" -maxdepth 1 -name 'betaflight-*-sources.tar.gz' -size +0)" ] || refus "archive des sources de Betaflight" "absente"
  for f in jouer.sh NOTICES.txt DroneSimul/Betaflight/{betaflight_SITL.elf,LICENSE,LISEZMOI.txt} DroneSimul/Simulateur/libdrone_cabi.so \
    DroneSimul/extensions/etherfpv.base/extension.toml \
    LICENCES/{LICENSE,NOTICE,TIERS.txt,OFL-B612.txt,RUST.txt,RUST-STD.html,LIBUNWIND.txt,GLIBC-COPYING.LESSERv2,GLIBC-LICENSES}; do
    [ -s "$sortie/jeu/$f" ] || refus "$f" "absent ou vide"
  done
  [ -n "$(find "$sortie/jeu/LICENCES/UNREAL" -type f -size +0 -print -quit 2>/dev/null)" ] || refus "LICENCES/UNREAL" "absent ou vide"
  for f in jouer.sh DroneSimul/Betaflight/betaflight_SITL.elf; do [ -x "$sortie/jeu/$f" ] || refus "$f" "non exécutable"; done

  # Un .pak compressé cache son texte. `-Extract` cherche « Paks\nom.pak » sous Linux : un lien porte ce nom.
  n=0
  while IFS= read -r -d '' p; do
    n=$((n + 1))
    mkdir -p "$travail/pak$n/Paks"
    for f in "${p%.pak}".*; do
      ln -s "$f" "$travail/pak$n/Paks/$(basename "$f")"
      ln -s "$f" "$travail/pak$n/Paks\\$(basename "$f")"
    done
    unrealpak -Extract "$travail/pak$n/Paks/$(basename "$p")" "$travail/lu/pak$n" >"$travail/extrait.txt" 2>&1 || arret "$(basename "$p") : extraction"
    unrealpak "$p" -List >"$travail/liste.txt" 2>&1 || arret "$(basename "$p") : liste"
    [ "$(grep -c ' offset: ' "$travail/liste.txt")" = "$(find "$travail/lu/pak$n" -type f 2>/dev/null | wc -l)" ] || arret "$(basename "$p") : extraction incomplète"
  done < <(find "$sortie/jeu" -name '*.pak' -print0)
  [ "$n" -gt 0 ] || arret "aucun .pak"
  ln -s "$sortie/jeu" "$travail/lu/jeu"
  ln -s "$prepare" "$travail/lu/prepare"

  # Fichiers interdits, où qu'ils soient. `Metadata` du contenu préparé : notes de travail d'Unreal, jamais livrées.
  while IFS= read -r f; do
    refus "$f" "fichier interdit"
  done < <(cd "$travail/lu" && find -L . -not -path "./prepare/*/Metadata/*" | grep -iE '/((Default)?Crypto\.(json|ini)|[^/]*\.(debug|sym|pdb)|Saved|Developers|Collections|theory-local|catalog-local|ModelContextProtocol[^/]*|[^/]*Toolset[^/]*)$' || true)

  # Textes interdits : « règle<TAB>motif ». Gardés en mémoire, jamais affichés ni écrits.
  local regles=() valeurs=0 adresse
  regles+=("dossier personnel	/(home|Users)/" "chemin de Nix	/nix/store/" "dossier du dépôt	$(litteral "$(cd "$(git -C "$RACINE" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)")")
  regles+=("nom du compte	$(litteral "$(id -un)")" "nom de la machine	$(litteral "$(uname -n)")")
  # Le nom de git est celui, public, de l'organisation. Son adresse, non.
  adresse="$(git -C "$RACINE" config user.email || true)"
  [ -z "$adresse" ] || regles+=("adresse de git	$(litteral "$adresse")")
  regles+=("jeton d'Unreal	SecurityToken=[^[:space:]]" "jeton d'accès	Bearer [A-Za-z0-9._~+/-]{16,}")
  regles+=("clé privée	-----BEGIN [A-Z ]*PRIVATE KEY-----" "clé de signature	(PrivateExponent|EncryptionKey)\"?[=:] *\"?[A-Za-z0-9+/]{16,}")
  while IFS= read -r texte; do
    regles+=("valeur secrète de Config/	$(litteral "$texte")")
    valeurs=$((valeurs + 1))
  done < <(find -L "$LOCAL" -name '*.ini' -exec cat {} + 2>/dev/null | tr -d '\r' | sed -nE 's/^[+.!-]?[A-Za-z0-9_.]*(Token|Password|Secret)[A-Za-z0-9_.]*="?([^"]{6,})"?$/\2/Ip' | sort -u)

  local codage etats
  for codage in s l; do
    # L'état de `strings` est lu à part : son échec ne doit pas passer pour une absence.
    (cd "$travail/lu" && find -L . -type f -print0 | xargs -0 strings -a -f -e "$codage" && echo lu >"$travail/fini-$codage") |
      { grep -aE -f <(for regle in "${regles[@]}"; do printf '%s\n' "${regle#*	}"; done) || [ $? = 1 ]; } >"$travail/trouve-$codage" || true
    etats="$(cat "$travail/fini-$codage" 2>/dev/null || true)"
    [ "$etats" = lu ] || arret "lecture des textes"
    while IFS= read -r texte; do
      f="${texte%%: *}"
      texte="${texte#*: }"
      for motif in $(grep -oE '/(home|Users)/[A-Za-z0-9._-]+' <<<"$texte" | sort -u); do
        ! grep -qF "${f#./*/}|$(printf %s "$motif" | sha256sum | cut -d' ' -f1)|" "$EXCEPTIONS" || texte="${texte//"$motif/"/}"
      done
      for regle in "${regles[@]}"; do
        ! grep -qE -f <(printf '%s\n' "${regle#*	}") <<<"$texte" || echo "$f	${regle%%	*}"
      done
    done <"$travail/trouve-$codage" | sort -u >"$travail/refus"
    rm "$travail/trouve-$codage"
    while IFS='	' read -r f regle; do refus "${f#./}" "$regle"; done <"$travail/refus"
  done
  [ "$rate" = 0 ] || exit 1
  echo "Paquet : rien de privé trouvé, licences présentes ($n .pak ouverts, $valeurs valeurs secrètes locales comparées)"
)

essai() {
  local E base cas=0 H=/home U=/Users # à part : le contrôle GitHub refuse ces chemins écrits en entier
  mkdir -p "$RACINE/travail"
  E="$(mktemp -d -p "$RACINE/travail" faux-paquet.XXXXXX)"
  # shellcheck disable=SC2064
  trap "rm -rf '$E'" EXIT
  mkdir -p "$E/local"
  printf '[A]\nApiSecret=%s\n' valeur-secrete-locale >"$E/local/DefaultEngine.ini"
  echo "DroneSimul/tiers.so|$(printf %s $H/fabricant | sha256sum | cut -d' ' -f1)|fichier d'un fabricant" >"$E/exceptions"
  LOCAL="$E/local"
  EXCEPTIONS="$E/exceptions"
  # Le contenu du .pak, préparé dans $E/contenu.
  empaqueter() {
    (cd "$E/contenu" && find . -type f -printf '"%p" "../../../%P"\n' | sed "s|^\"\.|\"$E/contenu|") >"$E/liste.txt"
    rm -f "$E/base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak"
    unrealpak "$E/base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak" "-Create=$E/liste.txt" -compress >"$E/creation.txt" 2>&1 || arret "création du faux .pak"
  }
  base="$E/base"
  mkdir -p "$E/contenu/DroneSimul/Config" "$E/prepare/DroneSimul/Content" "$base/jeu/Engine" "$base/jeu/LICENCES/UNREAL" "$base/jeu/DroneSimul/"{Content/Paks,Betaflight,Simulateur,extensions/etherfpv.base}
  # Assez long pour être vraiment compressé dans le .pak.
  { echo '[A]'; for _ in $(seq 200); do echo 'Reglage=ordinaire'; done; } >"$E/contenu/DroneSimul/Config/DefaultGame.ini"
  echo contenu >"$E/prepare/DroneSimul/Content/a.uasset"
  (cd "$base/jeu" && for f in jouer.sh NOTICES.txt DroneSimul/Betaflight/{betaflight_SITL.elf,LICENSE,LISEZMOI.txt} DroneSimul/Simulateur/libdrone_cabi.so \
    DroneSimul/extensions/etherfpv.base/extension.toml LICENCES/UNREAL/a.txt \
    LICENCES/{LICENSE,NOTICE,TIERS.txt,OFL-B612.txt,RUST.txt,RUST-STD.html,LIBUNWIND.txt,GLIBC-COPYING.LESSERv2,GLIBC-LICENSES}; do echo "texte ordinaire" >"$f"; done
    echo "$H/fabricant/projet/a.c" >DroneSimul/tiers.so
    chmod +x jouer.sh DroneSimul/Betaflight/betaflight_SITL.elf)
  echo archive >"$base/betaflight-1-sources.tar.gz"
  empaqueter
  controler "$base" "$E/prepare" || { echo "ÉCHEC : le faux paquet propre est refusé" >&2; exit 1; }
  # refuse NOM ATTENDU COMMANDE : la commande abîme une copie, dans son dossier jeu/.
  refuse() {
    local d="$E/cas" sortie code=0
    rm -rf "$d"
    mkdir "$d"
    cp -r "$base" "$d/base"
    cp -r "$E/prepare" "$d/prepare"
    (cd "$d/base/jeu" && eval "$3")
    sortie="$(controler "$d/base" "$d/prepare" 2>&1)" || code=$?
    cas=$((cas + 1))
    [ "$code" = 1 ] && grep -qF -- "$2" <<<"$sortie" || { echo "ÉCHEC : $1, attendu « $2 », code $code" >&2; echo "$sortie" >&2; exit 1; }
    # Le message ne répète pas ce qui a été trouvé.
    ! grep -qF -e valeur-secrete-locale -e abcdefghijklmnop0123 <<<"$sortie" || { echo "ÉCHEC : $1, le message montre la valeur" >&2; exit 1; }
  }
  local T=DroneSimul/a.txt
  refuse "dossier personnel" "a.txt : dossier personnel" "echo $H/x/y >$T"
  refuse "dossier personnel, autre système" "a.txt : dossier personnel" "echo $U/x/y >$T"
  refuse "chemin en UTF-16" "a.txt : dossier personnel" "printf $H/x/y | iconv -t UTF-16LE >$T"
  refuse "exception, autre fichier" "a.txt : dossier personnel" "echo $H/fabricant/projet >$T"
  refuse "exception, autre texte" "tiers.so : dossier personnel" "echo '$H/fabricant/projet $H/x' >DroneSimul/tiers.so"
  refuse "chemin de Nix" "a.txt : chemin de Nix" "echo /nix/store/abcdefg >$T"
  refuse "dépôt" "a.txt : dossier du dépôt" "(cd \"\$(git -C '$RACINE' rev-parse --path-format=absolute --git-common-dir)/..\" && pwd) >$T"
  refuse "compte" "a.txt : nom du compte" "id -un >$T"
  refuse "machine" "a.txt : nom de la machine" "uname -n >$T"
  [ -z "$(git -C "$RACINE" config user.email || true)" ] || refuse "adresse" "a.txt : adresse de git" "git -C '$RACINE' config user.email >$T"
  refuse "jeton d'Unreal" "a.txt : jeton d'Unreal" "echo SecurityToken=abcdefghijklmnop0123 >$T"
  refuse "jeton d'accès" "a.txt : jeton d'accès" "echo 'Authorization: Bearer abcdefghijklmnop0123' >$T"
  refuse "clé privée" "a.txt : clé privée" "echo '-----BEGIN RSA PRIVATE KEY-----' >$T"
  refuse "clé de signature" "a.txt : clé de signature" "echo SigningPrivateExponent=abcdefghijklmnop0123 >$T"
  refuse "valeur locale" "a.txt : valeur secrète de Config/" "echo x valeur-secrete-locale x >$T"
  refuse "contenu avant compression" "prepare/DroneSimul/Content/a.uasset : nom du compte" "id -un >>../../prepare/DroneSimul/Content/a.uasset"
  for f in Crypto.json DefaultCrypto.ini a.debug a.sym a.pdb Saved Developers Collections theory-local catalog-local ModelContextProtocol.uplugin AllToolsets; do
    refuse "fichier $f" "$f : fichier interdit" "echo a >DroneSimul/$f"
  done
  refuse "premier niveau du jeu" "jeu/notes.txt : inattendu" "echo a >notes.txt"
  refuse "premier niveau de la sortie" "essai.txt : inattendu" "echo a >../essai.txt"
  refuse "licence absente" "LICENCES/RUST.txt : absent" "rm LICENCES/RUST.txt"
  refuse "licence vide" "LICENCES/GLIBC-LICENSES : absent" ": >LICENCES/GLIBC-LICENSES"
  refuse "licences d'Unreal" "LICENCES/UNREAL : absent" "rm LICENCES/UNREAL/*"
  refuse "sources de Betaflight" "archive des sources de Betaflight : absente" "rm ../betaflight-*"
  refuse "droit d'exécution" "betaflight_SITL.elf : non exécutable" "chmod -x DroneSimul/Betaflight/betaflight_SITL.elf"
  # Jeton dans un .ini compressé, à l'intérieur du .pak : invisible sans extraction.
  echo SecurityToken=abcdefghijklmnop0123 >>"$E/contenu/DroneSimul/Config/DefaultGame.ini"
  empaqueter
  ! grep -aqF abcdefghijklmnop0123 "$base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak" || { echo "ÉCHEC : le faux .pak n'est pas compressé" >&2; exit 1; }
  refuse "jeton dans le .pak" "DefaultGame.ini : jeton d'Unreal" true
  # Un .pak illisible arrête le contrôle, au lieu de passer.
  echo abime >"$base/jeu/DroneSimul/Content/Paks/DroneSimul-Linux.pak"
  local code=0
  controler "$base" "$E/prepare" >/dev/null 2>&1 || code=$?
  [ "$code" = 2 ] || { echo "ÉCHEC : .pak illisible, code $code" >&2; exit 1; }
  echo "Contrôle du paquet : faux paquet propre accepté, $((cas + 1)) cas refusés"
}

case "${1:-}" in
  essai) essai ;;
  '') sed -n 2,7p "$0" >&2; exit 2 ;;
  *) controler "$1" "${2:?dossier préparé}" ;;
esac
