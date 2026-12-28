# Atelier de drones

Composer un quadrimoteur pièce par pièce et voir l'effet sur le poids, la puissance et l'autonomie. Un humain s'en sert par la commande `drone-hangar`, un agent IA par son serveur MCP.

> **État** : composition, calculs, fichiers du jeu, vol automatique et serveur MCP fonctionnent. Aucun essai avec un agent IA réel. **Aucun drone composé n'est calé sur de vrais vols.**

- **Pièces** : châssis, moteurs, hélices, batteries, électronique, charge embarquée. Celles du dépôt sont génériques ; les vôtres vont dans `~/.local/share/drone-simul/catalog`.
- **Résultats** : masse, équilibre, inertie, poussée, courant et autonomie, avec leur incertitude.
- **Provenance** : chaque valeur est indiquée comme publiée, calculée ou supposée.
- **Contrôles** : un montage impossible est refusé, avec une explication.

## Commandes

```sh
cd rust && cargo build --release -p hangar-cli -p drone-headless && cd ..
rust/target/release/drone-hangar create essai --from generic-5in
rust/target/release/drone-hangar report essai
rust/target/release/drone-hangar validate essai    # vol automatique avec Betaflight ; ailleurs qu'à la racine du dépôt, ajouter --betaflight
```

`drone-hangar --help` donne toutes les commandes. Un vol réussi vérifie la fabrication du drone, pas son réalisme.

## Brancher un agent

Ajouter le serveur au fichier `.mcp.json` du projet, à la racine du dépôt :

```json
"drone-hangar": {
  "type": "stdio",
  "command": "/chemin/vers/le/depot/rust/target/release/drone-hangar",
  "args": ["mcp"]
}
```

| Outil | Rôle |
|---|---|
| `drone_catalog` | pièces, modèles, drones ; essaie des pièces sur un emplacement |
| `drone_create` | nouveau drone, ou copie d'une révision |
| `drone_get` | rapport, fiche, provenance, historique, différences |
| `drone_edit` | pièces et positions : toutes changées, ou aucune |
| `drone_compare` | écarts entre deux montages |
| `drone_validate` | vol automatique de la dernière révision, une à deux minutes |
| `drone_publish` | rend la commande de publication. **Ne publie pas** : c'est à l'utilisateur de la lancer |

Il parle par l'entrée et la sortie standard, sans ouvrir de port, et n'écrit que dans le dossier de travail.

## Données et marques

Ce dépôt contient des pièces génériques et des données sous licence claire. Pas de catalogue de fabricant, de logo ni de modèle 3D de marque.
