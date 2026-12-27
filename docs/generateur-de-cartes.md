# Générateur de cartes

Générateur procédural de cartes pour drones FPV, assisté par IA grâce à un serveur MCP. Il fonctionne sans Unreal Engine.

> **État : en conception. Il n'y a encore ni code ni version utilisable.**

## Ce qui est prévu

- **Génération** : terrain, bâtiments, végétation, câbles et parcours FPV. Même description et même graine donnent la même carte.
- **Assistance par IA** : un agent décrit, visualise, contrôle et corrige une carte par le serveur MCP, sans ouvrir Unreal Engine.
- **Contrôle** : un parcours est vérifié avant publication (marges, virages, visibilité, départ).
- **Ligne de commande** : mêmes fonctions, sans IA.
- **Plus tard** : décors de ville, dont Paris, à partir de données ouvertes. Les données ne seront pas dans ce dépôt.

## Carte de vol libre

Une carte sans parcours le déclare par zéro tour et une liste de passages vide ; le reste du bloc `course` ne change pas :

```json
"course": { "laps": 0, "passes": [], "finish": 0, "elements": [],
            "target_lap_s": 60, "v_max_mps": 18, "start": { "xy_m": [20, 15], "yaw_deg": 0 } }
```

Le contrôle porte alors sur le départ et les portiques posés comme décor, et la carte est dite « contrôlée pour le vol libre », sans promettre de parcours. Une liste de passages vide avec un nombre de tours est un oubli : la carte est refusée au contrôle.

## Ce que vaut un rapport de contrôle

- **Pour un drone** : le verdict ne vaut que pour le drone nommé dans le rapport. Le jeu affiche « non contrôlée » tant qu'il ne compare pas ce drone à celui du joueur.
- **Pour une carte** : le rapport porte l'empreinte de la carte ; celui d'une autre carte est refusé à la lecture. Cela évite une erreur, pas une fraude : sans signature, un faux rapport complet reste possible.
- **Durée du tour** : c'est une estimation, non prouvée. Le vol d'essai automatique suit le tracé à 70 % de la vitesse estimée.

## Sécurité du serveur MCP

Il est prévu en local seulement, sans accès au réseau. Il n'exécute aucun code fourni par un agent et n'écrit que dans le dossier des cartes.
