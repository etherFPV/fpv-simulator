# Forêt du club (étape F1)

Conception : `2026-12-27-carte-poursuite-foret-design.md`, sections 3, 4, 5 et 7. Après la maison.

**But** : une boucle de 150 à 200 m entre des troncs, 3 tours volés par le pilote automatique sans choc. Ni feuillage, ni poursuite.

## Règles
- Aucune couche `vegetation.forest` : mêmes octets qu'avant. Générateur toujours en 1.2.0.
- Même graine, mêmes octets. Un arbre refusé ne renomme pas les autres.
- Ni le contrôle de jouabilité, ni la finesse limite ne changent.
- Aucun nom de film, de véhicule ou de club.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Couloir mesuré autour de la ligne calculée depuis les seuls portiques et points du document | La forêt dépend du tracé, jamais l'inverse | — |
| Troncs : prismes coniques à 12 faces, quelques maillages partagés, tournés et mis à l'échelle | Peu de triangles, collision égale au visuel | Troncs plus variés avec les modèles 3D, en F2 |
| Hauteur des troncs limitée à `clear_trunk_m` et coupée net | Rien au-dessus en F1 ; carte marquée « sans feuillage » | Remplacé en F2 |
| Matière « bois » (rang 16), déjà dans la table | Aucun changement de format | — |
| `undergrowth` refusé tant qu'il n'a pas d'effet | Règle du générateur | — |

## Tâches
- [x] Essais d'abord, chacun vu échouer en cassant sa règle.
- [x] Couche `vegetation.forest` : `density_per_ha`, `corridor_m`, `trunk_radius_m`, `clear_trunk_m`, `fallen_trunks`, bornes de la conception.
- [x] Semis à graine fixe, plus serré au bord du couloir ; quelques troncs dans l'axe des virages, au-delà du couloir.
- [x] Aucun tronc debout dans le couloir, dans la zone de départ, ni devant le premier portique.
- [x] Déplacer un portique ne change que les arbres proches de l'ancien et du nouveau couloir.
- [x] Troncs couchés dans le couloir : survolables avec les marges du profil standard.
- [x] `maps/foret/boucle-du-club.json`, 120 × 80 m, 3 tours, acceptée par le contrôle.
- [x] Trois tours au pilote automatique avec le vrai Betaflight, sans choc.
- [x] Coût des chocs mesuré avec environ 400 troncs, machine calme : 20 µs pour 150 permis au contact, 9 µs en vol pour 60.
- [x] Cartes de `maps/` identiques ; `scripts/verifier.sh complet` ; demande en brouillon (74).

## Points ouverts
- La ligne se calcule dans `map-core/src/curve.rs`, partagée avec le contrôle (`2026-12-28-cartes-ligne-partagee.md`).
- Densité, rayons et hauteurs : à caler.

## Précisions décidées en codant, 28/12/2026
| Décision | Raison | Si c'est faux |
|---|---|---|
| `corridor_m` est la largeur entière : chaque tronc reste à la moitié du tracé | Le minimum de 1,96 m de la conception est deux fois 0,98 m | — |
| `density_per_ha` vaut loin du couloir ; double à moins de 3 m de lui | Une densité lisible, et la sensation de vitesse au bord [à caler] | Deux constantes |
| Un arbre n'est écarté que par ses voisins directs, selon un rang tiré de la graine | Sinon, un portique déplacé ressèmerait toute la forêt | — |
| Un tronc couché au plus entre deux passages, choisi parmi les places assez hautes. Déplacer un portique peut donc en changer un, même loin | Un tronc impossible à survoler rendrait la carte injouable | — |
| Trop peu de places pour les troncs couchés : la carte est refusée | Un nombre demandé et non tenu ne doit pas passer en silence | — |
| Un tronc couché suit le sol le plus bas sous lui, à 0,7 rayon ; plus d'un demi-rayon de relief sous lui le refuse | Il flottait jusqu'à 22 cm sur un relief fort | Deux constantes |
| La distance d'un tronc couché aux portiques se mesure sur toute sa longueur | 3 troncs sur 535 traversaient un portique | — |
| Une densité que l'écart entre gros troncs ne permet pas est refusée | Elle donnait 1 172 arbres par hectare au bord au lieu de 2 000, sans le dire | — |
