# Générateur de cartes, étape 1 : plan

**But** : une carte de 10 portiques, écrite à la main dans un document, est générée deux fois à l'octet près, publiée, puis volée dans Unreal.

**Document** : conception du générateur de cartes, approuvée le 27/12/2026, sections 4 à 6, 9, 10 et 13. Règles de test : `docs/tests.md`.

## Contraintes communes
- `map-core` : calcul pur, ni horloge ni réseau. Trigonométrie par `libm` seulement, vérifiée par Clippy.
- Même document, mêmes octets. Dates dans le journal seulement.
- Le dossier de travail est hors de tout dépôt git qui a un dépôt distant.
- Toute donnée reçue est contrôlée ; un champ inconnu est refusé.

## Décisions prises pour cette étape
| Décision | Raison | Si c'est faux |
|---|---|---|
| Le plugin affiche directement la géométrie de `decor.dscol`, lue par Rust. Ni `scene.bin`, ni importeur dans l'éditeur | Le visuel et la collision sont ici les mêmes ; ils ne diffèrent qu'à l'étape 2 | Affichage à refaire à l'étape 2, prévu de toute façon |
| `drone-map put` remplace le document entier ; les petites opérations viennent avec l'étape 4 | Elles servent aux agents | Rien à défaire |
| Pas de champ `modules_lock`, `overrides`, `constraints` : refusés comme inconnus | Mieux qu'un champ accepté sans effet | Champs facultatifs à ajouter |
| Processus séparé et limite de 8 Gio à l'étape 4 | Une carte plate tient en quelques kilo-octets | Aucun risque avant l'accès par des agents |
| Le sol dépasse la carte de 50 m | Le drone ne tombe pas au bord | Une constante |

## Points à surveiller
1. Deux objets superposés, chacun acceptable, trop fins ensemble.
2. Document modifié entre lecture et écriture : `REV_CONFLICT`, rien d'écrasé.
3. Paquet abîmé, fichier en trop, lien symbolique : refus clair.
4. Portique incliné ou tourné : la barre visible et le passage compté doivent coïncider.
5. Coupure pendant la publication : jamais de paquet partiel sous son nom définitif.

### Tâche 1 : limite de finesse commune, dans `dscol`
`Scene::check_cost() -> Result<(), DscolError>` : au plus 256 petits triangles par case de 25 cm alignée sur le monde, toutes instances posées ; 2 millions de triangles distincts, 10 millions posés, 100 000 instances. Erreurs `TooDense { objects, count }` et `TooMany { what, count, max }`. Appelée par `Scene::from_bytes` et avant chaque écriture. `Mesh::densest` disparaît.
- [x] Deux nappes acceptées seules, refusées superposées, avec leurs deux objets.
- [x] Une même nappe fine acceptée à l'échelle 10, et sa rotation donne le même verdict.
- [x] Temps mesuré : 0,5 s pour 9,6 millions de triangles posés.

### Tâche 2 : `doc-store`
Révisions en fichiers jamais modifiés, verrou `flock` (5 s puis `Busy`), écriture confirmée sur disque, journal JSONL.
`Store::open(root)`, `create(id, bytes, why) -> rev`, `head(id)`, `read(id, rev)`, `commit(id, base, bytes, why) -> rev`, `list()`.
- [x] Deux écritures sur la même base : une seule gagne, l'autre reçoit `Conflict { head }`.
- [x] Identifiant piégé et lien symbolique refusés ; dossier dans un dépôt git distant refusé.

### Tâche 3 : `map-core`
`Document::{from_json, to_json}`, `build(&Document, Quality) -> Build { id, scene, course, objects }`, `objects(keys)`. Couche `terrain.flat`, portiques, drapeaux, haies, points de contournement.
- [x] Conversion vers `course.json` : toutes sortes d'éléments, objet franchi deux fois, `waypoint` retiré, `finish` recalculé.
- [x] Pour des portiques tournés et inclinés : l'ouverture laisse passer, les barres sont dehors.
- [x] Même document, mêmes octets ; empreinte de référence figée.
- [x] `ENGINE_MISMATCH`, `ID_COLLISION`, élément hors de la carte, `waypoint` en ligne d'arrivée.

### Tâche 4 : `map-format` et `drone-map`
Paquet : `manifest.json`, `decor.dscol`, `objects.json`, `course.json`, `validation.json` (`not_validated`), `ATTRIBUTIONS.json`. `Package::{read, write}` vérifie toutes les empreintes.
Commande : `create`, `list`, `get`, `put`, `engine-update`, `generate`, `publish`, `verify`.
- [x] Publier deux fois le même contenu réussit ; un autre contenu donne `VERSION_EXISTS` ; un aperçu donne `NOT_FINAL`.
- [x] Un octet changé, un fichier en trop ou absent : `verify` refuse.

### Tâche 5 : API C et plugin
API v4 : `load_map` reçoit l'empreinte attendue ; `open_package`, `package_view`, `close_package`. Acteur `ADroneGeneratedMap`, option `-DroneCarte=<paquet>`, « carte non contrôlée » à l'écran.
- [x] Empreinte fausse refusée depuis le C.
- [x] `scripts/unreal.sh carte <paquet>` et `essai-carte` : carte créée, générée deux fois à l'identique, premier portique franchi, choc à moins de 1 cm de la surface visible.
- [x] Acteur solide ajouté à la main : vol refusé, avec son nom.

### Suites de la relecture
- [x] Paquet reçu d'ailleurs : 1 000 portiques et 10 000 passages au plus, objets à moins de 10 km ; ouverture sans recherche répétée.
- [x] Une commande refuse un dossier dont le document porte le nom d'une autre carte.
- [x] Carte générée abîmée : refaite. Carte publiée : jamais remplacée. Liens symboliques refusés.
- [x] Options sans effet refusées ; dépôt relié à un serveur mieux reconnu, avant toute création de dossier.
- [ ] **À régler à l'étape 2** : la limite de finesse ne compte que les petits triangles. 1 000 haies de 50 m superposées passent, alors qu'un pas de vol prend alors 9 ms au lieu de 1 ms. Borner aussi les grands triangles qui coupent une même case.
