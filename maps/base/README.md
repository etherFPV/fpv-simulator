# Cartes de base, versions corrigées

Documents des versions 1.1.0 de `bando` et `piece` dans `etherfpv.base`. Les bâtiments et les meubles sont ceux de `maps/tests/`, gardé tel quel pour les essais. `bando` : portiques, départ et sol aplani au départ changent. `piece` : rien ne change en jeu, les points de contournement ne servent qu'au contrôle. Volées sans choc avec le vrai Betaflight, à 100 % de la vitesse estimée : `bando` 15,0 s, `piece` 5,5 s (pilote d'essai du 28/12/2026 ; l'ancien, à 100 % : 16,9 s et 6,1 s).

| Carte | Correction | Contrôle, règles 1.0.0 |
|---|---|---|
| `bando` | Le tracé contourne le hangar par le sud et évite les câbles ; 5 portiques au lieu de 3 | `5inch-6s` : accepté, aucun problème ; tour estimé 224 m, 15 s |
| `piece` | Trois points de contournement dans chaque pièce, pour faire demi-tour avant de repasser la porte | `whoop-65-1s` : accepté, aucun problème ; tour estimé 16 m, 5,5 s |

Drones non calés, seuils du contrôle « à caler ».
