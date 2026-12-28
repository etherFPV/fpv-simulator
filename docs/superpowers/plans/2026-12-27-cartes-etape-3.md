# Générateur de cartes, étape 3 « Contrôle » : plan

**But** : le tracé d'un parcours est calculé, contrôlé pour un drone donné, dessiné, puis volé en entier par un pilote automatique avec le vrai Betaflight. Tout parcours piégé est refusé pour la bonne raison.

**Documents** : conception du générateur de cartes, sections 5 à 8, 11 et 13 ; conception de l'intérieur, section 5.4, pour les seuils du 65 mm. Règles de test : `docs/tests.md`.

## Contraintes communes
- Calcul pur : ni thread, ni horloge, ni fichier. Trigonométrie par `libm`. Même entrée, même rapport, même image.
- Le contrôle lit la géométrie de collision publiée et la vraie fiche du drone. Les drones sont « non calés » : le rapport le dit.
- Chaque problème nomme l'élément, l'endroit, la valeur mesurée et la valeur permise.
- Un seuil vient de la conception, qui les donne tous « à caler ». Aucun n'est changé pour faire passer une carte.
- « Contrôlé » n'est écrit que si aucune erreur n'est trouvée.

## Interfaces
```rust
// map-format : le rapport appartient au format du paquet (validation.json).
pub enum Level { Error, Warning }
pub enum Check { Empty, Length, Opening, Clearance, PassageClearance, GroundClearance, Overlap, Spacing,
                 Turn, Hidden, OutOfView, StartGround, StartSpace, Duration, Cable, OutsideMap }
pub struct Problem { check: Check, level: Level, object: String, position_m: [f64; 3],
                     measured: f64, allowed: f64, unit: String, message: String }
pub struct Report { rules: String, profile: String, drone: CheckedDrone, conditions: String,
                    lap_m: f64, lap_s: f64, problems: Vec<Problem>, omitted: u32,
                    free_flight: bool, map_hash: String }
impl Report { pub fn passed(&self) -> bool }
Package::validated(origin, scene, course, objects, report) -> Result<Package, PackageError>
// Package::new ne change pas et reste « not_validated ».

// map-check
pub struct Drone { .. }                      // taille, poussée et vitesse tirées de la fiche
impl Drone { pub fn new(p: &DroneParams) -> Result<Drone, DroneRefused> }
pub struct Checked { pub report: Report, pub line: Line }
pub struct Line { pub points: Vec<Point>, pub passes: Vec<Pass>, pub approach: Vec<Point> }  // un tour, ses passages, l'arrivée depuis le départ
pub struct Point { pub position_m: DVec3, pub direction: DVec3, pub curvature: DVec3, pub along_m: f64, pub speed_mps: f64, pub time_s: f64 }
pub fn check(document: &Document, build: &Build, drone: &Drone) -> Checked;

// map-render
pub enum View { Plan, Section { z_m: f64 }, Iso { azimuth_deg: f64 }, Fpv { pass: usize } }
pub fn default_views(build: &Build, checked: &Checked) -> Vec<View>;
pub fn sheet(document: &Document, build: &Build, checked: &Checked, views: &[View], title: &str) -> Result<Vec<u8>, RenderError>; // PNG

// map-cli, workspace.rs
Workspace::check(&self, id, rev: Option<u32>, drone: &DroneParams) -> Result<(u32, Document, Build, Checked)>
Workspace::render(&self, id, rev: Option<u32>, drone: &DroneParams) -> Result<Vec<u8>>   // PNG
Workspace::publish(.., drone: Option<&DroneParams>)   // erreur : VALIDATION_FAILED
```

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Deux crates nouvelles, `map-check` et `map-render` | `map-core` garde peu de dépendances et peut changer en même temps | Déplacer des fichiers |
| Rayon du drone calculé depuis ses boîtes et hélices ; la classe de seuils en découle | Vraie taille du drone choisi | Rayon fixe de la conception |
| Limite d'accélération : la plus petite du profil et de la poussée du drone, moins 20 % de réserve [supposé] | Un drone à pleine poussée ne se dirige plus | Une constante |
| Le tracé suit l'axe de chaque portique, et prend le virage le plus doux des deux côtés | Simple à prévoir pour l'auteur ; deux portiques alignés donnent une ligne droite | Autre direction dans une fonction |
| Durée demandée plus courte que le tracé, de plus de 10 % : erreur ; plus longue : avertissement | On peut voler moins vite, jamais plus vite que les limites. La conception ne prévoit qu'un avertissement | Un niveau à changer |
| Deux passages de suite à moins d'un diamètre de drone : erreur [supposé] | Aucun tracé n'existe entre eux | Une constante |
| Ouverture en pente : la hauteur qui reste au-dessus du sol, mesurée tous les 25 cm sur la largeur, doit garder l'ouverture minimale | Le milieu peut être libre et un coin sous terre ; aucun seuil nouveau | Une constante |
| Un portique qui en traverse un autre, ou à moins de 10 cm dans le même plan [supposé] : erreur, même hors du parcours | Objets presque confondus, et coûteux au contact | Une constante |
| Publier sans `--drone` reste permis, « non contrôlé » ; avec `--drone`, une erreur bloque | Vol libre et cartes d'essai | Rendre l'option obligatoire |
| Le vol d'essai suit le tracé à 70 % de la vitesse estimée, en mode Angle, sans tourner le nez | Ce mode s'arrête à 60°, juste l'inclinaison que demandent les 2 g du profil standard. À 100 %, le pilote automatique touche un portique : la vitesse estimée n'est pas prouvée | Fait le 28/12/2026 : pilote en mode Acro, à 100 % |
| Figure : entre deux passages, si l'un plonge à 45° ou plus, ou s'ils sont opposés et l'un au-dessus de l'autre [supposé] | Le document n'a pas de champ pour la dire | Un champ dans le document |
| Le départ n'est libre que dans une boule autour du drone posé ; la montée au-dessus est contrôlée comme le reste | Une plaque au-dessus du départ arrête le drone | Une constante |
| Tout portique traversé par le tracé est contrôlé, même absent de `passes` | Un oubli ne rend pas l'ouverture plus large | Avertissement au lieu d'une erreur |
| La sorte d'un objet vient de sa couche, jamais de son nom ; une pièce ajoutée est un obstacle | Un nom ne doit pas adoucir une règle | Un champ dans le document |
| Le jeu dit toujours « non contrôlée » | L'API ne connaît pas le drone quand le paquet s'ouvre | Un appel qui compare les empreintes, dans une version suivante de l'API |

## Erreurs trouvées dans la conception
1. La section 7 fait de « portique suivant visible » un avertissement, la section 11 veut un « portique caché » refusé. Choix : caché à 1 s, avertissement ; encore caché à 0,6 s, la limite du profil expert, erreur dans les deux profils.
2. Le paquet publié perd les points de contournement : `verify` ne peut pas « refaire le contrôle », il vérifie seulement que le rapport est intact.
3. Le tableau de la section 7 ne vaut que pour un 5 pouces. Ceux du 65 mm sont dans la conception de l'intérieur ; ceux du 75 mm et du 7 pouces n'existent pas.
4. `constraints` est décrit, mais le document ne l'accepte pas encore : aucune contrainte à appliquer ici.

## Points à surveiller
1. Virage serré caché entre deux points du tracé, ou poteau plus mince que le pas.
2. Mur entre le départ et le premier portique : le tour peut être bon et le départ impossible.
3. Longueur énorme (10 000 passages) : refus, jamais de blocage.
4. Dessous de table, porte, fenêtre : marge réduite seulement si l'objet entoure vraiment le tracé.
5. Le même portique franchi deux fois, dans les deux sens.

### Tâche 1 : rapport dans `map-format`
- [x] Paquet « validé » relu ; rapport qui contient une erreur mais se dit validé, refusé ; anciens paquets identiques à l'octet.

### Tâche 2 : drone et tracé, `map-check`
- [x] Tailles et poussées des trois fiches. Tracé lisse qui passe au centre des portiques, dans le bon sens, du bon côté des drapeaux et au-dessus des haies.
- [x] Vitesse : jamais au-dessus de la limite d'accélération, retrouvée sur un cercle connu.

### Tâche 3 : contrôle
- [x] Un parcours piégé par règle, chacun refusé pour sa seule raison ; le même sans le piège est accepté.
- [x] Même rapport à chaque passage ; carte de 300 × 200 m en moins de 5 s.

### Tâche 4 : images, `map-render`
- [x] Plan avec échelle, nord, noms, vitesse en couleur, problèmes numérotés ; coupe, vue isométrique, caméra de vol. Quatre vues en moins de 5 s.

### Tâche 5 : `drone-map check`, `render`, `publish --drone`
- [x] Verdict sur les trois cartes livrées, dont les fichiers ne changent pas : `anneau-10` passe pour les deux 5 pouces ; `bando` refusé, le tracé traverse le hangar et un câble ; `piece` refusée pour les trois drones.

### Tâche 6 : vol du parcours contrôlé
- [x] `drone-headless parcours CARTE` : tous les passages, dans l'ordre et le bon sens, sans choc, avec le vrai Betaflight. Ajouté au contrôle complet.

### Tâche 7 : vol libre et relecture
- [x] Vol libre déclaré par zéro tour et aucun passage ; départ toujours contrôlé.
- [x] Corrections de la relecture, chacune vue en échec en cassant la règle.

### Fin
- [x] `scripts/verifier.sh complet`.
