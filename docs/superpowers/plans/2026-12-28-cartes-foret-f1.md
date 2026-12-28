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
- [ ] Essais d'abord, chacun vu échouer en cassant sa règle.
- [ ] Couche `vegetation.forest` : `density_per_ha`, `corridor_m`, `trunk_radius_m`, `clear_trunk_m`, `fallen_trunks`, bornes de la conception.
- [ ] Semis à graine fixe, plus serré au bord du couloir ; quelques troncs dans l'axe des virages, au-delà du couloir.
- [ ] Aucun tronc debout dans le couloir, dans la zone de départ, ni devant le premier portique.
- [ ] Déplacer un portique ne change que les arbres proches de l'ancien et du nouveau couloir.
- [ ] Troncs couchés dans le couloir : survolables avec les marges du profil standard.
- [ ] `maps/foret/boucle-du-club.json`, 120 × 80 m, 3 tours, acceptée par le contrôle.
- [ ] Trois tours au pilote automatique avec le vrai Betaflight, sans choc.
- [ ] Coût des chocs mesuré avec environ 400 troncs, machine calme.
- [ ] Cartes de `maps/` identiques ; `scripts/verifier.sh complet` ; demande en brouillon.

## Points ouverts
- Où se calcule la ligne ? Le contrôle la calcule déjà, dans `map-check`, qui dépend de `map-core`. À lire avant de coder : partager ce calcul, jamais l'écrire deux fois. Le déplacer touche un module de simu-dev, donc avec son accord.
- Densité, rayons et hauteurs : à caler.
