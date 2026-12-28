#!/usr/bin/env bash
# Signe une extension scellée. La clé privée reste chez son propriétaire : jamais dans git, jamais affichée.
# Usage : scripts/signer-extension.sh DOSSIER CLE.pem       écrit DOSSIER/extension.sig
#         scripts/signer-extension.sh --publique CLE.pem NOM  affiche la clé publique, pour DRONE_CLES_PUBLIQUES
# Une clé se crée hors de tout dépôt : (umask 077 && openssl genpkey -algorithm ed25519 -out CLE.pem)
set -euo pipefail
RACINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUTIL="${DRONE_HEADLESS:-$RACINE/rust/target/release/drone-headless}"
refus() { echo "$1" >&2; exit 1; }
[ $# -ge 2 ] || { sed -n 3,5p "$0" >&2; exit 2; }
CLE="$(realpath -e "$2")"
# Le type d'abord : `stat` d'un tube ne dirait rien d'utile.
[ -f "$CLE" ] || refus "clé : fichier attendu"
case "$(stat -c %a "$CLE")" in 600 | 400) ;; *) refus "clé lisible par d'autres : chmod 600" ;; esac
! git -C "$(dirname "$CLE")" rev-parse --git-dir >/dev/null 2>&1 || refus "clé rangée dans un dépôt git : la déplacer"

# Une clé ed25519 publique : 12 octets d'en-tête, toujours les mêmes, puis 32 de clé.
publique() { openssl pkey -in "$CLE" -pubout -outform DER | od -An -v -tx1 | tr -d ' \n'; }
HEX="$(publique)"
[[ "$HEX" =~ ^302a300506032b6570032100([0-9a-f]{64})$ ]] || refus "ce n'est pas une clé ed25519"
if [ "$1" = --publique ]; then
  printf '[[key]]\nname = "%s"\npublic = "%s"\n' "${3:?NOM attendu}" "${BASH_REMATCH[1]}"
  exit
fi

D="$1"
[ -f "$D/extension.toml" ] || refus "$D/extension.toml absent"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
# Seulement un contenu intact.
"$OUTIL" contenu "$D" >/dev/null
"$OUTIL" extension message "$D/extension.toml" >"$T/message"
openssl pkeyutl -sign -rawin -inkey "$CLE" -in "$T/message" -out "$T/extension.sig"
[ "$(stat -c %s "$T/extension.sig")" = 64 ] || refus "signature de taille inattendue"
install -m 644 "$T/extension.sig" "$D/extension.sig"
echo "Signée : $D/extension.sig"
