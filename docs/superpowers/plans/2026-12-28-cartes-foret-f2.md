# Forêt, étape F2 : feuillage, sol et brume

Conception : `2026-12-27-carte-poursuite-foret-design.md`, sections 5 et 7. Suite de `2026-12-28-cartes-foret-f1.md`.

**Terminée quand** : 400 arbres, 1080p, p99 ≤ 16,6 ms sur la 890M. L'essai de cadence passe en premier ; s'il échoue, on allège avant d'écrire le reste.

## Faits
- [Vérifié] ez-tree : code et feuilles MIT, écorces CC0 (ambientCG). `createGeometry(detail)`, qui allège un arbre sans changer sa silhouette, n'existe que dans la version 2.0.0 de son dépôt (commit `dcf309bd86bd`) ; npm en est à 1.1.0, sans elle.
- [Vérifié] Il tourne sous Node sans navigateur ni programme d'installation. Même graine, mêmes arbres, selon son journal des versions ; à contrôler par empreinte.
- [Mesuré] Triangles par arbre, bois et feuilles, trois niveaux de détail :

| Modèle | De près | Moyen | Loin |
|---|---|---|---|
| Frêne moyen | 20 000 | 5 846 | 2 524 |
| Chêne moyen | 13 806 | 4 034 | 2 186 |
| Tremble moyen | 7 200 | 2 066 | 884 |
| Pin moyen | 19 872 | 5 788 | 1 980 |

- [Calculé] 400 frênes, tous de près : 8 millions de triangles ; tous au loin : 1 million. Les niveaux de détail et l'image plate ne sont donc pas une option.
- Ses unités ne sont pas des mètres : un frêne moyen a 80 de haut pour 2 de rayon. À 0,35 m de rayon, il fait 14 m [Calculé].

- [Mesuré, 28/12/2026] Maquette, 431 arbres, 1080p, 3 vols de 60 s par cas. Carte graphique au 99e centile : 8,8 ms sans ombre du feuillage, 20 ms avec ombres à 40 m, dont 10,9 ms de calcul des ombres. Image au 99e centile : 26 à 32 ms et 63 à 81 ms. Limite non tenue dans les deux cas : sans ombre, 5 % des images attendent sans que la carte graphique travaille plus, cause inconnue. **Chiffres faussés** : au loin, les feuilles portaient la matière de l'écorce, opaque et moins chère. À refaire dans le jeu.
- [Mesuré] À 7 m, le bois d'un arbre fait 25 cm de rayon, 18 pour le tremble, contre 35 pour le tronc de la carte : arbre relevé de 2 à 2,5 m, tremble épaissi.
- [Mesuré, 28/12/2026] **Dans le jeu**, commit 70479c8, boucle du club, 1080p, sans synchronisation d'écran, machine calme, trois vols de 60 s par cas. Image au 99e centile, pire des trois vols : troncs seuls 7,5 ms ; arbres 11,9 ; ombre simple en plus 11,2 ; lisière en plus 14,1 ; horizon et seconde ceinture en plus 15,6. Limite de 16,6 ms tenue. Caméra sur le tracé : ni drone, ni affichage de vol, ni météo, ni Betaflight. Des images isolées à 25 à 37 ms (une à 61) existent même avec les troncs seuls, cause inconnue.
- [Mesuré] Pose de la carte au chargement : 60 à 94 ms selon la charge de la machine, dont 14 à 25 pour les arbres et 7 à 12 pour la lisière.

## Choix
| Choix | Raison | Si c'est faux |
|---|---|---|
| Le tronc de F1 reste l'objet solide, jusqu'à `clear_trunk_m` ; le houppier se pose au-dessus | Ce que l'on touche et ce que l'on voit restent les mêmes, sans nouveau calcul de choc | Proxy par modèle, à 5 cm du visuel |
| Le houppier est un décor du jeu, choisi par la clé de l'arbre ; il n'entre pas dans le paquet | Aucune empreinte ne change ; le module de carte n'est pas encore utilisable | Modules dans le paquet |
| Houppier traversable, sauf mention contraire à l'écran | Il est au-dessus de 7 m, loin du parcours | Grosses branches solides, comme le veut la conception : point ouvert |
| Six modèles : deux frênes, deux chênes, un tremble, un pin | Variété, et peu de lots à dessiner | — |
| Arbres fabriqués une fois et rangés comme les autres décors (`scripts/decors.sh`) ; Node ne sert qu'à la fabrication | Rien de plus dans le jeu | — |

## Tâches
- [ ] **Essai de cadence**, dans la maquette, hors du jeu : la boucle du club et ses 430 arbres, 1080p, sans VSync ni Lumen, vol de 60 s sur la ligne, machine calme. Cas : troncs seuls, arbres sans ombre des feuilles, arbres avec ombres proches.
- [x] Mesure dans le jeu, ligne `DRONESIM_RENDU` : troncs seuls, arbres, arbres avec l'ombre d'une forme simple (700 à 1 150 triangles), puis lisière en plus. Trois vols par cas, machine calme.
- [ ] Si p99 > 16,6 ms, réduire dans l'ordre de la conception : ombres du feuillage, feuilles, fougères, distance de vue. Noter chaque mesure, même mauvaise.
- [x] Image plate au loin : lisière autour de la carte, deux plans croisés par arbre (`scripts/lisiere.py`), jusqu'à 45 m du bois, 120 m avec l'horizon.
- [ ] Passage entre niveaux de détail sans saut visible : à regarder en vol.
- [x] Fabrication reproductible (`scripts/arbres.sh`) : versions et empreintes figées, rejouée à l'identique ; notice MIT livrée. L'écorce est la nôtre, celle d'ez-tree ne sert pas.
- [x] Sol de forêt, déduit des troncs (décision 61).
- [ ] Brume légère, et sol prolongé jusqu'à l'horizon (décision 50) éteint par défaut : 1 ms de marge seulement (décision 76). À revoir avec une mesure du jeu complet.
- [x] Vue dans le jeu : un arbre par tronc, réglage `DroneSim.Arbres`. Feuillage non pris en compte par le contrôle : écrit dans la fiche du générateur.
- [ ] Aspect manga : mêmes arbres, aplats et contours.
- [ ] `undergrowth` : fougères de 15 cm au plus, sans collision.
- [ ] Image et vol dans le jeu ; `scripts/verifier.sh complet` ; demande en brouillon.

## Points ouverts
- Grosses branches solides : utiles seulement si une branche passe sous 7 m.
- 4 000 arbres (F4) : à mesurer avec la même scène, sans rien promettre.
