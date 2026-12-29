# Atelier 3D : forme des pièces (essai, puis proposition)

Les pièces du drone sont calculées depuis les fiches de `hangar-core`. Rien n'est relié au jeu.
Conception : `docs/superpowers/specs/2026-12-29-atelier-3d-design.md`.

```
cargo test
cargo run -- DOSSIER
blender -b -P rendu.py -- DOSSIER
```

Blender ne sert qu'aux images. Dans le jeu, Unreal reçoit les triangles.

## Proposition

- **Où** : un crate `drone-shape`, qui dépend de `drone-spec` et de `spade` (déjà dans le projet, par `parry3d`). Ni fichier, ni horloge. `drone-cabi` le donne au jeu. Le jeu redemande la forme quand un réglage change : aucun modèle 3D n'est livré.
- **Sortie** : une liste de morceaux. Chacun a son emplacement (`motor.front_left`, `arm.front_left`…), ses sommets en mètres (`f32`, FLU, repère du drone), ses triangles, une matière par triangle et son déplacement en vue éclatée. La couleur vient du thème, jamais de la forme.
- **Choix d'une pièce** : tous les morceaux d'un même emplacement s'allument ensemble. L'hélice est séparée du moteur, elle peut tourner.
- **Unreal** : même chemin que les cartes (`ADroneGeneratedMap::MakeAsset`). Les triangles sortent dans le sens direct vus du dehors ; la conversion reste à un seul endroit, côté jeu.

## Triangles, 5 pouces générique

| Morceau | Nombre | Chacun | Total |
|---|---|---|---|
| Moteur | 4 | 936 | 3 744 |
| Hélice à 3 pales | 4 | 604 | 2 416 |
| Bras | 4 | 396 | 1 584 |
| Entretoises, joues, tablette | 1 | 508 | 508 |
| Caméra | 1 | 456 | 456 |
| Charge | 1 | 456 | 456 |
| Plaque haute | 1 | 348 | 348 |
| Plaque basse | 1 | 264 | 264 |
| Batterie | 1 | 252 | 252 |
| ESC | 1 | 248 | 248 |
| Axe | 4 | 44 | 176 |
| Contrôleur | 1 | 92 | 92 |
| Récepteur | 1 | 36 | 36 |
| Support de la charge | 1 | 12 | 12 |
| **Drone** | | | **10 592** |

## Vérifié

- Chaque pièce de la fiche remplit exactement sa boîte ou son cylindre, à sa place et à son angle (écart sous 1 nm). L'hélice : diamètre et hauteur exacts, pas suivi le long de la pale.
- Chaque morceau est fermé, faces vers le dehors. Les pales poussent vers le haut dans leur sens de rotation.
- Les bras ne traversent pas l'ESC. Essais refaits en DeadCat à deux pales, et avec la batterie de 2 200 mAh et une caméra à 40°.
- Chaque essai a été vu en échec avec sa règle cassée.

## Mesures « supposé », absentes des fiches

- Bras : largeur 12 mm, épaisseur 5 mm, dessus au pied du moteur, vis du corps à (±29, ±17) mm. En X : boîte de 95,4 × 12 × 5 mm.
- Plaques de 2 mm. Platine du moteur : cercle des vis + 3,2 mm, soit 11,2 mm de rayon.
- Corde et épaisseur des pales : la fiche ne donne que le diamètre, le pas et le nombre de pales.

## À décider avec le calcul

1. **Platine du moteur.** Quatre vis sur un cercle de 16 mm ne tiennent pas dans un bras de 12 mm, ni même de 16 mm. La platine déborde donc de la boîte du bras. À compter dans le calcul (environ 1 g par bras, au bout), par un cylindre plat.
2. **Hélice posée 2 mm au-dessus du moteur** dans la fiche : l'axe qui les relie est dessiné, sans masse.
3. **Charge posée 17,5 mm au-dessus du châssis** : son support est dessiné, sans masse. Sinon, elle flotte.
4. **Corps du châssis** : il garde la boîte de la fiche (170 × 45 × 30 mm). La racine des bras y entre : ne pas compter deux fois cette matière.
