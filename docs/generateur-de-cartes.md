# Générateur de cartes

Générateur procédural de cartes pour drones FPV, assisté par IA grâce à un serveur MCP. Il fonctionne sans Unreal Engine.

> **État : en conception. Il n'y a encore ni code ni version utilisable.**

## Ce qui est prévu

- **Génération** : terrain, bâtiments, végétation, câbles et parcours FPV. Même description et même graine donnent la même carte.
- **Assistance par IA** : un agent décrit, visualise, contrôle et corrige une carte par le serveur MCP, sans ouvrir Unreal Engine.
- **Contrôle** : un parcours est vérifié avant publication (marges, virages, visibilité, départ).
- **Ligne de commande** : mêmes fonctions, sans IA.
- **Plus tard** : décors de ville, dont Paris, à partir de données ouvertes. Les données ne seront pas dans ce dépôt.

## Sécurité du serveur MCP

Il est prévu en local seulement, sans accès au réseau. Il n'exécute aucun code fourni par un agent et n'écrit que dans le dossier des cartes.
