# Commandes d'un drone et modes de manches

Étude du 27/12/2026, par lecture du code et de sources publiques. Rien n'a été essayé en vol.

| Axe | Manche | Effet | Moteurs qui accélèrent |
|---|---|---|---|
| Roulis (roll) | droite | penche à droite | les 2 de gauche |
| Tangage (pitch) | avant | nez vers le bas, avance | les 2 de l'arrière |
| Lacet (yaw) | droite | tourne à droite | avant droit et arrière gauche |
| Gaz (throttle) | haut | plus de poussée | les 4 |

| Mode | Manche gauche | Manche droit |
|---|---|---|
| 1 | tangage + lacet | gaz + roulis |
| **2**, le plus courant en drone | gaz + lacet | tangage + roulis |
| 3 | tangage + roulis | gaz + lacet |
| 4 | gaz + roulis | tangage + lacet |

Le mode se règle dans la radio, pas dans le drone ([EdgeTX](https://manual.edgetx.org/color-radios/radio-settings/radio-setup)). L'ordre des voies (AETR, TAER) est un réglage distinct ; nous envoyons AETR.

| Mode de vol | Effet | Dans le simulateur |
|---|---|---|
| Acro | les manches commandent une vitesse de rotation | oui |
| Angle | le drone se remet à plat, 60° au plus | clavier seulement |
| Horizon | Angle au centre, Acro en butée | possible, non affecté |
| Air mode | garde le contrôle à gaz nuls | actif par défaut |
| Turtle, sauvetage GPS | retourner le drone, revenir au départ | non |

## État et manques
- Radio : les 4 modes conviennent. Manette : mode 2 par défaut ; les autres en poussant les manches voulus pendant `drone-headless radio`.
- Aucune commande inversée trouvée.
- **Manette et radio n'ont accès qu'à l'Acro** : aucune voie AUX2 n'est créée.
- **Manche de gaz de la manette** : au repos, il donne 50 % des gaz, donc le drone monte.

## Améliorations proposées, dans l'ordre
| Amélioration | Effort | Acceptée quand |
|---|---|---|
| Interrupteur Angle/Acro | petit | un appui change AUX2 et l'affichage ; un nouvel étalonnage le garde |
| Gaz de manette : centre = zéro | petit à moyen | manche relâché ≤ 1050 µs, en haut 2000 µs |
| Choix du mode 1 à 4 pour la manette | petit | un essai par mode ; choix gardé au redémarrage |
| Choix de l'appareil et écran des voies | moyen | deux appareils branchés, un seul choisi |
| Zone morte de manette | petit | petit écart sans effet, butées atteintes |
| Rates en jeu | moyen | valeurs relues après redémarrage |
