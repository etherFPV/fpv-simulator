# Arbres solides : afficher l'arbre qui correspond à la forme

Suite du temps 1 de `2026-12-28-cartes-arbres-solides.md`. Écrit et essayé le 28/12/2026 ; mesures de cadence à faire.

**But** : sur une carte avec `solid_branches`, ce que l'on voit d'un tronc est ce que l'on touche, à 5 cm près. Les autres cartes ne changent pas.

## Faits, lus dans le code
- `ADroneGeneratedMap::AddTrees` pose un arbre au sommet de chaque tronc debout. Il tire le modèle et le tour de la place du tronc : au hasard pour la forme solide.
- Les cimes ont les matières 21 à 26, dans l'ordre de la table `Trees` du jeu : Frene1, Frene2, Chene1, Chene2, Tremble, Pin. Chaque cime a sa place, son tour et son échelle dans le paquet.
- Les deux origines sont les mêmes : le sommet d'un tronc de 33 cm de rayon. L'échelle du jeu (rayon du haut / 33) et celle du générateur aussi.
- Le jeu ne connaît pas ces rangs : aujourd'hui il dessinerait la forme en gris, et un arbre au hasard par-dessus.
- `FindModel` et `Fits` ne conviennent pas : `Fits` compare des boîtes, et celle d'un arbre contient ses feuilles.
- Vérifié depuis, voir « Résultat » : le sens de l'axe y. Le paquet passe par `ToUnreal`, qui retourne y ; le modèle passe par l'import OBJ d'Unreal, qui peut le retourner ou non. S'il ne le fait pas, l'arbre est le miroir de sa forme : Frene2 penche de 3,8 m, l'écart irait jusqu'à 7,6 m.

## Règles
- Jamais d'obstacle invisible. Si un modèle manque, ou avec `DroneSim.Arbres 0`, la forme solide s'affiche, en écorce.
- Une forme dont le modèle est affiché ne se dessine pas : ni image, ni ombre.
- Le jeu ne tire un arbre au hasard que si la carte n'a aucune des six matières. Sinon, un tronc sans cime reste sans arbre : une retouche l'a voulu.
- Aucun changement dans le paquet, l'API C ni le générateur.

## Choix
| Choix | Raison | Si c'est faux |
|---|---|---|
| Le rang de la matière donne le modèle | Déjà dans le paquet, un maillage par modèle | Un champ de plus dans le format |
| `AddTrees` reçoit six listes de places, remplies par les cimes ou par le tirage actuel | Même code ensuite : niveaux de détail, ombre simple, réglage `DroneSim.Arbres` | — |
| Une matière absente de l'installation montre la forme en écorce (`Bois`) | On voit l'obstacle, même laid | — |
| Le sens de y se corrige à la fabrication (`arbres.py`), pas dans le jeu | Une échelle négative retourne les faces et complique l'ombre | Tour et échelle propres au modèle dans `ModelPlace` |
| Une petite carte d'essai avec l'option, `maps/tests/bois-solide.dsmap` | `petit-bois` reste le témoin sans option | — |

## Tâches
- [x] **D'abord le sens de y**, avant d'écrire l'affichage. Essai `DroneSim.Cimes` : pour chaque modèle, l'écorce du premier niveau de détail, comparée à la forme du paquet passée par `ToUnreal`. Le long de l'axe, l'écorce est à 5 cm au plus de la forme. À voir échouer avec y retourné.
- [x] Table `Looks` : six lignes `Bois` après le filet, avant la ligne des rangs inconnus.
- [x] `Build` : une cime va dans la liste de son modèle, avec sa place entière, et n'est pas dessinée si ce modèle est affiché.
- [x] `AddTrees` : prend les six listes ; le tirage au hasard ne sert que sans cime.
- [ ] Essai `DroneSim.Arbres`, complété :
  - avec l'option, autant d'arbres que de cimes, même place, même tour et même échelle à 1 mm et 0,1° près, et aucune forme de cime dessinée ;
  - `DroneSim.Arbres 0` : toutes les formes dessinées, aucun arbre ;
  - sans l'option : mêmes arbres, mêmes places qu'avant.
- [ ] Chaque essai vu échouer : modèle décalé d'un rang, tour oublié, forme laissée visible, forme cachée sans modèle.
- [ ] (vu de quatre places le 28/12/2026, sans la forme en transparence ni la boucle du club) Captures : un tronc vu de près au raccord et à mi-hauteur, forme en transparence sur l'arbre, pour les six modèles. Puis la boucle du club, avant et après.
- [ ] Cadence, machine calme, trois vols de 60 s : boucle du club sans l'option, puis avec. Limite inchangée : p99 de 16,6 ms, mesuré à 14,1 ms sans l'option. Attendu : pas d'écart, il y a autant d'arbres [supposé].
- [ ] Durée de pose au chargement, avant et après (60 à 94 ms aujourd'hui).

## Résultat, 28/12/2026
- Pas de miroir : l'import OBJ retourne y comme `ToUnreal`. Rien à changer dans `arbres.py`.
- Écorce à 3,2 cm au plus de la forme, pour 5 permis, au-dessus du raccord [Mesuré, premier niveau de détail]. En dessous, la forme est dans le tronc de la carte.
- Les contrôles prévus dans `DroneSim.Arbres` sont dans un essai à part, `DroneSim.Cimes`. Vus échouer : modèle décalé, tour oublié, forme laissée visible, forme cachée sans arbre.
- Reste : cadence et durée de pose, machine calme.

## Ce qui change pour le joueur
- Cartes sans l'option : rien.
- Carte qui l'active : les arbres changent de modèle et de tour, donc l'aspect change. L'empreinte, les records et les temps changent aussi, à cause de l'option elle-même.

## À ne pas oublier
- Aucune activation avant le calcul du vent : il prend les matières 21 à 26 pour des murs. Confié à l'équipe météo, groupe 6.
- Niveaux de détail : le bois allégé, vu à plus de quelques mètres, peut s'écarter davantage de la forme. Seul le premier niveau est contrôlé ; le drone est toujours assez près pour lui au moment du choc [supposé, à regarder en vol].
- La lisière autour de la carte reste une image, tirée des places des troncs : inchangée.
- La boîte du décor grandit avec les cimes. Seul l'essai de rendu s'en sert, pour placer sa caméra : ses captures de forêt changeront.
