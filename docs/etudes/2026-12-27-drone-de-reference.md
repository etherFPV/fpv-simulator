# Drone de référence : ce qu'il permet d'affirmer

Troisième drone pilotable : « 5 pouces de référence », celui des vols publiés TII Racing. Fiche `config/drones/reference-5inch-6s.toml`, réglages `config/betaflight/reference-5inch-6s.txt`. **Non calé** : poussée comparée à de vrais vols, rotations non calées.

## Limites fixées avant les essais
Écrites avant de lancer le modèle. Exception : les points du banc avaient déjà été calculés à la main en choisissant la limite de courant (plein gaz, puis 20 % des gaz).

| Essai | Référence | Limite | Origine de la limite |
|---|---|---|---|
| Plein gaz au banc, 24,6 V : régime, poussée, courant | 31 628 tr/min, 2 025 g, 52,7 A | 5 % | Conception, section 12 |
| Autres points du banc, à poussée égale : régime, courant | Banc publié | 5 % | La même |
| Régime en stationnaire | 1 148 rad/s, déduit du point le plus bas du banc | 5 % | La même |
| Poussée/poids, drone fixe, batterie pleine, après 1 s | 7,5, mesuré au capteur de force | 10 % | Supposée : état de la batterie non publié |
| Vitesse maximale en palier, batterie pleine, après 10 s | 179 km/h, mesurée dehors | 10 % | Supposée : vent et méthode non publiés |
| Betaflight : stationnaire, taux de rotation, cadence, rejeu | Réglages publiés | 0,3 m et 6 % ; 5 % ; 0,99 ; identique | Conception, section 12, et `scripts/vols.sh` |
| Force axiale sur les 24 vols de **calage** | Vols réels | 15 % et mieux que la loi simple, chaque vol | Étape 7 |

Un essai raté est écrit ici ; aucune valeur n'est changée pour le faire passer.
