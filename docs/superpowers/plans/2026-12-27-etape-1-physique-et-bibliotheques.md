# Étape 1 : physique, et bibliothèques indépendantes des étapes 2 à 4 — plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:test-driven-development. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un drone simulé qui vole juste, testable sans Unreal ni Betaflight, et les briques décor, Betaflight et radio prêtes à être assemblées.

**Architecture:** Espace de travail Cargo `rust/`, une crate par responsabilité. Les tâches 1 à 4 se suivent ; A, B et C sont indépendantes et se font en parallèle.

**Tech Stack:** Rust 1.101.0, édition 2024, glam 0.33 (celui de parry3d-f64 0.31.1), rand_chacha 0.10, serde, toml 1, blake3, bytemuck, evdev 0.13.

**Spec:** `docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md`. En cas de doute, il fait foi.

## Global Constraints

- SI, `f64`, monde ENU, corps FLU, quaternion corps vers monde. Dans une API : unité dans le nom si elle n'est pas SI.
- `drone-core`, `drone-power`, `drone-params`, `dscol`, `drone-course` : ni thread, ni horloge, ni entrée-sortie.
- Entrée douteuse (fichier, réseau, périphérique) : erreur expliquée en français, jamais de panique, jamais de valeur remplacée en silence.
- Betaflight : jamais lié, jamais recopié. Pas de code tiers copié.
- Tests selon `docs/tests.md` : utiles, moins de 5 s ; sinon `#[ignore]`.
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`. `unsafe` seulement si indispensable, avec `// SAFETY:`.
- Aucune donnée personnelle ni chemin de machine : dépôt public.

## Review Focus

1. Fichier de drone modifié à la main avec une valeur absurde ou NaN → refus qui nomme le champ. (tâche 1)
2. Batterie vide ou effondrée en plein vol → calcul fini, moteurs qui s'éteignent. (tâche 2)
3. Fichier de décor tronqué ou géant → refus, sans allocation démesurée. (tâche A)
4. Radio débranchée en vol → signalée, plus aucune voie envoyée. (tâche C)
5. Eeprom Betaflight abîmée → détectée, jamais écrasée. (tâche B)

---

### Task 1: `drone-params`

**Files:** `rust/Cargo.toml`, `rust/rust-toolchain.toml`, `rust/deny.toml`, `rust/crates/drone-params/`, `config/drones/5inch-6s.toml` ; `scripts/verifier.sh` et la CI passent à `rust/`.

**Produces:** `DroneParams` (champs publics, mêmes noms que l'annexe A ; moteur et hélice résolus par rotor : `rotors: [Rotor; 4]`), `DroneParams::from_toml(&str) -> Result<Self, ParamsError>`, `to_toml(&self) -> String`, `physics_hash(&self) -> String`.

- [x] Tests : l'exemple de l'annexe A est lu ; aller-retour identique ; champ inconnu, absent, NaN, hors bornes, tenseur impossible (non symétrique, non défini positif, inégalité triangulaire), tables non croissantes, ordre des rotors faux : refusés en nommant le champ ; `params_blake3` faux : refusé en donnant la bonne valeur ; caméra ou provenance changée : même empreinte ; masse changée : empreinte différente.
- [x] Implémenter, vérifier, valider.

### Task 2: `drone-power`

**Produces:** `Table::at(x)` ; `solve_bus(params, bat: &BatteryState, cmd: &[f64;4], omega: &[f64;4], r_factor: f64) -> Bus { vb, current, motor_current: [f64;4], collapsed }` ; `BatteryState { soc, vp, vb }` avec `advance(params, current, dt)`, `alert(params) -> BatteryAlert` ; `rotor_accel(...)`, `prop_thrust(...)`, `prop_torque(...)`.

- [x] Tests : le bus vérifie `Vb = E − Vp − R0·I` à 1e-9 V sur une grille d'états ; la solution haute est gardée ; tension effondrée sans blocage ; freinage qui recharge ; courant ≤ 45 A par moteur et freinage ≤ 20 A ; trois alertes dans l'ordre ; banc à 1950 KV et 23,1 V : 31 177 tr/min, 1 652 g, 39,5 A à 0,5 %.
- [x] Implémenter, vérifier, valider.

### Task 3: `drone-core`, dynamique

**Produces:** `Environment { gravity, rho, sound_speed, battery_r_factor, thin_air_factor, mach_curve }`, `Inputs { motor_cmd: [f64;4], wind: [DVec3;5], env }`, `State`, `World` (sol plan `ground_z: Option<f64>` d'abord), `State::at_rest(params, position, yaw)`, `step(&mut State, &DroneParams, &Inputs, &World, dt)`, `omega_body(&State, …)`.

- [x] Tests (section 12, « Physique ») : chute libre 4,903325 m à 1e-9 ; stationnaire 1 063 rad/s, 26 %, 5,8 A à 24 V ; poussée/poids 7,8 / 7,3 / 6,6 ; chute à plat rotors arrêtés 21,2 m/s ; énergie à 1e-5 et moment cinétique conservés sur 10 s de culbute, tenseur plein ; ordre 2 rotors arrêtés ; moteur immobile à commande nulle ; freinage 26 ms (39 ms sans freinage actif) ; sens des trois axes ; hélices inversées ; densité nulle ; g nulle ; aucun NaN sur états tirés au hasard ; `battery_r_factor = 1` identique au bit près.
- [x] Contre-épreuve : second calcul indépendant (autres équations, autre intégrateur) ; l’écart doit fondre avec le pas.

### Task 4: `drone-core`, capteurs et sol plan

**Produces:** `Sensors::sample(&State, …) -> SensorFrame { gyro, specific_force, attitude, velocity, position }`, posé sur `drone-bf-link::Fdm` sans dépendance entre les deux ; contact avec un sol plan par impulsions, coins des boîtes et cylindres d'hélice.

- [x] Tests : au repos (0, 0, +9,80665) ; capteur décalé en rotation ; bornes ±2000 °/s et ±16 g ; même graine, mêmes valeurs ; drone posé 10 s sans dériver ; chute de 1 m qui se termine immobile ; énergie après choc jamais supérieure de plus de 0,1 %.
- [x] Mesure : `cargo run --release --example cout`, p99 < 60 µs hors contact.

### Task A: `dscol` et `drone-course`

Section 8 du document. **Files:** `rust/crates/dscol/`, `rust/crates/drone-course/`.

**Produces:** `dscol::Scene { materials, meshes, instances, capsules }`, `Scene::to_bytes() -> Vec<u8>`, `Scene::from_bytes(&[u8]) -> Result<Scene, DscolError>` ; `drone_course::Course::{from_json, to_json, start, gates, passes}`, `Gate::crossed(p0, p1) -> Option<Crossing { t, forward }>` (segment contre rectangle orienté), `map_hash(dscol: &[u8], course: &[u8]) -> [u8; 32]`.

- [x] Disposition binaire décrite dans la documentation du module, alignée, petit-boutiste, comptes contrôlés avant toute allocation.
- [x] Tests : aller-retour ; octets figés d'un petit décor ; un octet changé, fichier tronqué à toute longueur, version inconnue, indice hors limites, NaN, échelle nulle : refus sans panique ; portique franchi dans les deux sens, à côté, en rasant, à 80 m/s sur 1 ms ; champ JSON inconnu, passage vers un portique absent : refus.

### Task B: `drone-bf-link`

Section 9. **Files:** `rust/crates/drone-bf-link/`, `config/betaflight/5inch-6s.txt`, `scripts/isoler.sh`. L'essai `essais/etape0/rust/src/{sitl,packets,rt}.rs` montre ce qui marche ; à réécrire proprement, pas à déplacer.

**Produces:**
```rust
pub struct Fdm { pub time_s: f64, pub gyro: [f64;3], pub specific_force: [f64;3],
                 pub attitude_wxyz: [f64;4], pub velocity: [f64;3], pub position: [f64;3] } // FLU et ENU
pub trait FlightController {                       // remplaçable par un faux dans les tests
    fn send_fdm(&mut self, fdm: &Fdm);
    fn send_rc(&mut self, time_s: f64, channels_us: &[u16; 16]);
    fn poll_motors(&mut self) -> Option<[f32; 4]>; // dernière commande reçue, sans attendre
}
pub struct SitlLink;                               // UDP, implémente FlightController
pub struct SitlProcess;                            // lancement, attente, relance, arrêt
pub struct MspClient;                              // port 5762
```
- [ ] Conversions FLU/ENU vers Betaflight de la section 9, origine GPS fixe.
- [ ] Superviseur : ports, `--config` et `###ERROR`, empreinte de l'eeprom et 20 versions gardées, réglages requis lus par MSP, code 0 → relance, plantage signalé, orphelin d'un ancien lancement reconnu par exécutable et dossier, arrêt SIGTERM puis SIGKILL.
- [ ] MSP : état d'armement et ses blocages, modes, voie d'armement, `last reset` si accessible ; lecture bornée dans le temps, trames abîmées refusées.
- [ ] Tests : paquets et conversions sur valeurs du document ; trame MSP fausse ; avec le vrai Betaflight (`#[ignore]`) : axes et cap à ±3°, réglages requis lus, eeprom abîmée détectée, relance après code 0, ports 5761 et 5762 ensemble, armement possible après environ 5 s.

### Task C: `drone-radio`

Section 10. **Files:** `rust/crates/drone-radio/`.

**Produces:** `Calibration` (TOML par appareil : min, centre, max, inversion, affectation ; armement par interrupteur ou bouton à bascule), `Mapper::channels(&RawState) -> [u16; 16]` ordre AETR puis AUX, `Owner { Menu, Drone }`, `RadioThread::spawn(...)` publiant `RadioStatus { connected, raw, channels }`, `list_devices()`, `default_calibration(&DeviceInfo)` pour DualSense et manche générique, assistant d'étalonnage sous forme d'automate pur `CalibrationWizard`.

- [x] Tests : centre, extrêmes, inversion, hors plage ; menu : voies neutres ; retour au drone refusé tant que l'armement n'est pas vu en bas ; bouton à bascule avec gaz non bas : refus ; armement forcé au repos sans toucher aux autres voies ; débranchement → `connected = false` ; appareil virtuel `uinput` si le système l'autorise (`#[ignore]`).
