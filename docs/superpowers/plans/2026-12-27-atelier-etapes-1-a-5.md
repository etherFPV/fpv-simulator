# Atelier de drones, étapes 1 à 5 : plan
- **But** : composer un drone pièce par pièce, voir poids, poussée et autonomie avec leur incertitude, puis le piloter dans le jeu.
- **Document** : conception « Atelier de drones », approuvée le 27/12/2026, sections 4 à 9, 11 à 13. En fin de plan : étape W2 de la conception « Tiny Whoop », sections 6.1 à 6.3 et 10. Règles de test : `docs/tests.md`.
- **Départ** : `main` à `85f74bf` ou après (dégâts fusionnés, API C version 8).
## Contraintes communes
- **Provenance** : chaque valeur porte `publie_mesure`, `fabricant`, `calcule`, `a_caler` ou `suppose`, et un `sigma`. Une valeur absente reste absente : jamais zéro, jamais inventée.
- **Seuils fixés ici, avant toute mesure.** Un essai raté est écrit dans l'étude ; ni seuil ni pièce ne changent pour le faire passer.
- **« Non calé »** : tout drone composé, tant qu'aucun vol publié ne le confirme. Aucune étape de ce plan ne retire cette mention. « Vérifié en simulation » veut dire « il vole avec Betaflight », pas « il est réaliste ».
- **Noms commerciaux** : catalogue local seulement, hors du dépôt. Ni dans le code, ni dans `extensions/`, ni dans les textes du jeu. Aucun logo, photo ou fichier 3D de marque.
- **Aucune mesure demandée à l'utilisateur** : il n'a pas de drone.
- `drone-spec` et `drone-calc` : ni E/S, ni horloge, ni thread. SI, `f64`, repère FLU.
- Le programme ne télécharge rien. Betaflight reste un processus séparé (GPL-3.0) : des valeurs de réglage citées, jamais de code. Un fichier produit ne se modifie pas à la main.
- Lots 0 et A à D : aucun fichier de `Plugins/`, `drone-cabi`, `drone-runtime`, `map-core` ou `map-cli`.
## Ce qui existe déjà, à ne pas refaire
| Existant | Usage ici |
|---|---|
| `drone-params` : format, contrôles, empreintes `params_blake3` et `damage_hash` | Seul propriétaire de `physics.toml`. Il manque un moyen de construire une fiche sans passer par un texte (tâche A1) |
| `drone-power` : `esc_current`, `advance_omega`, `loads`, `solve_bus`, `BatteryState` | Seules équations de moteur, d'hélice et de batterie |
| `doc-store` : révisions, verrou, conflit, historique ; refuse un dépôt git relié à un serveur | Fiches de drone |
| `content-id` : `ContentId`, `check_part`, extension réservée `local` | Identifiant `local/<id>` |
| `drone-headless vol --drone --reglages --dossier`, `hover.rs`, `scripts/vols.sh`, `scripts/isoler.sh` | Vol automatique |
| API C : `set_vehicle` (texte de `physics.toml`) et `start(settings, workdir)` | Suffisent pour un drone composé : **aucune fonction nouvelle** |
| Avant-vol : choix par identifiant, « manquant », « refusé », « non calé » ; champs `Mass` et `Cells` déjà affichables | À remplir pour les drones composés |
## Lots, ordre et partage
| Lot | Étape | Contenu | Dépend de | Fichiers partagés |
|---|---|---|---|---|
| 0 | — | Bancs et durées publiés, figés avant le calcul | rien | aucun |
| A | 1 | Fiches, masse, inertie, ligne de commande | rien | `drone-params` (ajout court), `Cargo.toml` |
| B | 2 | Moteur, hélice, batterie, autonomie, contrôles | 0, A | aucun |
| C | 3 | Fichiers produits, réglages, vol automatique | B | `drone-headless`, `scripts/vols.sh` |
| D | 4 | Deux premiers modèles | C | aucun |
| E1 | 5 | Drone composé dans l'avant-vol, pilotable | C | **`Plugins/DroneSim`, `Plugins/DroneUi`**, `scripts/unreal.sh` |
| E2 | 5 | Écran Atelier | D, E1 | **`Plugins/DroneUi`** |
| W2 | — | Air65 et Air75 | C | aucun |

- Chaque lot se fusionne seul et laisse `main` utilisable.
- **E1 et E2 : une seule branche ouverte à la fois sur `Plugins/`.** Leur tour vient après météo, aspect des cartes et modes de jeu (feuille de route). 0, A, B, C, D et W2 avancent en parallèle de tout cela, sans Unreal.
- Si le lot « rotations et traînée » change `drone-params`, le premier fusionné gagne ; l'autre se remet à jour. L'essai « tous les champs » de B2 signale un champ nouveau oublié.
## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Crate `hangar-cli`, programme `drone-hangar`, commandes en anglais | Même forme que `map-cli` et `drone-map` | Un renommage |
| Catalogue public inclus dans le programme, dans `hangar-cli/catalog/` | `etherfpv.base` refuse tout fichier qui n'est ni drone ni carte ; rien à installer | Un genre `part` dans les extensions |
| Catalogue local : `~/.local/share/drone-simul/catalog/`. Un identifiant déjà public y est refusé | Conception, section 4. Aucune pièce n'en cache une autre | — |
| Fichiers produits dans `~/.local/share/drone-simul/built/<id>/`, à côté de `drones/` | `drones/<id>/` appartient à `doc-store` | Un chemin |
| B assemble tous les champs physiques, C seulement les fichiers et le vol | `drone-power` travaille sur un `DroneParams` complet : l'autonomie en a besoin | — |
| Pas de `[damage]` pour un drone composé | Le document des dégâts le prévoit après la V1. Le jeu dit déjà « ne peut pas s'abîmer » | Un lot après la V1 |
| Air de la Terre seulement, passé en paramètre | `weather` existe, mais aucun écran ne choisit encore de monde pour l'atelier | Un appel à `weather::air` |
| Bancs du commerce contrôlés par `drone-hangar bench`, pas par `cargo` | Un visiteur sans catalogue local doit réussir tous les essais publics | — |
## Contradictions relevées
| Sujet | Constat | Choix de ce plan |
|---|---|---|
| Traînée des hélices | Règle approuvée `λ = 5,0·kf/D`, `kh = 58·kf/D²`, `kM = 4,6·kf`. Sur le drone TII, elle donne +47, −24 et +62 % face aux valeurs ajustées ensuite sur ses 24 vols [Calculé] | Règle gardée, étiquetée `a_caler`, `sigma` 0,5. Écart affiché. Le lot « rotations » ou l'étape 6 tranche |
| Étiquettes | La conception en a quatre ; les fiches livrées utilisent aussi `a_caler` | Cinq |
| Hélice sans banc | Atelier : refusée hors du domaine. Tiny Whoop, plus récent : banc d'un moteur voisin accepté, `suppose` | Accepté si le banc nomme son vrai moteur ; provenance forcée à `suppose` |
| Formule d'hélice | « Selon diamètre, pas et pales » : la formule n'est pas écrite | Similitude depuis une hélice proche (B1), refus ailleurs |
| Identifiant | Atelier : `a-z`, `0-9`, `_`, `-`. `content-id` accepte aussi `.`, `doc-store` aussi les majuscules | Règle de l'atelier, plus stricte, en plus de `check_part` |
| Carénés | Atelier : après la V1. Tiny Whoop : Air65 et Air75 après l'étape 3 | W2 ne bloque pas la V1 |
| Résistance de batterie 1S | Formule : 23 mΩ pour 300 mAh. Tiny Whoop : 40 à 80 mΩ | Valeur de la fiche si elle existe, sinon formule ; intervalle gardé dans W2 |
| Drone TII | Une fiche ajustée à la main est déjà livrée | L'atelier en compose une autre, `local/…`, et montre l'écart. Les trois fiches livrées et leurs empreintes ne changent pas |
## Points à surveiller à la relecture
1. **Cercle** : kf, kq, R_eff et I0 sortent du banc auquel on les compare. Seul le couple moteur-hélice mis de côté au lot 0 est une vraie prédiction. Le rapport distingue « ajusté sur ce banc » et « prédit ».
2. **Butée** : comparer un banc avec la limite de courant levée, sinon le courant à plein gaz est juste par construction (52,7 A sur la fiche de référence).
3. **Gaz d'un banc et commande moteur** : l'égalité est supposée, la courbe de l'ESC du banc est inconnue. L'écart à poussée égale est affiché à côté.
4. **kf constant** : sur les deux bancs déjà étudiés, il monte de 12 à 17 % entre bas et haut régime. Une erreur à mi-gaz est donc attendue.
5. **Pièce changée, réglages du pilote gardés** : le dossier Betaflight existant garde les siens. Le dire, ne jamais écraser.
6. **Texte d'une pièce ou d'un nom** : longueur bornée, une ligne, jamais interprété par le terminal ou l'écran.

## Lot 0 : sources figées (aucun code)
Fichiers : catalogue local `sources/`, et `docs/etudes/2026-12-27-atelier-sources.md`.
- [x] Relever à la main au moins **trois bancs moteur-hélice** publiés, de 5 pouces, dont deux avec régime. Deux sont déjà cités dans `docs/etudes/2026-12-27-calage-vols-reels.md`. Pour chacun : tension par ligne, gaz, courant et de quel côté il est pris, poussée, régime, date, licence.
- [x] Mettre de côté, **avant tout calcul**, un couple « même moteur, autre hélice ». Si aucun n'est trouvé, l'écrire : le critère « 15 % sur un couple non utilisé » reste « non vérifié », et les écrans ne parlent que d'ajustement.
- [x] Relever les durées de vol publiées du 5 pouces du commerce de la conception (section 11) : version exacte, capacité à 5 % près, façon de voler.
- [x] Valeurs dans le catalogue local. Dans l'étude : nombre de bancs, couple mis de côté désigné par un numéro, licences, et empreinte BLAKE3 du dossier de sources. Une empreinte différente plus tard veut dire que les sources ont changé.
- **Terminé quand** : empreinte écrite et enregistrée avant le premier commit du lot B.
## Lot A : fiches, masse, inertie (étape 1)
### Tâche A1 : construire une fiche physique
`rust/crates/drone-params/src/{lib,file}.rs` : `File`, `PropFile` et `RotorFile` deviennent publics.
```rust
impl DroneParams {
    /// Mêmes contrôles que `from_toml` ; calcule l'empreinte au lieu de l'exiger.
    pub fn build(file: File) -> Result<Self, ParamsError>;
}
```
- [x] `build_equals_from_toml` : chaque fiche livrée, relue comme `File` puis construite, égale `from_toml`, même `params_blake3`. Échoue si un contrôle ou un champ diffère.
- [x] `build_checks` : masse nulle refusée en nommant `body.mass_kg`. Échoue si `build` saute les contrôles.
### Tâche A2 : crate `drone-spec`
Dépendances : `serde`, `toml`, `serde_json`, `blake3`, `content-id`.
```rust
pub enum Src { PublieMesure, Fabricant, Calcule, ACaler, Suppose }  // de la plus sûre à la plus faible
pub struct Quantity { pub v: f64, pub src: Src, pub sigma: f64 }    // sigma relatif
pub enum Kind { Frame, Motor, Prop, Battery, Esc, Fc, Camera, Receiver, Payload }
pub struct Part { pub id: PartId, pub kind: Kind, pub params: BTreeMap<String, Value>, pub shape: Shape,
                  pub bench: Vec<Bench>, pub sources: BTreeMap<String, Source> }
pub struct Value { pub v: f64, pub src: Src, pub sigma: f64, pub source: Option<String> }  // clé TOML : `ref`
pub enum Shape { Box { size_m: [f64; 3] }, Cylinder { radius_m: f64, height_m: f64 } }
pub struct Bench { pub motor: PartId, pub prop: PartId, pub current: Side, pub rho_kg_m3: Option<f64>,
                   pub rows: Vec<Row>, pub held_out: bool }
pub enum Side { Bus, Motor }
pub struct Row { pub throttle: f64, pub volt: f64, pub amp: f64, pub thrust_n: f64, pub rpm: Option<f64> }
pub struct Sheet { pub schema: u32, pub name: String, pub from: Option<String>, pub placed: Vec<Placed>,
                   pub published_mass: Option<Value>, pub misc_kg: f64, pub yaw_motors_reversed: bool }
pub struct Placed { pub slot: String, pub part: PartId, pub pos_m: [f64; 3], pub rot_deg: [f64; 3] }
// Part::from_toml(&str), Sheet::from_json(&[u8]) -> Result<Self, SpecError> ; Sheet::to_json(&self) -> Vec<u8>
/// Fiche et pièces réunies ; son empreinte couvre aussi le contenu des pièces.
pub struct Assembly { /* privé */ }
impl Assembly { pub fn new(sheet: Sheet, find: impl Fn(&PartId) -> Option<Part>) -> Result<Self, SpecError>;
                pub fn hash(&self) -> [u8; 32]; }
```
Quatre moteurs `motor.rear_right`, `front_right`, `rear_left`, `front_left`, l'hélice sur chacun. Origine au châssis.
- [x] `unknown_field_is_refused`, `value_without_src_is_refused`, `unknown_source_is_refused` : l'erreur nomme pièce et champ. Échouent si un champ est ignoré ou complété.
- [x] `nan_only_in_bench` : `nan` dans `rpm` donne `None` ; dans `mass_kg`, refus. Échoue s'il devient un nombre.
- [x] `weakest_source_wins` : fabricant et supposé donnent supposé ; deux valeurs publiées combinées donnent « calculé ». Échoue si un calcul reste « publié ».
- [x] `hash_follows_parts` : 1 g de plus dans une fiche de pièce change l'empreinte du montage ; l'ordre des clés, non.
- [x] `hostile_text` : nom de 65 caractères, retour à la ligne ou séquence de terminal refusés.
### Tâche A3 : crate `drone-calc`, masse et inertie
```rust
pub struct MassProps { pub mass: Quantity, pub cg_m: [f64; 3], pub inertia_kg_m2: [[f64; 3]; 3], pub inertia_sigma: f64 }
pub fn mass(a: &Assembly) -> Result<MassProps, CalcError>;
pub fn boxes(a: &Assembly, cg_m: [f64; 3]) -> Vec<BoxShape>;   // une par pièce saillante, 32 au plus
```
« Câbles et divers » : masse publiée moins somme des pièces, répartie sur le châssis, étiquetée `suppose`. Elle reste la même quand une pièce change. Masse de pièce absente : formule de la section 6 si elle existe, sinon refus nommé.
- [x] `box_inertia` : pavé de 0,2 kg, 75 × 35 × 30 mm → 3,541667·10⁻⁵, 1,0875·10⁻⁴ et 1,1416667·10⁻⁴ kg·m², à 10⁻⁹ près en relatif. Même chose pour un cylindre et une masse déportée. Échoue si un axe est échangé ou si Huygens manque.
- [x] `rotated_part` : tourné de 90° en lacet, Ixx et Iyy s'échangent ; à 45°, Ixy n'est pas nul et l'inertie totale autour de z ne change pas.
- [x] `battery_mass_rule` : 6S 1,3 Ah sans masse → 194,4 g, `calcule`, `sigma` 0,15. Échoue si la capacité est lue en mAh.
- [x] `misc_survives_a_swap` : masse publiée 0,436 kg, pièces 0,400 → divers 36 g ; quatre moteurs plus lourds de 2 g → 0,444 kg.
- [x] `negative_misc` : pièces plus lourdes que la masse publiée → refus avec les deux nombres. Inertie `calcule` au mieux, même avec des masses publiées.
### Tâche A4 : `drone-hangar`
`rust/crates/hangar-cli/src/{main,catalog,workspace}.rs`, `catalog/*.toml`. Code 0 réussi, 1 refusé, 2 mauvaise commande, 3 incomplet.
```
drone-hangar parts [--kind K] | list             pièces et provenance ; drones composés
drone-hangar create ID --from MODELE             nouveau drone
drone-hangar edit ID --base-rev N EMPLACEMENT=PIECE…   tout ou rien ; --dry-run montre sans écrire
drone-hangar report ID [--rev N] | compare A B   rapport ; écarts entre deux rapports
Partout : --json, --workspace DOSSIER
```
Catalogue public du lot : une pièce générique par genre, toutes `suppose`, et le modèle `generic-5in`. `doc-store` : son message de refus parle des « cartes » ; le rendre commun.
- [x] `create_edit_report` : création, changement de batterie, rapport ; révision 2, masse changée de l'écart exact entre les deux batteries.
- [x] `edit_conflict` : `--base-rev 1` après la révision 2 → code 1, rien d'écrit. `edit_is_atomic` : deux changements dont un inconnu → aucune révision nouvelle.
- [x] `local_part_cannot_shadow` : pièce locale portant un identifiant public → refus qui nomme le fichier.
- [x] `bad_ids` : `A`, `a.b`, `../x`, 65 caractères → refus sans créer de dossier.
- **Choix faits en codant** : `Bench` porte aussi `volt_src`, comme l'exemple de la conception ; `MassProps` porte aussi `misc` et `inertia_src`. `publie_mesure` et `fabricant` exigent une source. Un banc porte `src` et `ref`, obligatoires, pour sa poussée, son courant et son régime. « Câbles et divers » se calcule une fois, à la création, et exige une masse publiée ; la fiche garde avec lui l'erreur des pièces déduites (`misc`, à la place de `misc_kg`), car les deux sont liées. Une fiche de pièce abîmée est nommée et ignorée ; un identifiant en double reste un refus. Incertitude de forme de l'inertie : 0,3 [Supposé]. `motor=` et `prop=` changent les quatre à la fois. Seuls les paramètres utiles à ce lot sont connus : le lot B ajoute les siens dans `Kind::bounds`.
- **Fin du lot** : `scripts/verifier.sh` → « Total rapide » sous 60 s ; `drone-hangar create essai --from generic-5in && drone-hangar report essai` affiche masse, centre de gravité, inertie, et l'étiquette de chaque ligne. Puis `scripts/verifier.sh complet`, relecture, fusion.
## Lot B : propulsion, autonomie, contrôles (étape 2)
### Tâche B1 : moteur et hélice d'après un banc
```rust
pub struct Drive { pub kv: Quantity, pub r_eff_ohm: Quantity, pub i0_a: Quantity, pub kf: Quantity, pub kq: Quantity, pub fitted_on: Origin }
pub enum Origin { Bench, NeighbourMotor, Similarity, Combined }
pub fn drive(motor: &Part, prop: &Part, benches: &[Bench]) -> Result<Drive, CalcError>;
pub fn replay(d: &Drive, bench: &Bench) -> Vec<BenchError>;  // écarts relatifs : poussée, régime, courant ; par ligne
```
- **Ajustement** : kf sur poussée et régime ; kq, I0 et R_eff sur courant et tension, moindres carrés relatifs. Un banc `held_out` n'est jamais lu ici.
- **Zone 20 à 40 % des gaz** : avec deux points au moins, elle compte ; sinon R_eff et I0 sont `calcule`, `sigma` 0,35.
- **Sans banc du couple** : moteur et hélice pris chacun sur leur propre banc, `Combined`. Hélice jamais essayée : similitude (kf en D⁴, kq en D⁵, proportionnels au rapport pas/diamètre) depuis une hélice de même nombre de pales, diamètre à 15 % et rapport pas/diamètre à 20 % près [Supposé] ; `calcule`, `sigma` 0,25 pour kf et kq. Hors de là : `NO_BENCH`, refus.
- **Moteur sans aucun banc** : 2,75 fois la résistance nominale, `suppose`, `sigma` 0,35 (milieu de l'intervalle 2 à 3,5 de la conception).
- [x] `recovers_synthetic_drive` : banc fabriqué avec kf 1,52·10⁻⁶, kq 1,76·10⁻⁸, R 0,18, I0 1,2 → valeurs retrouvées à 1 %. Échoue si le courant de bus est pris pour celui du moteur.
- [x] `bench_2207_full` : 23,1 V, valeurs du noyau → 31 177 tr/min, 1 652 g, 39,5 A, à 0,5 %. Même résultat que l'essai de `drone-power` : prouve l'emploi des mêmes équations.
- [x] `held_out_is_never_used` : changer toutes les lignes d'un banc mis de côté ne change aucun bit de `Drive`.
- [x] `far_prop_is_refused` : 31 mm depuis un 5 pouces → `NO_BENCH`, avec une pièce de remplacement si le catalogue en a une.
- [x] `missing_rpm` : banc sans régime → kf et R_eff `calcule`, jamais `publie_mesure`.
### Tâche B2 : fiche physique complète
```rust
pub struct Physics { pub params: DroneParams, pub constants: Vec<&'static str> }  // champs identiques pour tous les drones
pub fn physics(a: &Assembly, id: &ContentId, rev: u32) -> Result<Physics, CalcError>;
```
Règles de la section 6. Origine ramenée au centre de gravité. Moteurs et hélices nommés `a`, `b`… dans l'ordre des rotors. `sheet_blake3` : empreinte du montage. `provenance` : une entrée par champ calculé. Batterie sans résistance : `R0 = N·7/C`, `R1 = N·3,5/C` mΩ, C en Ah, `suppose`, `sigma` 0,35.
- [x] `every_field_has_a_source` : chaque nombre de `physics.toml` est dans `provenance` ou `constants`. Échoue si un champ est ajouté à `drone-params` sans que l'atelier le remplisse.
- [x] `sensitivity` : hélice plus grande → kf, inertie du rotor et traînée montent ; batterie plus grosse → masse monte, R0 baisse ; châssis plus grand → `cda_m2` et `c2` montent.
- [x] `battery_rule` : 6S 1,3 Ah → 32,3 et 16,2 mΩ. `renaming_a_part_keeps_records` : pièce renommée, même `params_blake3`.
- [x] `frame_shift` : tout le montage déplacé de 3 cm → mêmes grandeurs physiques à 10⁻¹² près ; seul `frame_origin_m` bouge.
### Tâche B3 : stationnaire et autonomie
```rust
pub struct Range { pub p05: f64, pub p50: f64, pub p95: f64 }
pub struct Steady { pub command: f64, pub omega: f64, pub bus_a: f64 }
pub fn steady(p: &DroneParams, air: &Air, thrust_n: f64, soc: f64) -> Option<Steady>;
pub enum Profile { Hover, Cruise, Freestyle, Race }
pub fn endurance(p: &Physics, air: &Air, profile: Profile, seed: [u8; 32]) -> Range;   // secondes
```
- Arrêt : 80 % de la capacité, ou moyenne sur 5 s sous 3,3 V par élément, sans la chute immédiate.
- 256 tirages selon les `sigma`, graine tirée de l'empreinte du montage : même fiche, même fourchette.
- Profils : table « part du temps, poussée/poids », moyenne verticale égale au poids. Promenade et freestyle `suppose`. Course : tirée des vols TII de **calage** seulement (CC BY 4.0), jamais des vols de contrôle.
- [x] `steady_matches_core` : sur les trois drones livrés, régime à 0,5 % de celui de `drone-core` en stationnaire. Échoue si l'électronique ou la chute de tension est oubliée.
- [x] `endurance_matches_core` : pack de 300 mAh pour rester sous 5 s d'essai ; écart avec le noyau sous 3 % en stationnaire, 5 % sur le profil freestyle.
- [x] `range_is_ordered_and_stable` : `p05 < p50 < p95` ; deux calculs identiques au bit ; `sigma` doublés → fourchette plus large.
- [x] `more_capacity_is_not_free` : de 1100 à 2200 mAh, la durée monte, mais moins que du double.
### Tâche B4 : contrôles
```rust
pub struct Finding { pub code: &'static str, pub slot: String, pub value: f64, pub limit: f64, pub suggest: Option<PartId> }
pub struct Findings { pub refusals: Vec<Finding>, pub warnings: Vec<Finding> }
pub fn check(a: &Assembly, p: &Physics, air: &Air) -> Findings;
```
Limites de la section 7, sans changement.
- [x] `trapped_builds` : une fiche piégée par refus (hélices qui se touchent, hélice dans le châssis, fixation, tension, poussée/poids 1,49, stationnaire à 71 % des gaz, moteur incliné, batterie à 16 g par élément et par Ah). Chacune refusée **pour sa seule raison** ; 1,50 et 70 % passent.
- [x] `warnings_do_not_refuse` : équilibre à 11 mm, Mach 0,71, hélice sans essai, drone caréné → avertissement et drone produit.
- [x] `suggestion_works` : la pièce proposée, une fois montée, supprime le refus.
### Tâche B5 : comparaison aux bancs publiés
`drone-hangar bench [--json]` : rejoue chaque banc du catalogue, limite de courant levée.

| Grandeur | Écart toléré, fixé d'avance (conception, section 12) |
|---|---|
| Poussée, plein gaz | 8 % |
| Régime, plein gaz, bancs qui le donnent, deux au moins | 5 % |
| Poussée, mi-gaz | 15 % |
| Courant, 20 à 40 % des gaz, bancs à deux points au moins dans la zone | 15 % |
| Poussée, couple mis de côté | 15 % |
| À poussée égale : courant et régime | affiché, sans seuil |

- [x] Banc synthétique public faux de 9 % en poussée à plein gaz : code 1 et ligne en cause nommée. Faux de 7 % : code 0.
- [x] Sans catalogue local : code 3 et « INCOMPLET : aucun banc publié », jamais une réussite.
- [x] Lancé sur les bancs du lot 0. Résultats, ratés compris, dans `docs/etudes/2026-12-27-atelier-bancs.md`.
- [x] Durées publiées : la fourchette recouvre-t-elle l'intervalle ? Version ou capacité différente : écart affiché, sans verdict.
- **Fin du lot** : `report` ajoute poussée/poids, courant maximal, gaz de stationnaire, quatre autonomies en fourchette et contrôles, en moins de 1 s. Un critère raté n'empêche pas la fusion : le rapport le dit, et l'étude donne la cause connue ou « cause inconnue ».
- **Choix faits en codant** : `drive`, `physics` et `check` reçoivent tout le catalogue, car il faut le KV des moteurs des autres bancs, la forme des hélices essayées et les pièces de remplacement. L'ajustement ne croit la commande de l'ESC qu'à plein gaz. `steady` et `endurance` reçoivent la fiche physique. `Physics` garde les quatre `drives`. Stationnaire contrôlé à mi-charge, poussée batterie pleine. Une hélice ne doit toucher aucune pièce, pas seulement le châssis. Profil de course : vols pilotés 13, 14, 17 et 18, seuls vols de calage sur le circuit de course. Durée publiée comparée à la main, hors du programme. **Critères de bancs : quatre ratés sur cinq**, laissés tels quels (étude des bancs).
## Lot C : fichiers produits et vol automatique (étape 3)
### Tâche C1 : réglages Betaflight de départ
`drone-calc/src/betaflight.rs` : `pub fn settings(a: &Assembly, p: &Physics) -> String;`
- Bloc requis identique à celui des fiches livrées, puis PID : valeurs d'usine de Betaflight 2026.12.2, lues avec `get` et notées avec leur source, multipliées par l'autorité du 5 pouces livré sur celle du montage (`poussée max × bras / inertie`, par axe), borné entre 0,7 et 1,3. Référence et règle : `suppose`. Ralenti d'usine, filtres d'usine : SITL n'a ni filtre RPM ni notch dynamique.
- [x] `required_block_is_shared` : bloc requis égal, ligne à ligne, à celui des trois `betaflight.txt` livrés. Échoue si l'un évolue seul.
- [x] `gains_stay_in_bounds` : autorité divisée par 10 puis multipliée par 10 → facteurs 1,3 et 0,7. Autorité égale → valeurs d'usine.
- [x] `yaw_direction` : sens des hélices inversé → `yaw_motors_reversed` et `spin` changent ensemble.
### Tâche C2 : `drone-hangar build ID`
Écrit `built/<id>/{physics.toml, betaflight.txt, report.json}` : dossier temporaire, puis renommage. Refus : l'ancien dossier reste intact, code 1.
```json
{ "schema": 1, "id": "local/essai", "rev": 2, "name": "…", "level": "calcule", "calibrated": false,
  "sheet_blake3": "…", "params_blake3": "…", "settings_blake3": "…",
  "mass_kg": {"v":0,"src":"…","sigma":0}, "cells": 6, "thrust_to_weight": {}, "max_current_a": {}, "hover_throttle": {},
  "endurance_s": {"hover":{"p05":0,"p50":0,"p95":0}}, "refusals": [], "warnings": [], "fields": [], "constants": [] }
```
- [x] `same_sheet_same_bytes` : deux productions, trois fichiers identiques à l'octet.
- [x] `built_file_is_accepted` : `DroneParams::from_toml` lit le fichier ; un chiffre changé à la main → refus d'empreinte.
- [x] `refused_build_keeps_the_last_one` : hélices trop petites → ancien dossier inchangé.
- [x] `never_calibrated` : aucun montage, même avec toutes ses valeurs publiées, ne donne `calibrated: true`.
### Tâche C3 : vol automatique
`drone-headless complet --partie plein|faible --drone F --reglages F --rapport F --dossier D` : « plein », `vol`, plein gaz et comparaison au calcul ; « faible », batterie entamée. Les deux volent en même temps, chacune dans son réseau isolé. `drone-hangar validate ID [--headless PROGRAMME]` produit, lance cette commande par `scripts/isoler.sh`, et écrit `validation.json` avec les empreintes de la fiche et des réglages.

| Phase | Critère |
|---|---|
| Stationnaire, rotations | Ceux de `drone-headless vol` : 0,3 m, régime à 6 %, taux à 5 % |
| Plein gaz, 1 s | Inclinaison sous 15°, puis retour à 0,3 m du point en 10 s [Supposé] |
| Batterie à 25 % de charge | Stationnaire de 5 s à 0,3 m, taux à 10 % [Supposé] |

**Vol comparé au calcul** : `report.json` donne, batterie pleine, la commande de stationnaire, puis le régime, le courant et la tension à plein gaz, immobile. Le vol doit les retrouver. Tolérances fixées le 28/12/2026 avant tout vol comparé, par raisonnement seul [Supposé] :

| Grandeur | Mesure en vol | Tolérance | Raison |
|---|---|---|---|
| Commande de stationnaire | Moyenne de 2 s, déduite du manche des gaz | 10 % | Régime déjà jugé à 6 % ; la commande suit le régime et la chute de tension, un peu plus vite que lui |
| Régime à plein gaz | Moteur le plus rapide, moyenne de 0,15 à 0,25 s après l'ordre | 8 % | Le drone monte déjà à 10 à 15 m/s : l'hélice, allégée de 10 à 15 % de son couple, tourne quelques % plus vite |
| Courant à plein gaz | Même fenêtre | 20 % | Même cause, 5 à 10 % de courant en moins ; reste de la mise en régime |
| Tension à plein gaz | Même fenêtre | 4 % | 20 % d'écart sur une chute de 5 à 10 %, plus la charge déjà prise et la chute lente, 1 à 2 % |

Ce contrôle vérifie la fabrication et la relecture : le calcul et le vol partent des mêmes données et de la même physique. Il ne dit rien de la justesse face à un vrai drone.

[Mesuré] le 28/12/2026, `generic-5in`, vrai Betaflight, tolérances inchangées ensuite : commande +0,2 %, régime +0,4 %, courant −14,1 %, tension −0,9 %. L'écart de courant est expliqué : centre de gravité 6 mm en avant, donc Betaflight ralentit les moteurs arrière (2 792 rad/s contre 3 010), environ −9 points ; montée à 10 m/s, −3 à −4 ; charge déjà prise, −1. Le calcul suppose les quatre moteurs à fond.

Drones faussés exprès, fiche et rapport remis d'accord sur l'empreinte (sinon le vol est refusé d'emblée), une seule série de vols :

| Défaut | Vu ? | Pourquoi |
|---|---|---|
| Poussée × 0,6 | oui | Commande de stationnaire +34 % |
| Résistance × 4 | oui | Les quatre grandeurs sortent, commande +45 %, courant −54 % |
| Traînée × 20 | **non** | Presque nulle pendant la fenêtre de mesure, à 10 m/s ; la montée tombe de 57 à 15 m, affichée mais non jugée |
| `kh` × 5 | **non** | Agit surtout en vol rapide de côté, que `complet` ne fait pas |
| Gains × 2, × 3, × 5 | **non** | Taux tenus. Tremblement en stationnaire, deux vols sains : 0,10 et 0,13 °/s ; gains × 3 : 0,14, × 5 : 0,14. Rien ne les sépare : mesure non gardée |

Batterie entamée sans toucher `drone-runtime` : capacité × 0,25 et tension à vide `E'(s) = E(0,25·s)`, exactement équivalentes.
- [x] `quarter_battery_is_equivalent` : même tension et même courant qu'une batterie complète à `soc` 0,25, à 10⁻⁹ près, pendant 30 s.
- [x] `stale_validation` : pièce changée après la validation → `level` revient à `calcule`. Échoue si l'étiquette survit.
- [x] `failed_flight` : faux `drone-headless` qui rend 1 → pas de `validation.json`, code 1.
- [x] `scripts/vols.sh` : un vol `complet` de `generic-5in`, dans un dossier de travail temporaire.
- **Fin du lot** : `scripts/verifier.sh complet` sous 300 s, avec la ligne « ✔ atelier ». Hors budget : retirer du doublon dans `vols.sh`, pas de seuil changé.
- **Choix faits en codant** : `settings(&DroneParams)`. Bloc requis lu dans le `betaflight.txt` du 5 pouces livré, donc jamais recopié. Tous les gains suivent le même facteur (P, I, D, D max, anticipation), réglages simplifiés coupés ; en lacet, couple des hélices à la place de poussée × bras. `report.json` : le même rapport que `report --json`, avec sa partie `flight`, et non la forme à plat ci-dessus. `level` : `calcule` ou `verifie_simulation` ; la preuve cite aussi la version du noyau, et un vol raté retire la précédente. Un dossier `built/<id>` est remplacé par deux renommages sous verrou ; coupé entre les deux, l'ancien reste sous `built/<id>.old` et le `build` suivant nettoie. **Plein gaz** : après 1 s, le drone lancé monte encore ; le point à tenir est celui où il cesse de monter, et les 10 s partent de la fin du plein gaz. `vols.sh` : vol `atelier` de 75 s, en parallèle des autres. **Preuve** : `validation.json` seul ; `report.json` dit toujours `calcule`, et `drone-hangar report` donne l'étiquette. Elle n'est écrite que si les fichiers produits sont encore, à l'octet, ceux qui ont volé. Dossier de vol vidé avant chaque validation, un seul vol à la fois par drone. **Batterie dans Betaflight** : ni nombre d'éléments ni alarmes dans `betaflight.txt`. [Mesuré] SITL lit 0 V et `battery_meter = NONE` : ces réglages n'auraient aucun effet. Tension et alertes viennent de la batterie simulée, dont la fiche donne les éléments. À ajouter si un correctif de SITL active un jour la batterie.
## Lot D : deux premiers modèles (étape 4)
- [ ] **D1, drone TII, public** : `tii-5in`, pièces dans `hangar-cli/catalog/`, source citée, `NOTICE` complété. Masse 870 g, moteurs 33,8 g, batterie 222 g, diagonale 215 mm publiés ; ordinateur, caméras et cage en charges `suppose`.
- [ ] **D2, 5 pouces du commerce, local** : fiche et pièces au nom réel dans le catalogue local. 436 g sans batterie. Côté public, `generic-5in` reste rond et `suppose`, sans nom ni source nommée.
- [ ] Pièces de rechange : deux hélices, deux moteurs et trois batteries (1100, 1480, 2200 mAh), une quinzaine de pièces au plus en tout.
- [ ] `tii_report` : tableau « composé / fiche livrée / publié » pour inertie, λ, kh, kM, poussée/poids (7,5 publiés), dans l'étude des bancs. L'inertie du calcul sera sans doute plus basse que la mesure en vol : ne pas déplacer les pièces pour la retrouver.
- [ ] `drone-hangar validate` réussit pour `tii-5in`, `generic-5in` et le modèle local, puis pour une hélice, un moteur et une batterie changés sur chacun.
- [ ] `grep -riE` des noms du catalogue local sur les fichiers suivis hors `docs/` : aucun résultat. La liste des noms est lue dans le catalogue local, jamais écrite dans le script.
- **Fin du lot** : `docs/atelier-de-drones.md` ne dit plus « ni code ni version utilisable » et donne les commandes.
## Lot E1 : drone composé pilotable (étape 5, `Plugins/`)
**Remplacé par `2026-12-28-atelier-ecran.md`** ; gardé pour mémoire.
Fichiers : `DroneSimFlight.h`, `DroneSimSubsystem.{h,cpp}`, `DroneUiSimBackend.cpp`, `scripts/unreal.sh`. `drone-hangar` est construit et copié avec la bibliothèque Rust.
```cpp
/** Ajouts à FDroneContent. 0 : inconnu, donc pas affiché. */
double Mass = 0; int32 Cells = 0;
/** Ajouts à IDroneSimFlight : relit les drones composés sans bloquer ; GetContents change quand c'est fini. */
virtual void RefreshLocalDrones() = 0;
```
- Liste : `drone-hangar list --json`, processus à part, à l'ouverture d'« Avant le vol ». Outil absent ou en échec : les drones livrés restent, une phrase le dit.
- Vol d'un drone `local/…` : `drone-hangar build` pendant le chargement, puis `set_vehicle(texte)` et `start(betaflight.txt, dossier)`. Rust contrôle l'empreinte. Dossier Betaflight propre à chaque drone, comme aujourd'hui.
- `settings_blake3` noté à la création du dossier. S'il diffère ensuite : « Tes réglages datent d'un autre montage », sans rien changer.
- [ ] `Catalogue` (essai Unreal existant, étendu) : composé affiché avec masse, éléments et « non calé » ; supprimé, il devient « manquant » et bloque le vol.
- [ ] `scripts/unreal.sh essai-atelier` : espace de travail temporaire, drone composé, vol automatique, puis batterie changée et second vol ; la masse affichée change. Échoue si le premier drone revole.
- [ ] Réglage du pilote modifié entre les deux vols : toujours là au second.
- [ ] Dégâts demandés : vol sans dégâts, avec le message existant.
- [ ] `essai`, `essai-petit`, `essai-reference` et `essai-menus` : mêmes résultats qu'avant.
## Lot E2 : écran Atelier (étape 5, `Plugins/DroneUi`)
**Remplacé par `2026-12-28-atelier-ecran.md`** ; gardé pour mémoire.
Fichiers : `DroneUiBackend.h`, `DroneUiModel.{h,cpp}`, `DroneUiFakeBackend`, `SDroneUi.cpp`, `fr.json`, `en.json`, essais du plugin. L'entrée `Workshop` existe déjà.
```cpp
struct FDroneUiFigure { FString Key, Text, Source; };           // valeur mise en forme, avec son étiquette
struct FDroneUiSlot { FString Slot; TArray<FString> Parts; int32 Mounted = 0; };
struct FDroneUiBuild { FString Id; int32 Rev = 0; FString Level; TArray<FDroneUiSlot> Slots; TArray<FDroneUiFigure> Figures;
                       TArray<FDroneUiMessage> Refusals, Warnings; };
struct FDroneUiWorkshopAsk { enum class EKind : uint8 { Copy, Try, Keep, Validate } Kind; FString Id, Slot, Part; int32 BaseRev = 0; };
virtual void AskWorkshop(const FDroneUiWorkshopAsk& Ask) = 0;    // copier, essayer une pièce, garder, valider
virtual TOptional<FDroneUiBuild> PollWorkshop() = 0;
```
Parcours : drones > pièces > rapport > essayer, avec les quatre actions. Changer une pièce montre l'effet par `edit --dry-run` ; « Garder » écrit la révision. Un drone livré se copie, il ne se modifie pas.
- [ ] `Atelier` : parcours complet sans impasse avec quatre actions ; un refus montre pièce, valeur, limite et remplacement ; « Essayer » absent tant qu'il y a un refus.
- [ ] `AtelierEtiquettes` : chaque valeur a sa provenance, chaque autonomie est une fourchette, « non calé » visible. Échoue si une valeur s'affiche seule.
- [ ] `AtelierConflit` : fiche changée ailleurs → message et relecture, rien d'écrasé.
- [ ] Outil bloqué 10 s : l'écran répond toujours, puis explique ; le processus est arrêté.
- [ ] Captures nuit et jour, texte à 150 %, regardées. `scripts/ui.sh essai` puis `captures` : tout réussi.
- **Terminé quand** : depuis l'accueil, on copie un modèle, on change l'hélice, on lit l'effet et on décolle, sans terminal.
## Étape W2 : Air65 et Air75 (après le lot C, catalogue local seulement)
- [ ] Recouper à la main les valeurs de la section 6.1. Le banc 0702 à 32 g n'est qu'un extrait : retrouvé et lu, il devient le banc retenu ; sinon, EX0802 à 22 000 kV (24,9 g, 3,68 A, 3,7 V), moteur voisin, donc `suppose`.
- [ ] Air65 : 17,25 g et batterie 8,4 g. Tolérances de la section 10 : gaz de stationnaire à 5 points de 35 % ; poussée et courant à 15 % du banc, à sa tension. Version 27 000 kV, jamais utilisée au calage : à 5 points de 30 %. Durée publiée de 4 min 30, gaz de 50 à 60 %, dans la fourchette.
- [ ] Air75 : 21 g et 12,4 ou 14,2 g ; 31 et 33 % de gaz à 5 points. Aucun banc de son hélice à 2 pales : « estimé », même si les gaz tombent juste.
- [ ] Résistance de batterie entre 40 et 80 mΩ, `a_caler`. Ralenti de 7 % et angle de 60° publiés. Trois boîtes par anneau ; avertissement « conduit non modélisé ».
- [ ] `drone-hangar validate` pour les deux. Mention du jeu : « calé sur banc » au mieux, et toujours « non calé en vol ». La fiche générique livrée ne change pas.
## Hors de ce plan
Comparaison aux vols TII (étape 6), serveur MCP (étape 7), aspect 3D et autres carénés (étape 8), `[damage]`, autres mondes, changement de drone sans revenir au menu.
## À trancher par l'utilisateur
Le serveur MCP de l'atelier (étape 7) reste-t-il dans la V1 ? La conception laisse la question ouverte. Rien ici n'en dépend : les commandes et `--json` serviront dans les deux cas.
