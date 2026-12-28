# Arène du duel laser

Conception : `2026-12-27-complement-duel-laser-design.md`, section 5. Besoins de l'équipe du duel : `2026-12-28-duel-laser.md`, lot A.

**But** : une carte de vol libre fermée, juste pour les deux joueurs, où l'on peut se cacher et se surprendre. D'abord grise et solide pour les essais sans Unreal, ensuite belle.

## Faits
- [Vérifié] Le générateur la construit déjà, sans une ligne de code : murs, filet et obstacles sont des pièces ajoutées (`overrides`, `add`). Elles ne s'accrochent pas au terrain ; un câble de 2 m noyé dans le mur nord leur sert de couche.
- [Calculé] Des obstacles tous à 3 m des murs laissent un couloir de 60 m au pied du mur, quelle que soit leur place. Il faut des contreforts, accrochés à l'enceinte.
- [Calculé] Aucune des dispositions cherchées à 10 obstacles ne descend sous 31 m de couloir ; 12 y arrivent.
- [Mesuré] Le contrôle accepte la première version, sans problème, pour le 5 pouces standard.
- Une vue en coupe de `drone-map render` ne montre pas un mur dont le pied est au niveau du sol ou enterré : le rayon part dans le mur, vers le bas, et trouve d'abord le sol. Défaut du dessin seulement, à corriger dans `map-render`.

## Choix
| Choix | Raison | Si c'est faux |
|---|---|---|
| 12 obstacles : 6 contreforts et 6 croix, soit 6 paires | Le moins qui tienne la limite de couloir | Relâcher la limite, ou deux obstacles de plus |
| « Couloir » : bande libre d'un mètre de large | Le laser porte à 30 m : une fente plus longue ne donne aucun tir. Un drone n'y passe pas à l'aise | Avec une ligne sans largeur, la meilleure disposition trouvée est à 35 à 40 m |
| Obstacles sur toute la hauteur, 15 m | La limite tient à toutes les hauteurs de vol | Fenêtres et obstacles bas à l'étape 2, limite tenue entre 1 et 6 m seulement |
| Murs et obstacles de 50 cm, pied enterré de 50 cm | Aucun jour au sol | — |
| Départs et stands dans le fichier de mode, pas dans la carte | Conception | — |

## Places, en mètres, est et nord
| | Moitié ouest | Moitié est |
|---|---|---|
| Départ | 7 ; 22, nez à l'est | 57 ; 22, nez à l'ouest |
| Stand, 1 m de rayon | 22 ; 6 | 42 ; 38 |

Rien à moins de 3 m du centre d'un départ ou d'un stand ; rien au-dessus avant le filet, à 15 m.

## Étape 1 : arène grise, données seulement
- [x] Disposition cherchée par calcul : passage le plus étroit 3,07 m, plus long couloir 29,9 m, vérifié tous les 5 cm et tous les quarts de degré.
- [x] `maps/duel/arene.json`, acceptée par le contrôle.
- [ ] Essais Rust sur la carte construite, chacun vu échouer : double de chaque obstacle à 1 cm près ; passages ; couloirs ; pas de vue entre les départs ; place libre des départs et des stands.
- [ ] `drone-headless` : un drone lancé contre chaque mur, le filet et le sol reste dedans (équipe du duel, ou moi si elle préfère).
- [ ] Duels de la machine dans l'arène, comparés à ceux du bando (équipe du duel).

## Étape 2 : arène belle
- [ ] Matière au choix pour une pièce ajoutée, vide par défaut : mêmes octets pour les cartes actuelles. Béton, brique, tôle.
- [ ] Filet : matière nouvelle, à la fin de la table. Dans le jeu, un filet ajouré qui laisse passer le jour ; aujourd'hui une dalle opaque, donc une arène sombre.
- [ ] Deux moitiés reconnaissables, par la couleur **et** par la forme, sans avantage pour personne.
- [ ] Fenêtres et obstacles bas, après les premiers duels de l'utilisateur.
- [ ] Cadence dans le jeu : 16,6 ms au 99e centile, avec les deux drones.

## Points ouverts
- La limite de 30 m, les 3 m et la hauteur restent supposées, jusqu'aux dix duels de l'utilisateur.
- Une arène toute en murs pleins peut rendre l'adversaire trop difficile à trouver : c'est le premier point à regarder dans les duels de la machine.
