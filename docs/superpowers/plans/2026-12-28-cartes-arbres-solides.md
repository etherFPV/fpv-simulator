# Arbres solides au-dessus de 7 m

Conception : `2026-12-27-carte-poursuite-foret-design.md`, section 5. Approuvé par simu-dev le 28/12/2026 (décision 65). À écrire après la fusion du feuillage (`2026-12-28-cartes-foret-f2.md`).

**But** : ce que l'on voit d'un arbre se touche. D'abord la suite du tronc, puis les branches d'au moins 5 cm de diamètre [supposé].

## Faits
- Au-dessus de `clear_trunk_m` (7 m), le jeu pose un arbre que le drone traverse, tronc compris.
- [Mesuré] Par modèle, à l'échelle 1 : 47 à 67 branches d'au moins 5 cm, 158 à 451 tronçons ; la plus basse est à 2 m au-dessus du sommet du tronc.
- [Mesuré, F1] Coût des chocs avec environ 400 troncs : 20 µs au contact pour 150 permis, 9 µs en vol pour 60.
- Un maillage du paquet porte une matière, et le jeu affiche déjà un modèle à la place des objets de certaines matières (fûts, pneus, tuyaux).

## Règles
- Sans `solid_branches`, ou à `none` : mêmes octets qu'avant.
- Même graine, mêmes octets. Un arbre refusé ne renomme pas les autres.
- La limite du calcul de vol ne change pas. Si elle n'est pas tenue, l'option reste éteinte sur la boucle du club.
- Ni le contrôle, ni ses seuils ne changent.
- Le jeu ajoute ses arbres en image seulement si la carte ne contient aucune des six matières d'arbre.

## Choix
| Choix | Raison | Si c'est faux |
|---|---|---|
| `solid_branches` : `none`, `trunk` ou `branches` | Les deux temps se livrent et se mesurent séparément | Une seule valeur de moins |
| Le haut de l'arbre est un objet à part, posé au sommet du tronc | Six maillages partagés, mis à l'échelle ; le tronc et sa clé ne changent pas | Un objet de plus par arbre : à fondre avec le tronc, soit 30 maillages |
| Six matières nouvelles, une par modèle, à la fin de la table | Le jeu sait quel arbre afficher, sans changer le format des paquets | Un champ de plus dans le format |
| Modèle, tour et échelle tirés de la clé de l'arbre par le générateur | Unreal ne tire plus rien : ce qu'on voit est ce qu'on touche | — |
| Formes calculées par `arbres.py` et rangées dans `map-core`, avec leur empreinte et la notice MIT | Le générateur ne dépend ni de Node, ni d'Unreal | — |
| Tronc : prisme à 8 faces le long de sa vraie courbe, jusqu'à 5 cm de diamètre | Au plus 5 cm d'écart avec l'image, comme le veut la conception | Plus de faces |
| Branches : 4 faces, deux tronçons au plus | Quelques centaines de triangles par modèle [à mesurer] | Plus de tronçons là où l'écart dépasse 5 cm |

## Tâches
**Temps 1 : la suite du tronc**
- [x] Essais, chacun vu échouer : option absente, mêmes octets ; une cime par tronc debout, aucune sur un tronc couché ; même modèle après le déplacement d'un portique lointain.
- [x] `arbres.py` écrit les formes dans `map-core/src/tops.rs`, d'après le squelette d'ez-tree, et refuse un écart de plus de 5 cm avec l'écorce du modèle. Mesuré : 3,3 cm au pire, 11 à 26 points par arbre. `arbres.sh` refuse une table différente de celle du dépôt.
- [x] Couche `vegetation.forest` : `solid_branches` (`none` ou `trunk` à ce temps), six matières après le filet, objets `<arbre>/cime`. Une retouche de l'arbre emporte sa cime.
- [x] Le couloir reste libre sur toute la hauteur de la forme : au besoin, un autre tour, puis un autre modèle ; sans solution, pas d'arbre. Rayon demandé de 0,2 m au moins : plus fin, des cartes sont refusées car trop denses.
- [ ] Jeu, plan `2026-12-28-cartes-arbres-solides-affichage.md` : le modèle affiché vient de la matière. Un essai avec ces matières (aucun arbre ajouté) et un sans (un arbre en image par tronc).
- [ ] Coût du calcul de vol, machine calme : au contact et en vol, contre les limites de F1. Durée de l'examen de la carte, avant et après.
- [ ] Vent : il se calcule autour des objets solides. Mesurer sa durée et sa mémoire avec 430 cimes de plus, et comparer le vent sous les arbres, sans et avec l'option. Il tient déjà compte d'un sous-bois : rien ne doit compter deux fois.
- [x] Un drone lancé contre un tronc à 8 m le heurte ; sans l'option, il passe (`map-check/tests/tops.rs`).
- [ ] Boucle du club : option allumée si le coût tient ; tracé refait ; 4 vols de trois tours sans choc.
- [ ] Le jeu dit que la carte a changé et garde l'ancien record sans l'effacer. Fait par simu-dev : `drone-profile` écarte déjà l'ancien record, reste à vérifier que le joueur le voit.

**Temps 2 : les branches d'au moins 5 cm**
- [ ] Mêmes essais, mêmes mesures, avec `branches` ; un drone lancé contre une grosse branche la heurte.
- [ ] Fiche de la carte : branches fines et feuilles restent traversables, écart connu avec le réel.

## Points ouverts
- Une branche réelle de moins de 5 cm arrête aussi un drone de cette taille : seuil à revoir quand le coût sera connu.
- Lisière autour de la carte : image seule. Le drone la traverse ; elle est hors de la carte.
