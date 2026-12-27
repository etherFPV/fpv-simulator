# Étape 0 : essai Unreal, Rust et Betaflight — plan de réalisation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Savoir, avec des mesures, si un plugin Unreal chargeant une bibliothèque Rust et pilotant Betaflight à 1 kHz tient sur cette machine.

**Architecture:** Un projet Unreal d'essai, séparé du vrai, contient un plugin C++ mince. Il charge une bibliothèque Rust qui lance Betaflight et échange avec lui à 1 kHz sur un thread dédié. Il n'y a **aucune physique** : le drone simulé reste posé, immobile.

**Tech Stack:** Unreal Engine 5.9.0 précompilé, C++, Rust 1.101.0 (édition 2024, crate `libc` seulement), Betaflight SITL 2026.12.2.

**Spec:** `docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md`, sections 3, 6, 9, 12 et 13 (étape 0).

## Global Constraints

- **Code jetable** : tout reste dans `essais/etape0/`. Rien n'est repris tel quel dans le noyau ; seuls le rapport et les faits mesurés sont gardés.
- Betaflight 2026.12.2, commit `f2dcc029b93038e3bb7db1f6add578cea8463cbb`, non modifié, jamais lié ni recopié : programme séparé, relié par UDP. Dossier `external/`, non versionné.
- Unreal se lance et compile dans `steam-run`, avec `UE_EXTRA_LIBS` comme dans `scripts/editor.sh`. `/tmp` y est privé : tous les fichiers échangés sont sous `essais/etape0/travail/`.
- Le moteur `~/UnrealEngine/5.9` n'est jamais modifié.
- L'éditeur du projet principal peut rester ouvert ; les mesures finales se font une fois l'utilisateur prévenu et cet éditeur fermé par lui ou avec son accord.
- Pas de `target-cpu=native`. `panic = "unwind"`, `catch_unwind` à chaque entrée C.
- Aucun nom de machine ni donnée personnelle dans les fichiers versionnés. Envoi régulier sur `etherFPV/fpv-simulator`, dépôt public, après contrôle du contenu.
- Commits finissant par `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. Ports 9002 à 9004, 5761 ou 5762 déjà pris (autre Betaflight ouvert) : erreur claire avant tout lancement. → tâche 3
2. Betaflight tué pendant l'essai : l'état passe à « arrêté », Unreal ne se bloque pas. → tâche 3
3. Unreal tué brutalement : aucun Betaflight orphelin. → tâche 4
4. Play/Stop répété : ni processus, ni thread restant. → tâche 4
5. Priorité non accordée par le système : l'essai tourne quand même et l'indique. → tâche 3

## Fichiers

```
essais/etape0/
  rust/Cargo.toml, rust-toolchain.toml
  rust/src/lib.rs        API C
  rust/src/packets.rs    codage des trois paquets UDP
  rust/src/sitl.rs       lancement, attente et arrêt de Betaflight
  rust/src/rt.rs         priorité du thread et des processus
  rust/src/run.rs        boucle 1 kHz et statistiques
  rust/src/bin/cadence.rs    même essai, sans Unreal
  rust/src/bin/charge.rs     charge processeur artificielle
  rust/tests/sitl.rs     essais avec le vrai Betaflight
  config/etape0.txt      réglages CLI
  unreal/Etape0.uproject, Source/, Plugins/Etape0Pont/
  scripts/build-plugin.sh, run.sh
  travail/               non versionné
scripts/build-betaflight.sh
docs/etudes/2026-12-27-etape-0-resultats.md
```

---

### Task 1: Compiler un plugin Unreal qui charge une bibliothèque Rust

C'est l'inconnue principale : elle passe en premier.

**Files:**
- Create: `.gitignore`, `essais/etape0/rust/{Cargo.toml,rust-toolchain.toml,src/lib.rs}`, `essais/etape0/unreal/**`, `essais/etape0/scripts/{build-plugin.sh,run.sh}`

**Interfaces:**
- Produces: `extern "C" fn e0_version() -> u32` (vaut 1) ; bibliothèque `libetape0.so` ; `build-plugin.sh` sans argument ; `run.sh <args Unreal>` ; module C++ `Etape0Pont` ; commande console `Etape0.Version`.

- [ ] **Step 1:** Créer le dépôt local : `git init -b main`, puis une identité **locale** `user.name "etherFPV"` et `user.email "etherFPV@users.noreply.github.com"`. `.gitignore` : `Binaries/`, `Intermediate/`, `Saved/`, `DerivedDataCache/`, `external/`, `target/`, `travail/`, `.nix/`, `graft/`, `.claude/settings.local.json`. Contrôler `git status --short`, puis valider l'existant sur `main` et créer la branche `etape-0`.
- [ ] **Step 2:** Écrire le test Rust dans `lib.rs`, le voir échouer, puis écrire la fonction.

```rust
#[test]
fn version_is_one() { assert_eq!(e0_version(), 1); }
```

`Cargo.toml` : paquet `etape0`, `crate-type = ["cdylib", "rlib"]`, édition 2024 ; `rust-toolchain.toml` : `channel = "1.101.0"`.
Run: `cargo test` → 1 test réussi. `cargo build --release && nm -D target/release/libetape0.so | grep e0_version` → symbole présent.

- [ ] **Step 3:** Créer le projet : `Etape0.uproject` (association 5.9, plugin `Etape0Pont` activé), cibles `Etape0` et `Etape0Editor` avec `BuildSettingsVersion.V8` et `EngineIncludeOrderVersion.Unreal5_9`, module de jeu vide. Plugin de type `Runtime`, chargement `Default`. `StartupModule` lit le chemin dans la variable `ETAPE0_LIB`, appelle `FPlatformProcess::GetDllHandle`, puis `GetDllExport` ; la commande `Etape0.Version` écrit `Etape0 version=1` au journal. Bibliothèque absente : erreur au journal, sans plantage.
- [ ] **Step 4:** Écrire `build-plugin.sh` : dans `steam-run`, `"$UE_ROOT/Engine/Build/BatchFiles/Linux/Build.sh" Etape0Editor Linux Development -Project=<chemin absolu>/Etape0.uproject -WaitMutex -NoHotReloadFromIDE -NoUBA`. `UE_ROOT` vaut `$HOME/UnrealEngine/5.9` par défaut.

Run: `essais/etape0/scripts/build-plugin.sh` → `Result: Succeeded` et `libUnrealEditor-Etape0Pont.so` présent.

En cas d'échec : lire la première erreur, corriger l'environnement (bibliothèques ajoutées comme NSS et NSPR), sans toucher au moteur. Si aucune solution après trois causes différentes traitées, **s'arrêter et rapporter** : la suite prévue par le document est un conteneur.

- [ ] **Step 5:** `run.sh` fixe `ETAPE0_LIB` et l'environnement de `scripts/editor.sh`, puis lance l'éditeur sur le projet avec les arguments reçus.

Run: `essais/etape0/scripts/run.sh -nullrhi -unattended -nosplash -ExecCmds="Etape0.Version,QUIT_EDITOR"` → journal contenant `Etape0 version=1`, code retour 0. Relancer avec `ETAPE0_LIB=/inexistant` → erreur au journal, pas de plantage.

- [ ] **Step 6:** Commit `etape 0 : plugin Unreal chargeant une bibliothèque Rust`.

---

### Task 2: Betaflight reproductible

**Files:**
- Create: `scripts/build-betaflight.sh`, `essais/etape0/config/etape0.txt`

**Interfaces:**
- Produces: `external/betaflight/obj/main/betaflight_SITL.elf` ; fichier de réglages lu par la tâche 3.

- [ ] **Step 1:** Script : clone superficiel de l'étiquette `2026.12.2` depuis `https://github.com/betaflight/betaflight.git`, refus si le commit n'est pas `f2dcc029b93038e3bb7db1f6add578cea8463cbb`, puis `make -j TARGET=SITL` dans `nix-shell`. Un second lancement ne refait rien.
- [ ] **Step 2:** `etape0.txt`, valeurs déjà essayées pour les cinq premières lignes :

```
set mag_calibration = 1,1,1
set acc_calibration = 0,0,0,1
set motor_pwm_protocol = PWM
feature -GPS
serial UART2 1 115200 57600 0 115200
set mag_declination = 20
set pid_process_denom = 1
set min_command = 1000
set max_aux_channels = 14
```

- [ ] **Step 3:** Dans un dossier vide de `travail/`, lancer le programme sous `unshare -rn` avec `--config <chemin absolu>`.

Expected: `eeprom.bin` créé, **aucun** `###ERROR` dans la sortie (le code retour ne prouve rien). Une ligne refusée se corrige ici.

- [ ] **Step 4:** Commit `etape 0 : Betaflight SITL reproductible`.

---

### Task 3: Boucle à 1 kHz avec Betaflight, sans Unreal

**Files:**
- Create: `packets.rs`, `sitl.rs`, `rt.rs`, `run.rs`, `bin/cadence.rs`, `bin/charge.rs`, `tests/sitl.rs`
- Modify: `lib.rs`

**Interfaces:**
- Consumes: programme et réglages de la tâche 2.
- Produces:

```rust
pub fn encode_fdm(t: f64) -> [u8; 144];          // drone posé, face au nord
pub fn encode_rc(t: f64) -> [u8; 40];            // manches au repos, désarmé
pub fn decode_motors(b: &[u8]) -> Option<[f32; 4]>;

#[repr(C)] #[derive(Clone, Copy, Default)]
pub struct E0Stats {
    pub state: u32,        // 0 arrêté, 1 démarrage, 2 marche, 3 erreur
    pub priority: u32,     // 0 normale, 1 nice -11, 2 temps réel
    pub steps: u64, pub replies: u64, pub late_steps: u64,   // retard > 1 ms
    pub wake_p50_us: f64, pub wake_p99_us: f64, pub wake_max_us: f64,
    pub max_gap_ms: f64,   // plus long trou entre deux réponses
}
pub extern "C" fn e0_start(elf: *const c_char, config: *const c_char, workdir: *const c_char) -> i32;
pub extern "C" fn e0_stats(out: *mut E0Stats) -> i32;    // 0 si écrit
pub extern "C" fn e0_last_error(buf: *mut c_char, len: usize) -> usize;
pub extern "C" fn e0_stop() -> i32;                      // attend la fin, répétable
```

`e0_start` rend 0 aussitôt ; l'attente de Betaflight se fait sur le thread de simulation, jamais chez l'appelant. −1 : déjà lancé ou argument invalide.

- [ ] **Step 1:** Tests des paquets, à voir échouer puis réussir.

```rust
#[test]
fn fdm_at_rest() {
    let b = encode_fdm(1.5);
    let f = |i: usize| f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
    assert_eq!(f(0), 1.5);
    assert_eq!((f(4), f(5), f(6)), (0.0, 0.0, -9.80665));
    let h = std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!((f(7), f(8), f(9), f(10)), (h, 0.0, 0.0, -h));
    assert_eq!((f(14), f(15), f(16)), (2.0, 48.0, 100.0)); // longitude, latitude, altitude
    assert_eq!(f(17), 101325.0);
}
#[test]
fn rc_at_rest() {
    let b = encode_rc(1.5);
    let c = |i: usize| u16::from_le_bytes([b[8 + 2 * i], b[9 + 2 * i]]);
    assert_eq!([c(0), c(1), c(2), c(3), c(4)], [1500, 1500, 1000, 1500, 1000]);
}
#[test]
fn motors_reject_bad_size() { assert!(decode_motors(&[0; 15]).is_none()); }
```

- [ ] **Step 2:** `sitl.rs`, dans cet ordre : contrôler que 9002, 9003, 9004 (UDP), 5761 et 5762 (TCP) sont libres ; créer l'eeprom par `--config` si elle manque, en cherchant `###ERROR` ; lancer Betaflight dans `workdir`, sortie vers `workdir/betaflight.log` ; attendre que 5762 accepte une connexion (10 s au plus), puis 1 s **avant tout paquet FDM**. Arrêt : SIGTERM, puis SIGKILL après 2 s.

Betaflight est lancé **depuis le thread de simulation**, avec `PR_SET_PDEATHSIG` : ce signal part quand le thread parent se termine, pas seulement le processus.

- [ ] **Step 3:** `rt.rs` : `fn raise(pid: i32) -> u32`, qui essaie `SCHED_FIFO` priorité 10, puis nice −11, sinon rend 0. Appelée pour le thread de simulation et dans `pre_exec` pour Betaflight.
- [ ] **Step 4:** `run.rs` : échéances absolues de 1 ms, sommeil puis boucle active sur les 100 dernières µs. À chaque pas : lire les moteurs sans attendre, envoyer FDM ; radio un pas sur deux. Retard de plus de 5 ms : l'échéance repart de l'instant présent. Les retards de réveil vont dans un histogramme à cases fixes de 1 µs jusqu'à 10 ms, sans allocation. Betaflight terminé : état 3, message, fin de la boucle.
- [ ] **Step 5:** Essais avec le vrai programme, `--test-threads=1`, sous `unshare -rn` avec `lo` activé :

```rust
#[test] fn one_khz_ten_seconds()   // state == 2, replies/steps >= 0.99
#[test] fn port_busy_is_explained() // 9003 déjà ouvert : state == 3, message contenant "9003", aucun processus lancé
#[test] fn killed_betaflight()     // SIGKILL sur l'enfant : state == 3 en moins de 1 s, e0_stop rend 0
#[test] fn restart_twenty_times()  // 20 e0_start/e0_stop : aucun enfant restant
#[test] fn runs_without_priority() // RLIMIT_RTPRIO et NICE à 0 : priority == 0, state == 2
```

- [ ] **Step 6:** `cadence <secondes>` lance l'essai et affiche une ligne `clé=valeur` par champ. `charge <threads> <secondes>` occupe les processeurs.

Run: `cadence 60` seul, puis avec `charge 24 60` à côté. Noter les deux résultats, avec la priorité obtenue. Sans priorité, un mauvais résultat sous charge est attendu, pas un échec.

- [ ] **Step 7:** Commit `etape 0 : boucle 1 kHz avec Betaflight`.

---

### Task 4: Les trois ensemble dans Unreal

**Files:**
- Modify: `essais/etape0/unreal/Plugins/Etape0Pont/**`, `run.sh`

**Interfaces:**
- Consumes: l'API C de la tâche 3, résolue par `GetDllExport`.
- Produces: `UEtape0Subsystem : UGameInstanceSubsystem` ; ligne de journal par seconde commençant par `ETAPE0` avec tous les champs de `E0Stats` et `frame_ms`.

- [ ] **Step 1:** Déclarer `E0Stats` côté C++ avec `static_assert(sizeof(FE0Stats) == 64)`, et le même contrôle en Rust.
- [ ] **Step 2:** `Initialize` appelle `e0_start` avec les chemins des variables `ETAPE0_ELF`, `ETAPE0_CONFIG`, `ETAPE0_TRAVAIL` ; `Deinitialize` appelle `e0_stop`. Statistiques lues chaque seconde et affichées à l'écran.
- [ ] **Step 3:** Contrôles automatiques, projet lancé avec `-game -nullrhi -unattended` :
  - 30 s de marche : `state=2`, `replies/steps` ≥ 0,99 ;
  - fermeture normale : plus aucun Betaflight de l'essai ;
  - `kill -9` sur l'Unreal **de l'essai** seulement : plus aucun Betaflight après 3 s ;
  - Betaflight tué : `state=3` au journal, Unreal continue.
- [ ] **Step 4:** 20 cycles Play/Stop par la commande `Etape0.Cycles 20`, qui alterne `e0_start` et `e0_stop` avec 2 s de marche. Expected: `cycles=20 restants=0`.
- [ ] **Step 5:** Commit `etape 0 : Betaflight et Rust dans Unreal`.

---

### Task 5: Mesures finales et décision

**Files:**
- Create: `docs/etudes/2026-12-27-etape-0-resultats.md`
- Modify: section 13 du document de conception (résultat en une ligne) ; `CLAUDE.md` (commandes de compilation vérifiées)

- [ ] **Step 1:** Niveau d'essai simple, à l'écran : sol, ciel, 200 cubes éclairés, caméra mobile. Mesurer 60 s en 1080p puis en 4K, à 60 Hz, avec Lumen puis sans : durée d'image moyenne et p99.
- [ ] **Step 2:** Prévenir l'utilisateur, puis mesurer la cadence 60 s dans chaque cas : Unreal au repos ; Unreal affichant le niveau ; compilation de shaders (cache local de l'essai vidé). Le refaire une fois le réglage de priorité actif (`ulimit -r` = 20).
- [ ] **Step 3:** Rapport : commandes exactes, tableau mesuré contre seuil, problèmes rencontrés, décision.

| Mesure | Seuil |
|---|---|
| Plugin compilé et chargé sous NixOS | oui |
| Réponses par paquet, 60 s | ≥ 0,99 |
| Pas en retard | < 0,1 % |
| Réveil p99, priorité active | < 200 µs |
| Trou maximal sous compilation de shaders, priorité active | ≤ 20 ms |
| Processus restants après fermeture, plantage et 20 cycles | 0 |
| Image en 1080p | mesurée, pour choisir les réglages graphiques |

**Décision** : tout est tenu → plan de l'étape 1. Cadence seule en échec avec la priorité → cœurs réservés, puis approche B (programme séparé). Compilation impossible → conteneur. Sans le réglage de priorité, les deux lignes concernées sont notées « non mesurées », jamais « réussies ».

- [ ] **Step 4:** Commit `etape 0 : résultats et décision`.
