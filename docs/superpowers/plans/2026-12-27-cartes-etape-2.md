# Générateur de cartes, étape 2 « Bando » : plan

**But** : une carte avec un bâtiment abandonné, un terrain bruité et des câbles est générée, retouchée, publiée puis volée dans Unreal. Le nombre d'objets affichables à 60 images/s est mesuré.

**Document** : conception du générateur de cartes, approuvée le 27/12/2026, sections 4 à 6, 10 et 13. Règles de test : `docs/tests.md`.

## Contraintes communes
- `map-core` : calcul pur, trigonométrie par `libm` seulement. Même document, mêmes octets.
- Tirage au sort par objet : `BLAKE3(graine, couche, clé, usage)`. Un objet ne dépend jamais de l'ordre des autres.
- Positions arrondies au millimètre. Champ inconnu refusé.
- Écart entre ce qui se voit et ce qui se touche : 5 cm au plus.

## Décisions prises pour cette étape
| Décision | Raison | Si c'est faux |
|---|---|---|
| Le plugin affiche toujours la géométrie de `decor.dscol`, habillée de matériaux | Écart nul entre visuel et collision pour murs, dalles et sol ; pas d'importeur à écrire | `scene.bin` et importeur à faire avec les premiers modules |
| Tirage direct par BLAKE3, sans ChaCha | Quelques nombres par objet ; une dépendance de moins | Remplacer une fonction |
| Câble en parabole, coupé en segments à moins de 1 cm de la courbe | Se confond avec la chaînette pour un câble peu détendu | Une formule |
| Terrain en tuiles de 64 m, maille de 2 m | Affichage découpé, collisions légères | Deux constantes |
| `expect` est rempli par `drone-map` à l'écriture quand il est absent | Personne ne calcule une empreinte à la main ; retirer `expect` vaut `override_rebase` | Commande dédiée à l'étape 4 |
| Version du générateur : 1.1.0 | Un nouveau matériau change les octets de toutes les cartes | `engine-update` existe déjà |

## Points à surveiller
1. Portique ou poteau sur une pente : ni flottant, ni enterré au point de boucher l'ouverture.
2. Deux bâtiments qui se touchent, à des hauteurs de sol différentes.
3. Retouche dont l'objet a disparu ou changé : gardée, signalée, publication refusée.
4. Bâtiment immense ou travées minuscules : refus clair, jamais de blocage.
5. Câble mince : visible à l'écran, sinon le drone heurte un obstacle invisible.

### Tâche 1 : limite de finesse, grands triangles
`Scene::check_cost` refuse aussi trop de grands triangles qui traversent une même case de 25 cm. Seuil fixé par mesure pour tenir 1 ms.
- [x] 1 000 haies de 50 m superposées refusées, et nommées ; les mêmes, écartées, acceptées.
- [x] Le plus gros décor permis reste contrôlé en moins de 2 s.
- [x] Règle recopiée dans la section 8 du noyau.

### Tâche 2 : couches et terrain `terrain.noise`
`Layer { id, content: LayerContent }`, une forme de paramètres par générateur. Bruit à plusieurs octaves, aplati sous les bâtiments et le départ.
- [x] Même graine, mêmes octets ; autre graine, autre relief ; amplitude respectée.
- [x] Sol plat sous un bâtiment et au départ ; aucun trou entre deux tuiles.
- [x] Portique sur une pente : ses montants touchent le sol des deux côtés, l'ouverture reste libre.

### Tâche 3 : `building.bando`
Trame de poteaux, dalles trouées, murs pleins, percés ou absents, escaliers. Clés : `hangar/e1/t3_0/nord`.
- [x] Ajouter un étage ou une travée ne renomme ni ne change les autres objets.
- [x] Une baie ouverte laisse passer le drone ; un mur plein l'arrête.
- [x] Toute ouverture fait au moins 1,5 m, limite du contrôle standard.
- [x] Deux bâtiments qui se chevauchent sont refusés.

### Tâche 4 : `cable.span`
Suite d'ancrages, flèche, rayon, poteaux facultatifs.
- [x] Hauteur au milieu égale à la hauteur prévue, à 1 cm.
- [x] Un câble est un seul objet, quel que soit son nombre de segments.

### Tâche 5 : retouches
`overrides` : `remove`, `move`, `replace`, `add`. `drone-map objects ID` liste clé, empreinte et position.
- [x] Chaque opération appliquée ; déplacer le bâtiment ne crée aucun conflit.
- [x] Objet changé ou disparu : retouche non appliquée, signalée par `generate`, publication refusée par `CONFLICT`.

### Tâche 6 : affichage et mesure
Câbles affichés, couleurs par matériau, carte `maps/tests/bando.json`, `scripts/unreal.sh essai-bando` et `rendu`.
- [x] Vol d'essai : un mur et un câble touchés à moins de 5 cm de la surface visible.
- [x] Vol de caméra de 60 s dans un bando de 2 000 objets visibles, sortie 1080p : p99 mesuré, budget écrit dans la conception.

Mesuré le 27/12/2026 sur Radeon 890M, 2 169 objets, 1080p : médiane 6,4 ms, p99 8,0 ms, budget 16,6 ms. Une image isolée à 70 ms, pendant qu'un autre programme compilait : à revoir machine au repos.

### Tâche 7 : réalisme
Première partie, les matériaux. Tous viennent de Poly Haven, sous licence CC0.
- [x] `scripts/decors.sh` : télécharge les images dans `Content/Decor/` (ignoré par git), contrôle taille et empreinte, puis crée les matériaux dans Unreal. Rien de téléchargé n'est publié dans le dépôt.
- [x] Béton `concrete_layers_02` et enduit `damaged_plaster` en 2K, sol `rubble` en 1K.
- [x] Coordonnées de texture calculées au chargement, en mètres, selon l'axe dominant de chaque face : une seule lecture par image, et le relief dans le bon sens.
- [x] Sans ces fichiers, les couleurs unies restent et la carte se vole pareil.
- [x] Essai : le haut d'une image reste en haut d'un mur, sur ses deux faces.

Seconde partie, les objets : fûts, pneus et tuyaux, demandés par l'utilisateur le 27/12/2026.
- [x] Réglage `props` de `building.bando` : part des travées meublées. Objets posés sur un sol plein, hors des murs et du milieu des ouvertures ; conduites sous plafond, avec des tronçons tombés.
- [x] Modèle 3D affiché à la place de la forme simple, choisi par le rang du matériau. Au-delà de 5 cm d'écart entre les boîtes, la forme simple reste affichée.
- [x] Mesuré : 4 677 objets, 1080p, p99 7,7 ms.

Suite possible : liste classée dans `docs/etudes/2026-12-27-realisme-du-bando.md`.

### Relecture indépendante (27/12/2026)
1 défaut critique, 3 importants et 7 mineurs, tous corrigés :
- câbles superposés comptés dans la limite de finesse ;
- grandes cartes ordinaires acceptées, et contrôle trop long distingué d'un décor trop dense ;
- génération arrêtée dès 100 000 objets ;
- départ refusé entre deux bâtiments de hauteurs différentes ;
- câble enterré, champ répété et ajout sous un nom déjà généré refusés ;
- `essai-bando` accepté sans modèles 3D, `decors.sh` en échec s'il s'arrête en route.
