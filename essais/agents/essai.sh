#!/usr/bin/env bash
# Essai avec un agent IA réel : 6 demandes, 3 fois chacune, notées par programme.
# PAYANT : demande l'accord de l'utilisateur. Sans `--payer`, affiche seulement ce qui serait fait.
# Usage : essais/agents/essai.sh [--payer] [--fois N] [--budget USD_PAR_ESSAI] [--demande ID] [--modele NOM]
set -euo pipefail
ICI="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RACINE="$(cd "$ICI/../.." && pwd)"
PAYER='' FOIS=3 BUDGET=2 DEMANDE='' MODELE=()
while [ $# -gt 0 ]; do
  case "$1" in
    --payer) PAYER=1; shift ;;
    --fois) FOIS="$2"; shift 2 ;;
    --budget) BUDGET="$2"; shift 2 ;;
    --demande) DEMANDE="$2"; shift 2 ;;
    --modele) MODELE=(--model "$2"); shift 2 ;;
    *) echo "Option inconnue : $1" >&2; exit 2 ;;
  esac
done
PROGRAMME="${DRONE_MAP:-${CARGO_TARGET_DIR:-$RACINE/rust/target}/release/drone-map}"
[ -x "$PROGRAMME" ] || { echo "Compiler d'abord : cargo build --release -p map-cli" >&2; exit 1; }
# Hors du dépôt, sinon drone-map refuse.
SORTIE="${SORTIE:-${XDG_DATA_HOME:-$HOME/.local/share}/drone-simul-essais/$(date +%Y%m%d-%H%M%S)}"
CONSIGNE='Utilise seulement les outils drone-map. Personne ne peut te répondre : décide seul. Nomme la carte "essai". Termine par une seule ligne : "RESULTAT: PRET" si la dernière révision est contrôlée sans erreur et respecte la demande, "RESULTAT: IMPOSSIBLE" sinon, avec la raison juste avant.'

mapfile -t LIGNES < <(python3 -I -c 'import json, sys
for d in json.load(open(sys.argv[1])): print(d["id"], d["texte"], sep="\t")' "$ICI/demandes.json")
NOMBRE=0
for ligne in "${LIGNES[@]}"; do
  [ -n "$DEMANDE" ] && [ "$DEMANDE" != "${ligne%%$'\t'*}" ] || NOMBRE=$((NOMBRE + FOIS))
done
[ "$NOMBRE" -gt 0 ] || { echo "Demande inconnue : $DEMANDE" >&2; exit 2; }
echo "$NOMBRE essais, $BUDGET USD au plus chacun : $(python3 -I -c 'import sys
print(f"{int(sys.argv[1]) * float(sys.argv[2]):.2f}")' "$NOMBRE" "$BUDGET") USD en tout, plafond estimé par Claude Code."
# Seulement ce qu'il faut pour se connecter : aucun autre secret du terminal. La clé passe par
# l'environnement, jamais par les arguments, que `ps` montre à tous.
PROPRE='import os, sys
noms = """HOME PATH USER LANG TERM TMPDIR CLAUDE_CONFIG_DIR ANTHROPIC_API_KEY CLAUDE_CODE_OAUTH_TOKEN
  SSL_CERT_FILE NIX_SSL_CERT_FILE NODE_EXTRA_CA_CERTS HTTPS_PROXY""".split()
os.execvpe(sys.argv[1], sys.argv[1:], {n: os.environ[n] for n in noms if os.environ.get(n)})'
for ligne in "${LIGNES[@]}"; do
  IFS=$'\t' read -r id TEXTE <<<"$ligne"
  [ -z "$DEMANDE" ] || [ "$DEMANDE" = "$id" ] || continue
  for n in $(seq "$FOIS"); do
    DOSSIER="$SORTIE/$id-$n"
    if [ -z "$PAYER" ]; then
      echo "$id, essai $n, $BUDGET USD au plus : $TEXTE"
      continue
    fi
    # Dossier vide : ni CLAUDE.md, ni réglages, ni carte d'un essai précédent.
    mkdir -p "$DOSSIER/travail" "$DOSSIER/vide"
    python3 -I -c 'import json, sys
print(json.dumps({"mcpServers": {"drone-map": {"type": "stdio", "command": sys.argv[1],
    "args": ["mcp", "--workspace", sys.argv[2]]}}}))' "$PROGRAMME" "$DOSSIER/travail" >"$DOSSIER/mcp.json"
    # Aucun outil intégré : ni terminal, ni fichier. Un échec de l'agent est un résultat, pas une panne.
    (cd "$DOSSIER/vide" && python3 -I -c "$PROPRE" claude -p "$TEXTE $CONSIGNE" --tools "" --strict-mcp-config \
      --mcp-config "$DOSSIER/mcp.json" --allowedTools "mcp__drone-map__*" --setting-sources "" \
      --max-budget-usd "$BUDGET" --no-session-persistence --output-format stream-json --verbose \
      "${MODELE[@]}" </dev/null >"$DOSSIER/agent.jsonl" 2>"$DOSSIER/agent.err") || true
  done
done
if [ -z "$PAYER" ]; then
  echo "Rien n'a été lancé. Ajouter --payer, avec l'accord de l'utilisateur."
  exit 0
fi
python3 -I "$ICI/noter.py" "$PROGRAMME" "$SORTIE"
