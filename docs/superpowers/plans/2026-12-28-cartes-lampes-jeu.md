# Lampes des cartes : huit lumières partagées, côté jeu

Suite de l'étape 3 de `2026-12-28-cartes-arene-duel.md`. Le générateur pose déjà les lampes ; ici, le jeu les éclaire.

**But** : une carte peut porter jusqu'à 256 lampes, l'image n'en calcule que 8. Aucune carte livrée ne change d'aspect le jour ni dans une maison.

## Règles
- 8 lampes éclairent au plus, portiques et plafonniers compris : les plus proches du drone. Sans ombre, sauf les 2 premières d'une petite maison, comme aujourd'hui.
- Dehors, le jour, aucune lampe de carte n'éclaire. La nuit, elles partagent les lumières de `ADroneNight` avec les portiques et le départ.
- Plus loin, la lampe reste un point brillant : sa matière luit, sans rien éclairer.
- Dans une maison fermée de 8 lampes ou moins : exactement les lumières d'aujourd'hui. Au-delà, 8 paires suivent le drone.
- Une lumière ne change de place qu'éteinte. Fondu de 0,3 s, à l'arrivée comme au départ [supposé].

## Valeurs [supposées, à régler sur l'image]
| Valeur | Choix | Raison |
|---|---|---|
| Puissance | 600 lm par m² de lampe, de 60 à 400 lm | Un portique en a 60 dans cette nuit |
| Portée | 15 m | Un portique : 10 m |
| Teinte | 4 000 K | Se distingue de l'orange des portiques |
| Garder sa place | une lampe allumée compte pour 10 % plus proche | Pas d'aller-retour entre deux lampes à égale distance |

## Tâches
- [ ] `FDroneLampShare` : choix des places et fondu, sans Unreal autour, essayé seul.
- [ ] `ADroneNight` : portiques, départ et lampes de la carte dans ce partage.
- [ ] `ADroneGeneratedMap` : lumières seulement dans une maison fermée, 8 au plus ; matière lumineuse des lampes la nuit.
- [ ] Essai `DroneSim.Lampes` : à 40 m/s, aucune place ne change de plus que le fondu d'une image à la suivante ; à l'arrêt, les 8 plus proches à pleine force ; aucune lumière de carte le jour ; maison livrée inchangée.
- [ ] Cartes d'essai `maps/tests/lampes.json` (64 lampes dehors) et `maps/tests/grande-maison.json` (plus de 8 plafonniers).
- [ ] Images : maisons avant et après, nuit avec 64 lampes.
- [ ] Coût, machine calme : nuit avec 64 lampes contre clair, même trajet, trois paires, différence des médianes de carte graphique. 1,0 ms au plus, lune comprise.
- [ ] Ensuite : 8 lampes au plus dans l'arène, identiques après un demi-tour ; nuit pour la carte de plein air.
