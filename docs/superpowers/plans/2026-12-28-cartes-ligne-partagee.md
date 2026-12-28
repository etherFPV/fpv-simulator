# Ligne de vol partagée entre le générateur et le contrôle

Préalable à la forêt (`2026-12-28-cartes-foret-f1.md`) : les arbres se sèment autour de la ligne de vol. Accord de simu-dev du 28/12/2026. Code seulement quand `controle-plongee`, `ecart-module` et la règle des portiques traversés hors parcours sont dans `main`.

**But** : un seul calcul de la ligne. Cette demande ne fait qu'un déplacement ; aucun rapport ne change.

## Ce que dit le code actuel (`map-check/src/line.rs`, lu le 28/12/2026)
| Partie | Dépend de | Où elle va |
|---|---|---|
| Nœuds : places et sens de passage (`axes`, `nodes`) | parcours, points de contournement, écart `off` | `map-core` |
| Directions et courbures aux nœuds (`heading`, `reach`, `cubic_bends`) | nœuds seulement | `map-core` |
| Points d'un morceau (`trace`) | nœuds, et pas de découpe `step` | `map-core`, le pas en paramètre |
| Refus : aucun passage, deux passages confondus, tour trop long | taille du drone | `map-check` |
| Figures, arrivée depuis le départ, vitesses, durées | drone, limites | `map-check` |

- Le pas change le nombre de points, pas la courbe.
- `off` n'agit que sur les drapeaux et les haies. Avec des portiques et des points de contournement seuls, la ligne est la même pour tous les drones.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Module `map-core/src/curve.rs`, sans connaître `Drone` ni `Limits` | Sens des dépendances gardé | — |
| Il prend les portiques et les points, pas un `Build` | La forêt en a besoin avant que le décor soit fini | — |
| Mêmes opérations, dans le même ordre | Une addition déplacée peut changer le dernier chiffre d'un rapport | L'essai d'identité échoue |
| La boucle du club n'utilise ni drapeau ni haie | Forêt indépendante du drone | La valeur ci-dessous s'applique |
| Pour la forêt, `off` vaut toujours 1,18 m : marge de 0,8 m, rayon de 0,18 m et 0,2 m de large, soit un 5 pouces standard [supposé] | Jamais celui du drone du joueur : la carte changerait avec lui | Une constante à changer, avec un nouveau numéro de générateur |
| `glam` ajouté à `map-core`, à la version du dépôt | Celle qu'exige `parry3d-f64` | — |
| Sinus et cosinus par `libm`, jamais ceux du système ; position des arbres arrondie au millimètre avant d'être écrite | Mêmes octets d'une machine à l'autre | L'essai d'empreinte échoue |

## Tâches
- [ ] Avant de toucher au code : rapports de `drone-map check` gardés pour toutes les cartes de `maps/`, avec les trois drones livrés, refus compris.
- [ ] Déplacement, sans aucune autre modification.
- [ ] Les mêmes rapports, comparés octet par octet. Les paquets aussi.
- [ ] Essai dans `map-core` : la courbe passe par chaque portique, dans son axe ; vu échouer en faussant le sens.
- [ ] Avec la forêt, dans sa propre demande : un essai fixe l'empreinte d'une forêt d'essai.
- [ ] `scripts/verifier.sh complet`, demande en brouillon.

## Point à surveiller
La forêt dépend de la hauteur du sol au pied des portiques : la ligne se calcule après le terrain, avant les arbres.
