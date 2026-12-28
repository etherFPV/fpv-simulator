# Terrain d'école

Carte des cinq leçons de pilotage (`docs/superpowers/plans/2026-12-27-modes-vague-1.md`, lot E).

- Paquet livré : `extensions/etherfpv.base/data/maps/terrain-ecole/1.0.0.dsmap`. Leçons : `extensions/etherfpv.base/data/lessons/`.
- 150 × 150 m, sol plat. Départ au sud, en (65, 15), face au nord : 135 m libres devant.
- Rien à moins de 22 m du départ : le premier repère est à 22 m, le premier portique à 43 m, le préau à 30 m.
- Cinq portiques de 4 × 3 m, tous les 15 m, sur une ligne à 25 m à l'est du couloir, ouverture au ras du sol. Ils se passent vers le nord ; le retour se fait par l'est.
- Repères de distance : bornes de 50 cm tous les 20 m depuis le départ, à 10 m de chaque côté du couloir, de 20 à 120 m.
- Un préau derrière le départ donne l'échelle. Il porte aussi les bornes : le générateur n'accepte pas de pièce ajoutée au terrain nu.

`drone-map check` avec `5inch-6s` (non calé), règles 1.1.0 : accepté, aucun problème ; tour estimé 236 m, 23,6 s, 10 m/s au plus.

Vols de `drone-headless parcours` avec le vrai Betaflight, même drone, un tour. Le pilote d'essai a changé le 28/12/2026, pas le contrôle :

| Pilote | Allure | Passages | Choc | Temps | Écart au tracé |
|---|---|---|---|---|---|
| ancien | 0,7 | 6 sur 6 | aucun | 36,5 s | 0,28 m |
| ancien | 1 | 6 sur 6 | aucun | 25,9 s | 0,34 m |
| nouveau, 3 vols | 1 | 6 sur 6 | aucun | 23,6 s | 0,08 m |

Pas encore volée dans Unreal, ni avec le drone école, qui n'existe pas encore. Couleurs et hauteurs des bornes : supposées, à revoir en jeu.
