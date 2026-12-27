# Générateur de cartes

Générateur procédural de cartes pour drones FPV. Un humain s'en sert par la commande `drone-map`, un agent IA par son serveur MCP. Il fonctionne sans Unreal Engine.

> **État** : terrains, bâtiments, câbles, parcours, retouches et serveur MCP fonctionnent. Le contrôle de jouabilité et le dessin de la carte ne sont pas encore branchés : `map_validate` et `map_render` répondent `NOT_AVAILABLE`, et aucune carte n'est dite « contrôlée ».

`drone-map help` donne toutes les commandes. Les cartes vont dans `~/.local/share/drone-simul`, ou dans le dossier donné par `--workspace`.

## Brancher un agent

Compiler, puis ajouter le serveur au fichier `.mcp.json` du projet :

```sh
cd rust && cargo build --release -p map-cli
```

```json
"drone-map": {
  "type": "stdio",
  "command": "/chemin/vers/le/depot/rust/target/release/drone-map",
  "args": ["mcp"]
}
```

| Outil | Rôle |
|---|---|
| `map_catalog` | gabarits, couches, bornes, valeurs par défaut, exemple complet |
| `map_create` | nouvelle carte, ou copie d'une révision |
| `map_get` | résumé, document, objets et passages du décor, historique, différences |
| `map_edit` | lot de petites opérations : toutes appliquées, ou aucune |
| `map_generate` | dit si la carte se construit, et prépare le paquet à essayer en vol |
| `map_validate`, `map_render` | contrôle et images, à venir |
| `map_publish` | vérifie la dernière révision et rend la commande de publication. **Ne publie pas** : c'est à l'utilisateur de la lancer |

## Sécurité

Ce que le serveur garantit lui-même :
- il parle par l'entrée et la sortie standard, sans port réseau ;
- aucun outil ne prend un chemin, une extension, une commande ou une adresse ; il n'écrit que dans le dossier de travail, et refuse un dossier remplacé par un lien ;
- une modification faite sur une révision dépassée est refusée ; celle d'un élément verrouillé aussi, tant que l'agent ne l'a pas déverrouillé, ce que la réponse signale ;
- chaque appel tourne dans un programme séparé : 10 minutes et 8 Gio au plus (`--delai`, `--memoire`), deux calculs lourds à la fois, arrêt à l'annulation ou à la fin du serveur ;
- les textes écrits par des auteurs de cartes sont rendus à part, bornés, et leurs caractères invisibles sont montrés ;
- chaque appel est noté dans `maps/.appels.jsonl`, chaque révision dans `maps/journal.jsonl`.

**Ce qu'il ne peut pas empêcher** : un agent qui dispose aussi d'un terminal ou d'outils d'écriture peut lancer `drone-map` lui-même ou modifier les fichiers. Des règles d'interdiction dans les réglages de Claude Code (`.claude/settings.json`) réduisent ce risque :

```json
{
  "permissions": {
    "deny": [
      "Bash(drone-map *)",
      "Bash(*/drone-map *)",
      "Edit(~/.local/share/drone-simul/**)"
    ]
  }
}
```

Ces règles ne sont pas infranchissables : elles comparent le texte des commandes, et un script ou un autre programme les contourne. Pour une vraie séparation, lancer l'agent sans terminal ni outil d'écriture, comme le fait `essais/agents/essai.sh`.

Le serveur ne protège pas non plus contre un programme local qui échangerait un dossier contre un lien juste entre le contrôle et l'écriture : ce programme a déjà les droits de l'utilisateur.

## Essai avec un agent réel

`essais/agents/essai.sh` lance 6 demandes, 3 fois chacune, puis `noter.py` les note : dernière révision contrôlée sans erreur, nombres demandés respectés, 6 contrôles au plus. Cet essai est payant : sans `--payer`, il affiche seulement ce qu'il ferait.
