# Cartes de base, versions corrigées

Documents des versions 1.1.0 de `bando` et `piece` dans `etherfpv.base`. Le décor est celui de `maps/tests/`, gardé tel quel pour les essais ; seuls le départ et le parcours changent. Volées sans choc avec le vrai Betaflight, à 70 % de la vitesse estimée : `bando` 23,1 s, `piece` 8,4 s.

| Carte | Correction | Contrôle, règles 1.0.0 |
|---|---|---|
| `bando` | Le tracé contourne le hangar par le sud et évite les câbles ; 5 portiques au lieu de 3 | `5inch-6s` : accepté, aucun problème ; tour estimé 224 m, 15 s |
| `piece` | Trois points de contournement dans chaque pièce, pour faire demi-tour avant de repasser la porte | `whoop-65-1s` : accepté, aucun problème ; tour estimé 16 m, 5,5 s |

Drones non calés, seuils du contrôle « à caler ».
