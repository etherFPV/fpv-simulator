# Bâtiments moins réguliers

Suite de l'étape 4 du générateur. Le `bando-freestyle` a demandé 161 retouches à la main ; ces trois options de `building.bando` en remplacent une bonne part.

## Règles
- Option absente : même document, même paquet, à l'octet près. Le générateur reste en 1.2.0 tant que c'est vrai.
- Un étage ou une travée de plus laisse les autres objets en place, comme aujourd'hui.
- Chaque valeur a ses bornes, lues par le contrôle et montrées aux auteurs.
- Une fenêtre étroite reste un choix de décor : seul `map-check` dit si un parcours y passe.

## Options
- `windows` : 8 tailles au plus, `{ width_m, height_m, bottom_m, share }`. Tirage selon les parts, qui sont des poids. Vide : 2,4 × 1,6 m.
- `shafts` : 16 puits au plus, `{ bay, slabs }`, dalles trouées de la première à la dernière comprise.
- `floor_heights_m` : une hauteur par étage, de bas en haut. Vide : `floor_height_m` partout.

## Tâches
- [x] Empreintes de toutes les cartes de `maps/` avant et après : identiques.
- [x] Essais d'abord : parts respectées, puits libre sur toute sa hauteur, étages empilés sans vide, refus des valeurs impossibles.
- [x] Les trois options, leurs bornes, `docs/generateur-de-cartes.md`, catalogue MCP.
- [x] Une carte d'exemple générée, contrôlée et regardée.
- [ ] `scripts/verifier.sh complet`, demande en brouillon.

## Hors de ce plan
Ajout de modèles (`module add`), angle effondré, bords cassés, pan incliné, cylindre large.
