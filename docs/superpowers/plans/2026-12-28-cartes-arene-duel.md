# Arène du duel laser

Conception : `2026-12-27-complement-duel-laser-design.md`, section 5. Besoins de l'équipe du duel : `2026-12-28-duel-laser.md`, lot A.

**But** : une carte de vol libre fermée, juste pour les deux joueurs, où l'on peut se cacher et se surprendre. D'abord grise et solide pour les essais sans Unreal, ensuite belle.

## Faits
- [Vérifié] Le générateur la construit déjà, sans une ligne de code : murs, filet et obstacles sont des pièces ajoutées (`overrides`, `add`). Elles ne s'accrochent pas au terrain ; un câble de 2 m noyé dans le mur nord leur sert de couche.
- [Calculé] Des obstacles tous à 3 m des murs laissent un couloir de 60 m au pied du mur, quelle que soit leur place. Il faut des contreforts, accrochés à l'enceinte.
- [Calculé] Aucune des dispositions cherchées à 10 obstacles ne descend sous 31 m de couloir ; 12 y arrivent.
- [Mesuré] Le contrôle accepte la première version, sans problème, pour le 5 pouces standard.
- [Mesuré] La vue en coupe de `drone-map render` oubliait les murs enterrés ou posés au ras du sol. Corrigé dans cette branche.

## Choix
Choix validés avec l'équipe du duel, par simu-dev.

| Choix | Raison | Si c'est faux |
|---|---|---|
| 12 obstacles : 6 contreforts et 6 croix, soit 6 paires | Le moins qui tienne la limite de couloir | Relâcher la limite, ou deux obstacles de plus |
| « Couloir » : bande libre d'un mètre de large | Le laser porte à 30 m : une fente plus longue ne donne aucun tir. Un drone n'y passe pas à l'aise | Des fentes plus fines restent plus longues : 35 m au mieux dans mes recherches |
| Obstacles sur toute la hauteur, 15 m | La limite tient à toutes les hauteurs de vol | L'équipe du duel mesure le temps pour se voir ; trop long, on baisse d'abord deux paires |
| Murs et obstacles de 50 cm, pied enterré de 50 cm | Aucun jour au sol | — |
| Départs et stands dans le fichier de mode, pas dans la carte | Conception | — |

## Places, en mètres, est et nord
| | Moitié ouest | Moitié est |
|---|---|---|
| Départ | 7 ; 22, nez à l'est | 57 ; 22, nez à l'ouest |
| Stand, 1 m de rayon | 22 ; 6 | 42 ; 38 |

Rien à moins de 3 m du centre d'un départ ou d'un stand ; rien au-dessus avant le filet, à 15 m.

## Étape 1 : arène grise, données seulement
- [x] Disposition cherchée par calcul : passage le plus étroit 3,12 m, plus long couloir 29,2 m, vérifié tous les 5 cm et tous les quarts de degré.
- [x] `maps/duel/arene.json`, acceptée par le contrôle.
- [x] Essais sur la carte construite (`map-core/tests/arena.rs`), chacun vu échouer : enceinte fermée, demi-tour à 1 cm près, passages, place libre des départs et des stands, couloirs, pas de vue entre les départs.
- [x] Drone lancé contre les quatre murs, le sol et le filet, jusqu'à 45 m/s et dans les coins : il reste dedans à 5 mm près (`map-check/tests/arena.rs`, vu échouer sans filet).
- [x] Duels de la machine dans l'arène (équipe du duel) : 20 sur 20 menés au bout, adversaire vu en 7 s dans la moitié des cas, 53 s au pire, aucun choc à plus de 2 m/s. Les obstacles gardent leur hauteur.

## Étape 2 : arène belle
- [x] Matière au choix pour une pièce ajoutée (`material` : `plaster` par défaut, `concrete`, `brick`, `steel`, `net`). Mêmes octets pour les cartes qui ne s'en servent pas.
- [x] Filet : matière nouvelle, à la fin de la table, rebond 0,1 et frottement 0,8 [supposé]. Solide pour le drone ; dans le jeu, mailles de 5 cm en fil de 3 mm [supposé], sans ombre. Vu dans Unreal : ciel visible, soleil dedans. Cadence pas encore mesurée. Sans `scripts/decors.sh`, il reste une plaque grise, sans ombre.
- [x] Deux moitiés reconnaissables par la matière : brique à l'ouest, enduit à l'est, même rebond et même frottement. Reste à les distinguer aussi par la forme.
- Le filet laisse passer le vent et la pluie depuis `cartes-vent-troncs` [Supposé] ; avant, c'était un toit plein.
- [ ] Fenêtres et obstacles bas, après les premiers duels de l'utilisateur.
- [ ] Cadence dans le jeu : 16,6 ms au 99e centile, avec les deux drones.

## Étape 3 : lampes
Nombres acceptés par simu-dev : 64 par carte, 8 allumées à la fois, portiques compris, sans ombre ; 1,0 ms par image au plus, lune comprise [supposé].

- [x] Carte : matière `lamp` pour une pièce ajoutée, 64 au plus. Mêmes octets pour les autres cartes.
- [x] 256 lampes au plus par carte, plafonniers compris, au générateur et à la lecture d'un paquet, sans exception par le nom.
- [ ] Jeu, après la fusion de `meteo-image` : les lampes de la carte partagent les 8 lumières de `ADroneNight`. Éteintes le jour. Plus loin, un point brillant qui n'éclaire pas. Puissance selon la surface de la lampe [supposé].
- [ ] Fondu court d'une lampe à l'autre. Essai : en vol rapide, l'intensité ne saute jamais d'une image à la suivante.
- [ ] Coût mesuré avec le drone et l'affichage, machine calme : 1,0 ms au plus.
- [ ] Puis 8 lampes au plus dans l'arène, identiques après un demi-tour.

## Points ouverts
- La limite de 30 m, les 3 m et la hauteur restent supposées, jusqu'aux dix duels de l'utilisateur.
- L'adversaire se trouve assez vite entre deux machines ; à revoir avec un vrai joueur.
