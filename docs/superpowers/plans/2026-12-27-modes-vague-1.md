# Modes de jeu, vague 1 : plan
**But** : contre-la-montre avec chronomètre exact, records et fantôme, vol libre, puis cinq leçons. Le premier lot se joue seul.

**Document** : conception « Modes de jeu », approuvée le 27/12/2026, étapes 1 à 5. Compléments : dégâts (section 8, records), météo (section 9), interface (sections 4.2 et 7). Règles d'essai : `docs/tests.md`.

**Départ** : `main` après la fusion des dégâts réalistes (faite, 85f74bf) et de la météo (API C version 9). Ce plan a été écrit sur la copie `travail/meteo` à 8e7b105 : la tâche 0 revérifie.
## Contraintes communes
- Sans mode chargé, rien ne change : mêmes états physiques au bit près, mêmes journaux.
- `drone-rules` : calcul pur, ni horloge, ni fichier, ni thread, ni allocation dans `step`. Unités SI, ENU, `f64` ; temps de jeu en nanosecondes (`u64`).
- Rust décide, Unreal affiche. Aucune règle, aucun record, aucun calcul de temps en C++.
- La boucle à 1 kHz ne touche jamais le disque. Les records s'écrivent sur un autre thread.
- Aucune mesure demandée à l'utilisateur, qui n'a pas de drone. Seuils supposés : étiquetés dans les fichiers. Aucune dépendance externe nouvelle.
- Chaque essai est vu échouer une fois, en cassant la règle citée. Un essai rapide dure moins de 5 s ; avec Betaflight, il porte `#[ignore]`.
## Ce qui existe et sert tel quel
`drone-course` (tracé, `Gate::crossed`, `map_hash`) ; `Sim` (`TickOutput::impulse`, `Phase`, `Reset` désarmé) ; le catalogue de `drone-runtime`, avec un genre de plus ; `doc-store` (révisions jamais réécrites, verrou, renommage) ; `drone-headless parcours`, qui vole déjà un tour réel ; les menus, déjà dessinés (`EDroneUiMode`, `HasTimeTrial()`, `FDroneUiVerdict`) ; `ADroneOsd`.
`GateWatch` et `DS_EVENT_GATE` restent : ils signalent **tout** portique croisé, et les vols d'essai s'en servent. `drone-rules` ne juge que le passage **attendu**.
## Contradictions relevées
| Conception | Constat | Correction choisie, la plus petite |
|---|---|---|
| Seul le scénario `calme` est accepté, et `weather = "calme"` en contre-la-montre | Section 9 : une autre météo donne un record non classé. Les menus offrent déjà sept météos | `weather = "any"` pour course et vol libre. `calme` reste imposé aux leçons et nécessaire au classement |
| `world = "etherfpv.base/terre"` | Aucun genre « monde » au catalogue | Nom réservé, égal à `Environment::default()`. Autre milieu : non classé ; autre `world` dans un fichier : refus |
| `title` dans le fichier de mode | Le titre est déjà dans `extension.toml`, seul affiché | `title` retiré du fichier : champ inconnu, donc refus |
| Liste des conditions d'un record | Oublie les dégâts | Ajout du réglage et, s'il est actif, de `damage_hash()` |
| « La version du journal augmente » | La météo a ajouté une balise sans changer la version ; les anciens journaux se lisent | Même méthode : balises nouvelles, version 2 gardée |
| Ralentissement décidé pendant le tour | Il n'est pas dans le journal ; un rejeu ne classerait pas pareil | Le retard est donné aux règles et écrit au journal |
| `game_command` : commencer, recommencer, quitter | Un essai commence au décollage, un tour à la ligne : « commencer » ne sert à rien | Deux commandes |
| Aides : « pas seulement Angle » | `FcReport` ne lit que `ANGLE` | Champ `assisted` : modes 1, 2, 3, 6, 11, 46, 47 et 56 de `msp_box.c` |
| Conseil de la leçon 1 « Baisse les gaz avant d'armer » | Rien n'est compté avant le décollage | `arming_reasons` le dit déjà à l'écran. Conseil mesuré de la leçon : l'atterrissage trop rapide |
| `fail` d'une étape | Sens non précisé | **Une** condition vraie suffit à échouer |
| Portique manqué en leçon 5 | C'est un événement, pas une mesure | `gate_margin_m` devient négatif pour un portique manqué |
| Menu : « Tours : {tours} » | Le mode est une session libre (`laps = 0`) | Texte changé : « Session libre, départ à la ligne » |
| `terrain-ecole`, `ecole-5p` | N'existent pas | Lot E ; la carte est commandée à simu-card, qui tient le générateur |

## Lots, ordre et parallèle
| Lot | Livraison | Touche `drone-cabi` ou `Plugins/` | Attend | En parallèle avec |
|---|---|---|---|---|
| **A. Chrono jouable** | tâches 1 à 4 | **oui** (tâche 4) | météo fusionnée | B |
| **B. Profil** | tâche 5, crate nouvelle | non | rien | A, D, P |
| **P. Pilote** | tâche 6, déplacement et atterrissage | non | A (`drone-headless`) | B, C, D |
| **C. Records et fantôme** | tâches 7 et 8 | **oui** | A et B | D, P |
| **D. Moteur de leçons** | tâche 9 | non | A | B, C, P |
| **E. Leçons jouables** | tâches 10 à 12 | **oui** | C, D, P, carte de simu-card | rien |

- Une branche et une copie sous `travail/` par lot. **Une seule branche ouverte à la fois touche `drone-cabi` ou `Plugins/`** : aspect des cartes, A, C, E se suivent. A et C ne sont jamais ouverts ensemble.
- Dans A, les tâches 1 et 2 n'ajoutent que du Rust hors de ces dossiers : elles peuvent commencer pendant qu'une autre branche tient l'API.
- `drone-runtime` : A, puis C. `drone-rules` : A, puis D. API C : chaque lot A, C, E prend **le numéro libre suivant** au moment de sa réunion avec `main` (10 si l'aspect ne l'a pas pris).
- Commande de la carte `terrain-ecole` : à envoyer dès le début de A, car c'est le seul délai extérieur.
## Points de relecture
Une relecture par lot, demande GitHub en brouillon dès ce moment. **1**, après la tâche 2 : format et machine d'états, avant de les brancher. **2**, fin de A : coût de la boucle, rejeu, réapparition par interrupteur. **3**, fin de C : clé des records, coupure pendant l'écriture. **4**, fin de E : textes, conseils, seuils affichés comme supposés. B, P et D : relecture courte avant fusion.
## Tâche 0 : revérifier après les fusions
- [x] `DS_API_VERSION`, dernier `DS_EVENT_*`, dernière balise du journal (25, météo), taille du point de reprise. Trouvé : 9, 14, 25, 320 mots ; devient 10, 15, 28, inchangé.
- [x] `Session::start_in`, `Worker::obey`, `PoseSample.weather`, `Fly(Drone, Map, Weather, Damage)` ont la forme supposée ici. Oui.
- [x] Noter le `map_hash` d'`anneau-10` et les durées de `verifier.sh` : elles servent de départ. `cfa3db3f…4b0d` ; durée : `travail/mesures.csv`.
# Lot A : contre-la-montre jouable, chronomètre exact
## Tâche 1 : plan d'un passage, dans `drone-course`
Fichiers : `rust/crates/drone-course/src/{gate,lib}.rs`, `tests/crossing.rs`.
```rust
/// Le plan de l'objet, coupé même hors de ses limites. Écarts depuis le centre.
pub struct PlaneCrossing { pub t: f64, pub forward: bool, pub left_m: f64, pub up_m: f64 }
impl Gate {
    pub fn plane_crossed(&self, p0: [f64; 3], p1: [f64; 3]) -> Option<PlaneCrossing>;
    /// Distance au bord de l'ouverture, négative dehors. `None` pour un drapeau ou une haie.
    pub fn edge_distance(&self, left_m: f64, up_m: f64) -> Option<f64>;
}
```
`crossed` s'écrit avec `plane_crossed`, sans changer un résultat.
- [x] Essai `plane_crossing_tells_where` : portique de 2 m, coupé à 1,5 m à gauche et 0,2 m en haut : `crossed` rend `None`, `plane_crossed` rend ces écarts à 1e-12 près, dans les deux sens et incliné à -90°. Échoue si gauche et droite sont inversées.
- [x] Essais existants inchangés. `nix-shell --run "cd rust && cargo nextest run -p drone-course"` : tous réussis.
## Tâche 2 : crate `drone-rules`, course et vol libre
Fichiers : `rust/crates/drone-rules/{Cargo.toml, src/{lib,mode,game,race}.rs, tests/{format,timing,rules}.rs, examples/cout.rs}`, `rust/Cargo.toml`. Dépendances : `content-id`, `drone-course`, `glam`, `serde`, `toml`, `blake3`, `arrayvec`.
```rust
pub enum Kind { Race, Free }                     // Lesson : tâche 9
pub enum FlightMode { Any, Angle, Acro }
pub struct Setup { map, drone, weather: Option<ContentId>, flight_mode: FlightMode }  // None : « any »
pub struct Mode { pub id: ContentId, pub kind: Kind, pub ranked: bool, pub setup: Setup, pub laps: u32, pub ghost: bool, /* … */ }
impl Mode {
    /// Identifiants courts résolus dans `extension`. 64 Kio au plus.
    pub fn from_toml(text: &str, extension: &str) -> Result<Self, ModeError>;
    /// Règles seulement : ni textes, ni ordre des champs, ni commentaires.
    pub fn rules_blake3(&self) -> String;
}
pub enum Device { Other, Radio, Gamepad }        // Other : clavier ou essai, jamais classé
/// Ce que la boucle a reçu, tel qu'écrit au journal.
pub struct Pilot { armed, assisted, angle, switch_up: bool, device: Device, blocks: u32 }
pub struct Motion { position: DVec3, velocity: DVec3, attitude: DQuat }
pub struct Tick<'a> { flying: bool, state: &'a Motion, impulse: f64, pilot: &'a Pilot }
pub struct Body { mass_kg: f64, radius_m: f64 }
pub enum Flight { Acro, Assisted }
pub struct Reasons(pub u32);                     // SLOWED, FROZEN, DAMAGE, WEATHER, WORLD, DEVICE, MODE
pub enum GameEvent {
    Armed, ArmBlocked(u32), Disarmed, Takeoff, Crash { speed_mps: f64 }, Respawn, LapStart { at_ns: u64 },
    Gate { pass: u32, lap_ns: u64, margin_m: Option<f64> }, GateMissed { pass: u32, left_m: f64, up_m: f64 },
    Lap { number: u32, ns: u64, flight: Flight, device: Device, unranked: Reasons, three: Option<Three> },
}
/// Série des trois derniers tours, jugée sur les trois : `Assisted` si un seul l'est, réunion de
/// toutes les raisons, `Other` si l'appareil a changé.
pub struct Three { pub ns: u64, pub flight: Flight, pub device: Device, pub unranked: Reasons }
pub type Events = ArrayVec<GameEvent, 16>;
pub enum Request { Respawn }
impl Game {
    pub fn new(mode: Arc<Mode>, course: Arc<Course>, body: Body) -> Result<Self, GameError>;
    pub fn step(&mut self, tick: &Tick, out: &mut Events) -> Option<Request>;
    /// Oublie la dernière position, annule le tour et la série.
    pub fn respawned(&mut self);
    /// Milieu, météo ou dégâts changés : le tour en cours est annulé.
    pub fn conditions(&mut self, unranked: Reasons);
    pub fn lost(&mut self, late_ns: u64);        // retard rattrapé par un ralentissement
    pub fn frozen(&mut self);
    pub fn view(&self) -> GameView;              // Copy : prochain passage, tour, temps, prêt, chocs, vitesse max
}
```
Règles à respecter, toutes dans la conception, sections 5 et 6 :
- Temps de jeu = pas calculés en phase `Flying`, plus la fraction `t`. Pause et gel gardent la dernière position ; seule une réapparition l'efface.
- Après un passage dans un pas, le suivant se cherche sur le **reste** du segment.
- Choc : `impulse / mass_kg > 2` m/s. Un tour continue après un choc.
- Course : désarmé puis vitesse < 0,1 m/s pendant 0,5 s : `Request::Respawn`. Vol libre : de même, seulement après un choc depuis le dernier armement. Une seule demande par réapparition.
- Trois tours : consécutifs, sans réapparition entre eux ; l'état de la série (`Three`) vient des trois tours, jamais du dernier seul. Ralenti : plus de 20 ms de retard cumulé dans le tour [Supposé].
- `kind = "lesson"` ou `"challenge"` : refus « demande une version plus récente du jeu ». Carte sans passage et mode `race` : `GameError::NoCourse`.
Essais :
- [x] `lap_time_is_exact` : trajectoire circulaire connue à 10 m/s, portique tous les quarts : chaque tour à moins de 2 µs du temps calculé. Échoue si la fraction du pas est ignorée (écart jusqu'à 1 ms).
- [x] `ten_thousand_crossings` : graine fixe, 10 000 passages, vitesses de 1 à 80 m/s, un tiers à l'envers, un tiers hors ordre : aucun oubli, aucun de trop. Échoue si le sens n'est pas comparé.
- [x] `two_gates_in_one_step` : deux portiques à 3 cm, 80 m/s : deux événements, instants croissants ; dans l'ordre inverse, un seul.
- [x] `pause_and_freeze_cost_nothing` : 10 s en pause, puis 3 s de gel : même temps à 1 ns près ; un portique franchi au premier pas après la pause compte ; un gel donne `FROZEN`, une pause non.
- [x] `respawn_never_validates` : portique entre le lieu du choc et le départ : aucun passage, série de trois interrompue. Échoue si `respawned` garde la position.
- [x] `assisted_for_one_step_marks_the_lap` ; `slowdown_of_21_ms_is_unranked_19_is_not` ; `keyboard_is_never_ranked`. Réunis dans `a_series_keeps_the_faults_of_each_lap` et `conditions_unrank_and_a_change_cancels_the_lap`.
- [x] `three_laps_keep_every_fault` : un tour assisté, un ralenti, puis un tour Acro propre : le dernier `Lap` est Acro et sans raison, sa série est `Assisted` avec `SLOWED` ; trois tours propres de plus : série Acro sans raison. Échoue si la série reprend l'état du dernier tour. Dans `a_series_keeps_the_faults_of_each_lap` (aide, appareil) et `slowdown_of_21_ms_is_unranked_19_is_not`.
- [x] `missed_gate` : à 1,9 largeur : `GateMissed` ; à 2,1 : rien ; drapeau et haie : jamais. Le passage attendu ne change pas.
- [x] `lowering_the_switch_respawns_once` : en course, une demande ; en vol libre sans choc, aucune ; avec choc, une.
- [x] `format` : les deux modes livrés se lisent ; tableau de 60 fichiers faux (champ inconnu, `title`, `schema = 2`, identifiant impossible, `laps` négatif, 65 Kio), tous refusés sans plantage. Changer une valeur change `rules_blake3` ; changer un commentaire, non.
- [x] `no_alloc` : 10 000 pas avec tours et portiques, aucune allocation, même méthode que `weather/tests/no_alloc.rs`.
- [x] `examples/cout_regles.rs budget` : 1 000 portiques, p99 0,25 µs pour 10 permis (machine partagée). Retiré de `verifier.sh` après relecture : le coût du pas entier le couvre.
Commande : `scripts/verifier.sh`, attendu : réussi, 60 s au plus. **Relecture 1.**
## Tâche 3 : règles dans la boucle, le journal et le catalogue
Fichiers : `drone-runtime/src/{catalog,watch,session,journal,pose,lib}.rs` et leurs essais ; `drone-bf-link/src/status.rs` ; `drone-headless/src/{main,course}.rs` ; `extensions/etherfpv.base/{extension.toml, data/modes/{contre-la-montre,vol-libre}.toml}`.
```rust
// catalog.rs : genre "mode", un fichier TOML ; l'identifiant interne doit être le nom du contenu
pub fn mode(&self, id: &ContentId) -> Result<Mode, CatalogError>;
// status.rs
impl FcStatus { pub fn assisted(&self) -> bool; }
// watch.rs : FcReport { …, pub assisted: bool }
// session.rs
pub trait RcSource { /* … */ fn device(&self) -> Device { Device::Other } }
pub struct GameSetup { pub mode: Arc<Mode>, pub course: Arc<Course> }
pub struct Start { pub weather: Option<Arc<Weather>>, pub game: Option<GameSetup> }   // remplace le paramètre météo de `start_in`
// `Session::reset` recommence ; quitter un mode : une autre session.
pub enum EventKind { /* … */ Game(GameEvent) }
pub struct Snapshot { /* … */ pub game: Option<GameView> }
// pose.rs : PoseSample { …, pub game_ns: u64 }, interpolé ; jamais entre deux réapparitions
// journal.rs
pub const GAME: u8 = 26;      // mode (texte TOML), course (JSON), au premier pas du journal
pub const PILOT: u8 = 27;     // `Pilot`, à chaque changement seulement
pub const LATE: u8 = 28;      // retard en ns
impl Replay<'_> { pub fn poll_game(&mut self) -> Vec<(u64, GameEvent)>; }
```
- `Worker` appelle `Game::step` après `Sim::advance`. `Request::Respawn` passe par `obey(SimCommand::Reset)` : le journal la contient, le rejeu suit le journal et **ignore** la demande des règles.
- `Reset`, `Restarted` et calcul impossible appellent `respawned`. Un changement accepté de météo, de milieu ou de dégâts appelle `conditions`.
- Dégâts actifs, météo autre que `calme`, milieu autre que la Terre : raisons calculées ici, une seule fois. Aucune météo vaut `calme` : le vol est le même au bit près.
- Un journal commencé en plein essai ne rejoue les événements qu'à partir de la réapparition suivante : l'écrire dans la doc de `poll_game`.
- `drone-headless parcours CARTE.json --mode contre-la-montre` : affiche les tours donnés par les règles et les compare aux passages déjà suivis. `rejeu FICHIER --carte CARTE.json` : rejoue dans le vrai décor et compare les événements de jeu à ceux du fichier texte du vol.
Essais :
- [x] `catalog` : `mode` accepté ; identifiant interne différent : refus ; `contenu extensions/etherfpv.base` réussit après `--sceller`.
- [x] `game_does_not_touch_the_flight` : 20 s simulées, avec et sans mode : mêmes points de reprise, bit à bit ; `no_alloc` existant réussit avec un mode chargé. Échoue si les règles écrivent dans `Sim`. Nommé `the_rules_do_not_touch_the_flight`, 22 s. Allocations : comptées dans `drone-rules` seulement.
- [x] `journal` : vol simulé avec pause, retard, changement d'aide et réapparition : le rejeu rend les mêmes événements et les mêmes nanosecondes ; `avant-meteo.dsvol` se lit encore. Échoue si `PILOT` ou `LATE` n'est pas écrit.
- [x] `game_time_follows_the_shown_pose` : temps lu avec 0, 7 et 33 ms de retard : écart égal au retard à 0,1 ms près ; en pause, constant. Dans `pose.rs`, sur des poses fabriquées ; en vol réel, `essai.c vol`.
- [x] `vols.sh` : `parcours anneau` prend `--mode contre-la-montre --tours 2 --journal`, puis `rejeu --carte`. Attendu : 2 tours, 21 passages avec la ligne de départ, écart avec l'ancien compteur < 1 ms, rejeu identique. Aucun vol de plus : le budget de 5 min ne bouge presque pas.
Commandes : `scripts/verifier.sh`, puis `scripts/verifier.sh complet` : réussis, coût et cadence compris.
## Tâche 4 : API C et écran, contre-la-montre et vol libre
Fichiers : `drone-cabi/{src/{lib,session,types,input,game}.rs, include/drone_sim.h, tests/essai.c}` ; `Plugins/DroneSim` (`DroneSimFlight.h`, `DroneSimSubsystem`, `DronePawn`) ; `Plugins/DroneUi` (`DroneUiSimBackend`, `DroneUiModel.cpp`, textes) ; `scripts/unreal.sh`.
```c
#define DS_EVENT_GAME 15            /* object : DS_GAME_* ; data : passage ou tour, temps en s, écarts, raisons */
#define DS_COMMAND_RESTART 0        /* quitter un mode : une autre session */
typedef struct DsGameState {
  uint32_t kind, ready, lap_running, laps;
  uint64_t lap_ns;                  /* au même instant que `sample` avec ce retard */
  uint64_t last_lap_ns, best_lap_ns, best_three_ns;      /* 0 : aucun ; session en cours */
  int64_t delta_ns; uint32_t has_delta;                  /* au dernier portique, contre le meilleur tour */
  uint32_t next_gate, next_forward; /* rang ; UINT32_MAX : aucun */
  uint32_t unranked;                /* DS_UNRANKED_*, tour en cours */
  uint32_t crashes, worst_pass;     /* passage qui coûte le plus, dernier tour */
  double flight_s, max_speed_mps;
} DsGameState;
int32_t (*load_mode)(DsSession *s, const DsCatalog *c, const char *id);  /* après le décor, avant `start` */
int32_t (*game_command)(DsSession *s, uint32_t command);
int32_t (*get_game_state)(DsSession *s, double delay_s, DsGameState *out);
uintptr_t (*unranked_reasons)(uint32_t bits, char *buf, uintptr_t len);
```
```cpp
// IDroneSimFlight
virtual void Fly(const FString& Drone, const FString& Map, const FString& Weather, const FString& Mode, int32 Damage) = 0;
```
- `drone-cabi/src/game.rs` tient, côté thread du jeu, les temps par passage et les écarts, à partir des événements. Un événement perdu rend le tour sans écart, jamais faux : essai `lost_event_gives_no_delta`.
- `Reader::device` : radio, manette ou `Other`, d'après la source en cours. `load_mode` contrôle carte, drone et météo imposés et explique un refus.
- OSD : temps du tour au millième, dernier et meilleur tour de la session, écart avec signe **et** couleur, prochain portique encadré ou flèche au bord, « ASSISTÉ », raison du non-classement, « PRÊT » d'après `ready`. En vol libre : durée, vitesse maximale, mAh. Mention « Tours non enregistrés » jusqu'au lot C.
- Après un tour, le résultat reste 4 s, sans prendre les manches. « Réapparaître » du menu pause appelle `DS_COMMAND_RESTART`.
- Menus : `HasTimeTrial()` vrai ; `Check` rend `Ranked`, `Unranked` avec sa raison (dégâts, météo), ou `Free`. Le record reste vide.
Essais :
- [x] `essai.c` : `load_mode` avant le décor : `DS_ERROR_STATE` ; mode inconnu ou carte sans passage : refus avec texte ; `get_game_state` sans mode : `DS_ERROR_STATE`. `essai-c.sh vol` : le temps affiché croît, s'arrête en pause, `ready` suit l'interrupteur.
- [x] `DroneUi` : contre-la-montre avec rafales : « Non classé », raison du vent ; dégâts réalistes : raison des dégâts ; vol libre : ni note ni chronomètre. Même essai sur le faux et sur la liaison.
- [x] `scripts/unreal.sh essai-chrono` : `anneau-10`, météo `calme`, trajet d'`essai-meteo` prolongé jusqu'à repasser la ligne. Depuis : deux tours classés, et l'écart entre eux ; les voies comptent comme une radio par `-DroneEssaiClasse`, absente du jeu livré. Attendu dans le journal : `DRONESIM_TOUR numero=1 ns=… affiche=…`, les deux égaux au millième, portiques 11, chocs 0 ; image avec temps et prochain portique. Échoue si l'OSD calcule son propre temps.
- [x] `scripts/unreal.sh essai-recommencer` : choc contre le mur, interrupteur baissé puis relevé par les voies d'essai : armé en moins de 5 s, sans touche de clavier. Puis le bouton « Réapparaître », interrupteur resté levé : le drone reste désarmé.
- [x] `essai-menus` : le second vol part en contre-la-montre ; le mode est gardé dans les réglages.
Commandes : `scripts/unreal.sh compiler`, `essai-chrono`, `essai-recommencer`, `essai-menus`, `essai`, puis `scripts/verifier.sh complet`. **Relecture 2, fusion : le jeu a un vrai chronomètre.**
### Sortie de la carte, ajoutée au lot A
[Mesuré] Vrai Betaflight, `anneau-10` (80 × 60 m), vers le sud à 3,2 m/s : rien ne signale le bord. Le sol continue 50 m au-delà ; désarmé après, le drone tombe sans fin (−898 m en 58 s), jamais immobile, donc jamais réapparu seul. `reset` le ramène.
- Aucune carte ne dit sa taille. Les bords viennent du décor chargé (`dscol::Scene::footprint`) : aucun fichier ni empreinte de carte ne change. Sans décor : sol sans fin.
- Avertissement (`place`) sur les 50 derniers mètres de sol [Supposé] ; jamais dans une carte de 100 m ou moins de côté, sol compris. Au bout du sol : tour et série annulés, réapparition proposée ; l'interrupteur baissé suffit, même en chute. Ni mur, ni plafond, physique inchangée.
### Choix faits en codant le lot A
- `[setup]` n'accepte que `any`, et `laps` que 0 : le jeu ne contrôle pas encore d'autres valeurs, donc il les refuse (« version plus récente »).
- `PlaneCrossing` dit aussi `inside`. L'identifiant du mode compte dans son empreinte.
- `Lap` porte deux `Timed`, `lap` et `three`, de même forme.
- Un choc étalé sur moins de 100 pas compte une fois [Supposé]. Le numéro de tour repart à chaque réapparition.
- Journal commencé en plein essai : le rejeu ne donne les événements du jeu qu'après la réapparition suivante.
- Calme se juge sur le contenu de la météo, pas sur son nom. Le vent réglé seul donne la raison météo.
- Drone classé : `params_blake3` d'un drone livré, liste dans `drone-runtime/src/game.rs`, comparée au catalogue par un essai. Sinon raison `PHYSICS`, aussi dans `drone-profile` : fiche au schéma 2, le schéma 1 se relit.
- Course refusée sur un parcours de moins de deux passages : osciller dans un portique donnerait des tours de 2 ms.
- Meilleurs temps de la session : sans les tours ralentis ou gelés, oubliés si météo, milieu ou dégâts changent ; Acro et assisté ensemble jusqu'au lot C.
# Lot B : profil et records
## Tâche 5 : crate `drone-profile`
Fichiers : `rust/crates/drone-profile/{Cargo.toml, src/{lib,error,record,ghost}.rs, tests/{records,ghost}.rs}`. Dépendances : `content-id`, `doc-store`, `serde`, `serde_json`, `blake3`, `glam`. Elle ne dépend pas de `drone-rules` : A et B avancent sans s'attendre ; la conversion est dans la tâche 7.
```rust
/// Tout doit être égal pour comparer deux temps. Champs publics, `String` sauf indication.
pub struct Conditions {
    map_hash, rules_blake3, params_blake3, physics_version,
    flight,                                     // "acro" ou "assisted"
    device,                                     // RADIO ou GAMEPAD, sinon refusé
    world,                                      // "etherfpv.base/terre", ou empreinte du milieu
    weather: Option<WeatherKey>,                // None : aucune météo, ou `calme`
    damage,                                     // DAMAGE_OFF, ou nom du réglage
    damage_hash: Option<String>,                // sans effet si désactivés
}
impl Conditions { pub fn key(&self) -> String }  // 64 chiffres hexadécimaux : nom du document
pub struct WeatherKey { scenario_blake3: String, seed: u64, shelter: f64 }
/// Affichés, jamais comparés.
pub struct Labels { mode, map, map_version, drone, weather: String, throttle_limit, angle_limit: Option<String> }
pub enum Best { Lap, ThreeLaps }
pub enum Reason { Slowed, Frozen, Damage, Weather, World, Device, Mode, Physics }
pub struct Record { ns: u64, unix_s: u64, splits_ns: Vec<u64>, unranked: Vec<Reason>, ghost: Option<String>, labels: Labels }   // `ranked()` : `unranked` vide ; `ghost` rempli par `submit`
impl Profile {
    /// `<root>/profiles/<id>/`. Les notes disent ce qui a été mis de côté.
    pub fn open(root: &Path, id: &str) -> Result<(Self, Vec<Notice>), ProfileError>;
    /// Classé et non classé ne se comparent jamais.
    pub fn best(&self, c: &Conditions, what: Best, ranked: bool) -> Option<&Record>;
    /// Attend le disque. Fantôme impossible à écrire : record gardé sans lui, avec une note.
    pub fn submit(&mut self, c: &Conditions, what: Best, r: Record, ghost: Option<&Ghost>) -> Result<Saved, ProfileError>;
    pub fn ghost(&self, r: &Record) -> Result<Ghost, ProfileError>;
}
pub struct Saved { beaten: bool, notices: Vec<Notice> }
/// 100 poses par seconde, calées sur la ligne ; position en f32 depuis le départ, attitude en 4 × i16.
impl Ghost {
    pub fn push(&mut self, lap_ns: u64, position: DVec3, attitude: DQuat);
    pub fn at(&self, lap_ns: u64) -> Option<(DVec3, DQuat)>;
}
```
- Un document `doc-store` par clé : un fichier abîmé n'en touche qu'un. Dernière révision illisible : la précédente sert, avec une note. Aucune fiche n'est effacée. Si elle s'abîme pendant le jeu, le meilleur temps en mémoire est gardé et réécrit à la suite. Lien symbolique : refus, avec une note.
- Une fiche écrite par un jeu plus récent n'est ni lue ni remplacée : `submit` rend `ProfileError::Newer`, les autres fiches marchent. Tout champ ajouté à la fiche augmente son schéma.
- Deux jeux ouverts : `submit` relit le disque et compare avant d'écrire ; `best` rend le dernier état lu.
- Le fantôme s'écrit d'abord (`ghosts/<empreinte>.dsghost`, fichier temporaire puis renommage), le record ensuite. Seuls restent celui du record en cours et celui du record d'avant.
- Dégâts actifs sans `damage_hash` : refus. Dossier personnel suivi par git avec un serveur : accepté pour le profil (`Store::open_even_published`), toujours refusé pour les cartes.
- Vent, dégâts ou autre monde : record étiqueté sous sa propre clé. Ralenti, gelé ou au clavier : refusé par `submit` (`ProfileError::Refused`). Aucune météo : même clé que `calme`.
Essais :
- [x] `each_condition_separates` : pour chacun des dix champs et des trois de la météo, une seule valeur changée donne une autre clé. Dégâts désactivés avec ou sans `damage_hash` dans la fiche : même clé. Échoue si un champ est oublié.
- [x] `labels_do_not_separate` : autre version de carte à `map_hash` égal : même record. Un temps égal garde le premier.
- [x] `cut_during_a_save` : écriture coupée après le fantôme, puis après le fichier temporaire : l'ancien record se lit, entier. Échoue si le record précède le fantôme.
- [x] `damaged_document` : octets changés dans la dernière révision : la précédente revient, note présente, fichier toujours là.
- [x] `ghost_within_one_centimetre` : trajectoire à 40 m/s et 80 m/s² : écart < 1 cm à 1 000 instants pris entre deux poses ; attitude < 0,5°. Échoue avec 20 poses par seconde.
- [x] Ajoutés : `a_newer_document_is_left_alone`, `two_games_keep_the_best_time` (huit profils ouverts ensemble), `the_key_never_changes`, `only_honest_times_are_kept`, `a_damaged_ghost_is_said`, `unranked_times_stay_apart`, `a_record_survives_without_its_ghost`, `damage_during_the_game_loses_nothing`, `links_are_refused_and_said`, `only_the_last_two_ghosts_stay`, `the_first_format_is_still_read` (fiche figée), `a_misplaced_document_is_not_a_record`, `a_published_home_keeps_its_records`.
- [x] Dossiers d'essai dans un dossier temporaire du système : `doc-store` refuse un dépôt git relié à un serveur, donc aussi `travail/`.
Commande : `scripts/verifier.sh`. Fusion possible seule.
# Lot P : pilote automatique
## Tâche 6 : crate `drone-pilot`
Fichiers : `drone-headless/src/{pilot,track,rates}.rs` déplacés vers `rust/crates/drone-pilot/src/` ; `drone-headless` l'utilise. Dépend de `drone-runtime` et `map-check`. Déplacement d'abord, dans un commit sans autre changement.
```rust
pub enum Order { /* existants */ Land }          // descente à 0,5 m/s, gaz coupés une fois posé, puis désarmé
```
- [ ] Après le déplacement, `scripts/vols.sh` : mêmes vols réussis, même nombre de contrôles.
- [ ] Essai `sitl` `lands_softly` (`#[ignore]`) : depuis 3 m, posé à moins de 1 m/s, à moins de 0,5 m du point visé, désarmé, aucun choc de plus de 2 m/s. Échoue si les gaz sont coupés à 1 m du sol. Angle seulement : aucun pilote en Acro dans cette vague.
# Lot C : records et fantôme dans le jeu
## Tâche 7 : records et fantôme, en Rust
Fichiers : `drone-runtime/src/session.rs`, `drone-cabi/{src/{game,records,lib,types}.rs, include, tests/essai.c}`.
- La boucle dépose une pose tous les 10 pas dans une file `rtrb` de 8 192 places, seulement si un tour est en cours. File pleine : tour sans fantôme, jamais une boucle en retard.
- `drone-cabi/src/records.rs` : un thread `profil` par session ; il ouvre le profil, reçoit les tours, écrit, rend les records. `destroy` attend la dernière écriture.
- Les conditions sont prises **au passage de la ligne d'arrivée** et comparées à celles du départ : différentes, le tour n'est pas gardé.
- `throttle_limit_percent` et `angle_limit` sont lus une fois par MSP au lancement (`MspClient::setting`) ; absents si Betaflight ne répond pas.
```c
typedef struct DsRecordQuery { const char *mode, *map, *drone, *weather; const uint64_t *seed; double shelter; uint32_t damage, reserved; } DsRecordQuery;
typedef struct DsRecord { uint64_t lap_ns, three_ns; int64_t unix_s; uint32_t flight, device, ranked, has_ghost; } DsRecord;
int32_t (*open_profile)(DsSession *s, const char *root, const char *id);   /* avant `start` ; facultatif */
/* Sans session, depuis un autre thread. Quatre au plus : Acro ou assisté, radio ou manette. */
int32_t (*records_get)(const DsCatalog *c, const char *root, const char *id, const DsRecordQuery *q,
                       DsRecord out[4], uint32_t *count, char *error, uintptr_t error_len);
/* DsGameState gagne : record_lap_ns, record_three_ns, saved (0 rien, 1 en cours, 2 écrit, 3 échec),
   has_ghost, ghost_position_m[3], ghost_attitude_wxyz[4] */
#define DS_EVENT_RECORD 16          /* record battu, ou texte d'un échec d'écriture ou d'une note */
```
- [x] `essai.c vol` : sans profil, tout marche et `saved` vaut 0. Avec un profil temporaire fermé puis rouvert, `records_get` rend la même valeur à la nanoseconde.
- [x] `anneau` de `vols.sh`, 2 tours : fantôme du premier relu pendant le second ; à 1 cm des poses du journal, hors choc. Échoue si le fantôme se cale sur le décollage au lieu de la ligne.
- [x] `full_queue_drops_only_the_ghost` ; `conditions_changed_mid_lap_are_not_saved`.
- [x] `profile_unavailable` : dossier interdit en écriture : le vol continue, un message, `saved = 3`.
- [x] Ajouté : fantôme d'une autre carte ou version de carte, d'un autre drone, coupé ou abîmé : refusé avec sa raison, le vol continue. Le fichier porte les conditions du vol (version 2). Dix minutes : 1,44 Mo.
- [x] Ajouté après relecture : fantôme lu à 8,7 Mo au plus, jamais un tube ; tour gardé sans fantôme annoncé au joueur ; restes d'un arrêt brutal effacés à l'ouverture, sous verrou ; les fantômes seulement si toutes les fiches du dossier sont lues et complètes, et s'il y en a au moins une.
- [x] Ajouté après relecture : branchement de `session.rs`, météo, dégâts et manette essayés sans Betaflight. Les deux noms de réglages lus par MSP ne sont essayés que par le vol réel.

**Fait** : le thread `profil` est dans `drone-runtime/src/records.rs` ; `drone-cabi/src/records.rs` ne fait que lire hors session. API C 11.
- `DsRecordQuery` porte aussi la graine et l'abri : ils séparent les records, et le jeu met l'abri à 1 dans une carte d'intérieur.
- L'écart à chaque portique se compare au plus rapide du record et du meilleur tour de la session, volé de la même façon. Si le pilotage change en plein tour, l'écart montré est vidé jusqu'au portique suivant, puis vise le record du nouveau pilotage.
- L'essai boucle un aller-retour de 4 m (`tests/aller-retour.json`) mis dans une copie du catalogue.
- Limite : `load_map` ne reçoit pas le nom de la carte ; il manque dans les étiquettes du record, son empreinte y est.
Commande : `scripts/verifier.sh complet`, coût et cadence compris.
## Tâche 8 : records et fantôme à l'écran
Fichiers : `DroneSimSubsystem`, `DronePawn`, `DroneSim/Private/DroneGhost.{h,cpp}`, `DroneUiSimBackend`, `DroneUiModel`, `DroneUiPrefs`, textes, `scripts/unreal.sh`.
- Dossier : `$XDG_DATA_HOME/drone-simul`, sinon `~/.local/share/drone-simul`. Option `-DroneProfil=<dossier>` pour les essais, hors du dépôt.
- Avant le vol : record à battre pour ces choix, lu hors du thread du jeu ; en attendant, « lecture ». Acro et assisté affichés à part, avec radio ou manette.
- Fantôme : même maillage, translucide, sans collision ni ombre ni son. Sans matériau translucide utilisable dans le moteur, drone en traits. Réglage « Fantôme » oui ou non.
- Reprise après pause : roulis, tangage et lacet au centre et gaz au repère, puis décompte de 3 s ; tout écart le recommence. C'est le décompte prévu par la conception et noté absent par le plan des menus. « Tours non enregistrés » ne reste qu'en cas d'échec d'écriture.
- Carte sans parcours : le menu ne dit plus « Peut être classé ». Le nombre de passages n'est connu qu'une fois le paquet lu (`DsPackageView.map.pass_count`) : la lecture faite pour les records le donne aussi ; en attendant, « lecture ». Un choix changé pendant la lecture jette la réponse de l'ancien.
- [x] `essai-records` : deux lancements du jeu sur `anneau-10`, même profil temporaire. Le second affiche le record du premier avant le vol, montre le fantôme (image et `DRONESIM_FANTOME ecart_cm=…`) et un écart au premier portique. Troisième vol, en rafales : ni fantôme, ni record à battre. Échoue si la clé dépend du lancement.
- [x] `essai-menus` : manche de roulis hors du centre pendant le décompte : le vol ne reprend pas.
- [x] Ajouté : `DroneUi.Records` et `DroneSim.Fantome`, sans vol. Lecture dite, réponse montrée sans geste, un record par pilotage ; fantôme à la taille du drone, ni choc, ni ombre, ni son.

- [x] `essai-menus`, « Interrupteur » : radio à interrupteur, reposée au départ, interrupteur resté levé, puis pause et reprise : l'écran demande de le baisser, sans décompte bloqué.
- [ ] `essai-fantome` : images à 5, 20 et 60 m aux couleurs des deux thèmes, et coût par image. Images vues ; coût à mesurer machine au repos.

**Écrit, pas encore volé.**
- Un trait du fantôme ne descend jamais sous 1,5 pixel [supposé].
- Fantôme en traits, de la couleur du thème ; caché à moins de 50 cm de la caméra. Son aspect reste à voir en image, et en Shipping, qui dessine les traits par un autre chemin.
- Un vol automatique sans `-DroneProfil=` n'écrit aucun record. `essai-menus` et `essai-paquet.sh` ont leur propre `XDG_DATA_HOME` : les records du joueur ne sont jamais touchés.
- L'abri d'une maison n'est connu qu'une fois le décor construit : les records se cherchent dehors, puis à l'abri.
- Une carte sans parcours est refusée en contre-la-montre avant le vol, dès qu'elle est lue.
**Relecture 3, fusion.** Le jeu peut alors être jugé sur le critère de la conception : enchaîner 20 tours et avoir envie de recommencer.
# Lot D : moteur de leçons
## Tâche 9 : leçons dans `drone-rules`
Fichiers : `drone-rules/src/{mode,lesson,measure}.rs`, `tests/{lesson,measure,format}.rs`.
```rust
pub struct Text { pub fr: String, pub en: String }           // 200 caractères au plus
pub enum Shape { Sphere { radius_m: f64 }, Box { half_m: DVec3 } }
pub enum Measure { /* les quinze de la conception, section 5 */ }
pub struct Condition { pub measure: Measure, pub target: Option<String>, pub min: Option<f64>, pub max: Option<f64>, pub for_s: f64 }
pub struct Advice { pub when: Condition, pub count: u8, pub last: u8, pub text: Text }
pub enum Outcome { Success, Crash, TimeUp, Failed, Respawned, ModeChanged, Disarmed }
// GameEvent gagne : Step { index: u32 }, TryEnd { outcome: Outcome, advice: Option<u32>, seen: u8, of: u8 }
```
- Mesures : `Inside` et `Landed` sans borne ; `AxisMoved` vise `roll`, `pitch`, `yaw` ou `throttle` et vaut la position signée du manche, de -1 à 1.
- Contact : une impulsion depuis moins de 20 ms [Supposé]. Décollage, posé, inversion des gaz : définitions de la conception, section 5.
- Un essai commence au décollage et finit une seule fois. Un conseil seulement après un échec. Baisser l'interrupteur demande alors la réapparition.
- `count` et `last` regardent les derniers essais de la session de jeu. Validation : cible absente, `min > max`, étape sans `success`, leçon sans durée, `needed > last`, plus de 64 zones ou règles : refus.
- [x] `measure` : une trajectoire fabriquée par mesure, valeur connue à 1e-6 près ; `ThrottleReversalsPerS` ignore un tremblement de 4 % et compte un aller-retour de 6 %.
- [x] `for_s_restarts_when_broken` : 9,9 s dans la bulle, sortie d'un pas, 9,9 s : pas de réussite.
- [x] `soft_landing_does_not_end_the_try`, `mode_change_ends_it`, `steps_reset_measures`.
- [x] `advice_order_and_count` : deux conseils vrais : le premier du fichier ; « 4 fois sur 5 » : absent au troisième échec.
- [x] `format` complété jusqu'à 100 fichiers faux, tous refusés. `no_alloc` et `cout` avec 64 zones et 64 règles : p99 < 10 µs.
- [x] Ajouté : un vrai `Sim` posé 5 s n'est jamais « décollé » (`drone-runtime`).
- [x] Ajouté : `lessons_that_teach_nothing_are_refused`. Refus à la lecture d'une étape réussie sans rien faire (vraie au décollage, ou déjà donnée par l'étape d'avant) et d'une étape jamais réussie : posé contre une vitesse, lieux sans point commun, échecs qui couvrent toutes les valeurs. Limite, à voir en vol : trois lieux qui se touchent deux à deux, `distance_m min` contre une zone, échec par zones ou par nombre de portiques, étape d'avant qui rend la suite seulement probable, et tout ce qui dépend de la carte ou du drone.

**Écarts avec ce plan, à raccorder en tâche 11**
- `Kind::Lesson` et les événements `Step` et `TryEnd` dans `GameEvent` ne compilent pas sans changer `drone-cabi`. En attendant : `Lesson::from_toml`, `Game::teach`, `Game::lesson_event` et `GameView::lesson`. `Mode::from_toml` refuse encore une leçon.
- Une leçon part du premier passage du parcours, pas de la ligne : sur `terrain-ecole`, la ligne est au cinquième portique.
- Dégâts, météo, autre monde ou drone modifié : aucun essai ne part, et `LessonView::refused` dit pourquoi.
- Sortie de la carte : essai raté (`Failed`). « Angle » accepte toute assistance, car le pilote transmis ne les distingue pas.
- À tenir en tâche 10 : aucun texte ne promet de savoir piloter un vrai drone ; `ecole-5p` est annoncé « non calé ».

Commande : `scripts/verifier.sh`. Fusion possible seule.
# Lot E : leçons jouables
## Tâche 10 : contenu école
Fichiers : `extensions/etherfpv.base/data/{drones/ecole-5p, maps/terrain-ecole, modes/lecon-*.toml}`, `extension.toml`.
- **Carte**, demandée à simu-card : terrain plat de 150 × 150 m, départ au sud, azimut 90°, 120 m libres devant, aucun obstacle à moins de 15 m du départ, cinq portiques de 4 × 3 m espacés de 15 m, à part, dans `passes`. Contrôlée par `drone-map check`, publiée en `1.0.0`.
- **`ecole-5p`** : `physics.toml` du 5 pouces, caméra à 10° ; `betaflight.txt` avec `throttle_limit` et `angle_limit`. Même `params_blake3` : la physique ne change pas. « Non calé », « ASSISTÉ » affiché.

| Leçon | Étapes et réussite | Échec propre | Conseil mesuré |
|---|---|---|---|
| 1, Angle | monter à 1,5 m ; roulis, tangage et lacet au-delà de 0,3 dans chaque sens ; posé | `touchdown_speed_mps` min 1 | « Descends plus doucement » |
| 2, Angle | entrer dans la bulle de 1 m ; y rester 10 s | temps de 90 s | gaz : plus de 2 inversions/s pendant 3 s |
| 3, Angle | monter à 2 m ; arrêt (< 0,5 m/s, 2 s) à 2 m du point placé à 20 m | zone « trop loin » | « Redresse plus tôt », si « trop loin » |
| 4, Acro | 3 m de haut pendant 1 s ; arriver à 50 m, puis à 100 m devant | plus de 1,5 m d'écart avec 3 m, puis plus de 1 m | trop bas : « Ajoute un peu de gaz en t'inclinant » ; trop haut : « Baisse un peu les gaz » |
| 5, Acro | 5 portiques | marge sous 0,2 m, ou portique manqué | « Trop bas » ou « Trop haut », 3 fois sur 5 ; sinon « Vise au-delà du portique » |

Tous ces seuils portent « supposé » dans leur fichier.
- [x] `lessons` (`drone-rules/tests`) : pour chaque leçon livrée, une trajectoire bonne réussit et une fautive échoue avec **le** conseil attendu. Échoue si l'ordre des conseils change.
  Dans `extensions/etherfpv.base/data/lessons/`, avec `terrain-ecole` 1.0.0 (contenu de base 1.6.0). `ecole-5p` n'existe pas encore : elles se volent avec `5inch-6s`. Leçons 4 et 5 : aussi volées par `drone-pilot` en Acro, un vol bon et un vol fautif chacune.
  Leçon 4 : un conseil peut viser une étape (`step`, à partir de 1), car tout décollage passe sous 2 m ; second conseil ajouté pour « trop haut ». Leçon 5 : « trop bas, 3 fois sur 5 » est écrit avant « vise au-delà », sinon il ne serait jamais donné ; portiques contournés de très loin : conseil au temps limite.
  Règle des conseils : d'abord une cause hors pilotage (moteurs coupés, mode de vol, réapparition, conditions), puis une faute vue dans l'essai en cours, puis les habitudes, dites seulement si leur faute est encore dans cet essai ; sinon le fait seul.
  `every_failure_is_explained` : sur les cinq leçons, chaque fin ratée a une phrase (`Lesson::explain`). Sortie de la carte : fin à part, `LeftMap`. Moteurs coupés plus de 5 s [supposé] après le décollage : l'essai s'arrête et le dit, sauf pendant une étape qui demande de se poser. Remplace « désarmement hors de la dernière étape » de la conception, section 6.
- [x] `contenu extensions/etherfpv.base` réussit ; empreintes des anciens contenus inchangées.
- [ ] `vols.sh` : leçons 1 à 3 par `drone-pilot` avec le vrai Betaflight, réussies chacune une fois, en parallèle des autres vols. Total de `complet` sous 5 min ; sinon, une seule leçon par contrôle est gardée.
  Écrit : `drone-headless lecon` vole la leçon, puis la juge en rejouant son journal. Un vol fautif aussi pour les leçons 1, 3, 4 et 5. **La faute de la leçon 2 est simulée, pas volée** : elle durerait 90 s ; `drone-rules/tests/lessons.rs` la juge sur une trajectoire fabriquée. À mesurer : la durée de `complet`.
## Tâche 11 : progression et API
Fichiers : `drone-profile/src/progress.rs`, `drone-cabi`, `essai.c`.
```rust
pub struct Tries { pub last: Vec<bool>, pub total: u32, pub done_unix_s: Option<u64> }   // `last` : `repeat.last` derniers
impl Profile { pub fn progress(&self, lesson: &str, rules_blake3: &str, device: &str) -> Tries;
               pub fn add_try(&mut self, lesson: &str, rules_blake3: &str, device: &str, ok: bool, needed: u8, last: u8) -> Result<Tries, ProfileError>; }
```
```c
typedef struct DsText { uint8_t fr[256], en[256]; } DsText;
typedef struct DsModeInfo { uint32_t kind, flight_mode, needed, last; DsText text; char map[136], drone[136], weather[136], requires[136]; } DsModeInfo;
int32_t (*mode_info)(const DsCatalog *c, const char *id, DsModeInfo *out, char *error, uintptr_t error_len);
int32_t (*progress_get)(const DsCatalog *c, const char *root, const char *profile, const char *lesson, uint32_t device, DsProgress *out);
int32_t (*get_game_text)(DsSession *s, uint32_t what, DsText *out);   /* DS_TEXT_STEP, DS_TEXT_ADVICE */
```
- [x] Radio et manette : progressions séparées. Règles de la leçon changées : progression remise à zéro, l'ancienne gardée sur le disque. 3 réussites sur 5 : terminée, et le reste après deux échecs.
- [x] Rejeu : la leçon entre dans l'en-tête du journal ; un essai rejoué donne les mêmes étapes, la même fin et le même conseil, au pas près.
- [x] Journal commencé en route : l'historique des conseils (`count` sur `last`) n'y est pas. Le garder dans le journal, ou taire les conseils jusqu'à ce que `last` essais soient rejoués ; jamais un conseil différent de celui du vol.
- [x] `essai.c` : `mode_info` des sept modes ; textes entiers en UTF-8, jamais coupés au milieu d'un caractère.

**Fait, API C 19, et écarts avec ce plan**
- Une leçon est un contenu de genre `lesson`, pas `mode` : les menus qui ne connaissent pas les leçons l'ignorent. `load_mode` l'accepte, sur sa carte seulement ; `start` refuse un autre drone que le sien.
- `progress_get` rend aussi une explication, comme `records_get`. Autre appareil ou autres règles : autre document. Un essai arrêté par la météo ou les dégâts ne compte pas.
- Relecture : une panne du jeu (Betaflight arrêté ou muet, calcul impossible) n'est pas un essai de l'élève : ni gardée, ni comptée dans un conseil, cause dite (`DS_OUTCOME_BETAFLIGHT`, `DS_OUTCOME_UNSTABLE`). Appareil changé en route : essai non gardé, et dit. Progression abîmée : dit, avant le vol comme à l'essai suivant ; les fichiers restent.
- Journal commencé en route : les premières fins d'essai sont tues, autant que le plus long historique d'un conseil.
- Ajouté : `get_lesson_zone`, la zone de l'étape en cours. Sans elle, la bulle de la leçon 2 serait invisible.
- Textes de 255 octets au plus, refusés au-delà : jamais coupés.
- `essai-c.sh vol` : leçon 1 volée jusqu'à la deuxième étape, puis retour au départ ; un essai gardé, aucun record.

## Tâche 12 : écrans des leçons
Fichiers : `DroneUi` (modèle, vue, faux, liaison, textes), `DroneSim` (OSD, bulles, trace), `scripts/unreal.sh`.
- Accueil : « Leçons » dans `Entries()`. Liste : titre, état par appareil, ordre conseillé sans blocage.
- Vol : consigne, progression, manches, bulle ou zone visible, « ASSISTÉ ». Mauvais mode de vol : « Place ton interrupteur sur Angle » ; le jeu ne le change jamais et le départ attend.
- Fin d'essai : réussite ou échec, un conseil avec son compte, trace du vol, « Recommencer » par défaut ; les manches restent au drone.
- Mention permanente dans la liste : « Atterrissages et descentes sont plus faciles qu'en vrai : ni effet de sol, ni remous d'hélices. »
- [ ] `DroneUi` : liste, leçon terminée, leçon refusée par le catalogue, français et anglais, jour et nuit ; captures regardées.
- [x] `essai-lecon` : leçon 2 par les voies d'essai : consigne, réussite, réapparition par interrupteur, second essai ; puis gaz agités : échec et conseil des gaz. Échoue si le conseil vient du C++.
- [ ] Tous les essais de `scripts/unreal.sh`, puis `scripts/verifier.sh complet`. **Relecture 4, fusion. Fin de la vague 1.**
**État : raccordé aux menus et au vol, compilé et essayé dans Unreal (28/12/2026).** Branche `lecons-menu`.
`DroneSim` : `DroneLessons` (lecture hors du thread du jeu), `DroneLessonFlight` (consigne, conseil, zone, manches), `DroneLessonTests`. `DroneUi` : `DroneUiLesson.h` (données), `DroneUiLessons` (écrans sans affichage), `DroneUiSimLessons` (liaison), `DroneUiLessonsTests`.

Choix : à la fin d'un essai, les manches restent au drone et l'écran montre le résultat ; « Recommencer » est l'interrupteur, ou la première ligne de la pause (Options), avant « Leçon suivante ». Radio et manette : deux comptes, jamais additionnés.
- Les leçons sont des écrans de `FDroneUiModel` : même décor, même aide, mêmes thèmes ; la fenêtre à part est retirée.
- Accueil, « Leçons » : liste et ordre conseillé ; en bas, essais par appareil ou conseil d'ordre, limites du simulateur, et « Ce n'est pas encore un drone d'école ». Sans appareil, le départ est refusé et la raison dite.
- En vol : consigne ou résultat, zone, prochain portique, manches en mode 2 ; ni temps ni records ; caché sous le menu de pause.

Reste :
- [x] Compiler et essayer dans Unreal ; leçon 2 volée jusqu'au bilan, réussie puis ratée, en français et en anglais ; images du vol regardées.
- [x] Captures des menus des leçons (`lecons-essais`, `lecons-conseil`) regardées, jour et nuit.
- [x] Trace du dernier essai, montrée entre deux essais, un point tous les 25 cm [supposé] ; consignes, conseils et résultats en anglais si le jeu l'est. Sans gaz agités puis vraie chute, pas de conseil : baisser l'interrupteur n'est pas une faute de pilotage.
- [ ] `essai-lecon` : leçons 1, 3, 4 et 5 volées jusqu'au bilan, réussies. Écrit, pas encore lancé dans Unreal. Le même pilote (`DroneLessonPilot.h`) réussit les quatre avec la bibliothèque seule et le vrai Betaflight, à 60 et à 20 images par seconde.
- [ ] `essai-trace` : coût de la trace à 4 000 points, avec et sans en alternance. Écrit, à lancer machine au calme. Mesure, sans seuil.
- [ ] Groupe 6 : le reste de l'écran de vol en anglais. Il touche `DronePawn.cpp` (`DrawHUD`), `DroneRaceOsd.cpp`, `DroneVersus.cpp` et les messages de `DroneSimSubsystem.cpp`, que d'autres branches modifient : à faire une fois ces branches réunies.

## Fin de vague
- [ ] `scripts/productivite.sh` ; conception corrigée selon le tableau « Contradictions relevées » ; registre et `suite-des-travaux.md` à jour.
## Risques
- Contact mal vu au repos : essai avec le vrai `Sim` posé 5 s, jamais « décollé ».
- Terrain école en retard : les lots A à D n'en dépendent pas.
- Leçons 4 et 5 en Acro : volées par le pilote automatique, jamais par un débutant.
