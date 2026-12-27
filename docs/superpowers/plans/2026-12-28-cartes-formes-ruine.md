# Formes en ruine

Suite de `2026-12-27-cartes-ruines.md`. Le générateur fabrique lui-même les formes cassées : ce que l'on voit est exactement ce que l'on touche. Avant `module add`, décidé avec simu-dev.

## Règles
- Option absente : même document, même paquet, à l'octet près. Générateur toujours en 1.2.0.
- Rien ne flotte : ni mur, ni poteau, ni tuyau, ni objet là où le bâtiment est tombé.
- Un trou cassé laisse 1,8 m libres au moins, dans la plus petite travée (4 m).
- L'escalier et les puits demandés gardent un trou net.

## Options de `building.bando`
- `collapses` : 4 angles au plus, `{ corner, bays, floor }`. La travée d'angle a perdu l'étage `floor` et ceux du dessus ; les travées voisines perdent un étage de moins à chaque pas. Un pan de dalle incliné repose sur chaque travée tombée, si son sol est plein.
- `broken` : part des dalles trouées et des murs pleins de façade qui sont cassés de façon irrégulière.

## Tâches
- [x] Essais d'abord, chacun vu échouer en cassant sa règle.
- [x] Les deux options, leurs bornes, le guide.
- [x] Neuf cartes de `maps/` identiques ; ruine d'essai contrôlée et regardée.
- [x] `a_huge_document_is_refused_quickly` mesure le temps processeur, seuil inchangé : il échouait sur une machine chargée.
- [ ] `scripts/verifier.sh complet`, demande en brouillon.

## Points ouverts
- Dimensions des cassures : supposées, réglées à l'œil sur les images.
- Une matière de plus (brique) allonge la table écrite dans chaque carte : toutes les cartes changeraient d'octets. À traiter à part, avec un nouveau numéro de générateur.
