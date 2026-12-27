# Étapes 2 à 5 : du premier vol à l'API C — plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:test-driven-development. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Faire voler le drone simulé avec le vrai Betaflight à 1 kHz, avec radio, décor complet, journal rejouable, et une API C prête pour Unreal.

**Architecture:** `drone-runtime` contient `Sim`, un pas de 1 ms sans thread ni horloge, testable avec un faux contrôleur ; et `Session`, qui l'exécute dans son thread avec Betaflight. `drone-headless` et `drone-cabi` ne sont que deux façades de `Session`.

**Spec:** `docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md`, sections 5, 6, 8 à 13. En cas de doute, il fait foi.

## Global Constraints

Celles du plan de l'étape 1, plus :
- Dans la boucle à 1 kHz : ni allocation, ni verrou, ni écriture disque, ni attente de Betaflight.
- Toute durée de simulation est comptée en pas de 1 ms ; l'horloge réelle n'existe que dans `Session`.
- Un essai avec le vrai Betaflight est `#[ignore]` et passe par `scripts/isoler.sh`.

## Review Focus

1. PC en veille puis réveillé : la simulation reprend sans rafale.
2. Betaflight muet, puis de retour : gel, puis reprise ; jamais de blocage définitif.
3. Réapparition demandée en pause, ou deux fois de suite.
4. Radio débranchée pendant la pause ou la réapparition.
5. Fermeture pendant le démarrage de Betaflight : tout s'arrête en moins de 3 s, sans processus restant.

---

### Task 1: `drone-runtime::Sim`

**Produces:**
```rust
Sim::new(SimConfig { params, world, env, start: Pose, seed }) -> Sim
Sim::tick(&mut self, fc: &mut impl FlightController, rc: Option<[u16; 16]>, attitude: Option<AttitudeReport>) -> Tick
Sim::{set_paused, reset, set_environment, state, step_index, phase}
enum Phase { Flying, Paused, Frozen, Respawning }
```
- [ ] Tests avec un faux contrôleur : commande gardée 20 ms puis gel, reprise à la réponse ; pause : temps +1 ns par paquet, état inchangé, voies tenues ; réapparition : gyro qui décrit la rotation sur 0,2 s, moteurs nuls, voie d'armement basse jusqu'à ce que le pilote l'ait baissée ; voies à 500 Hz ; radio absente : aucune voie ; environnement refusé drone armé ; aucune allocation ; mêmes entrées, mêmes états.

### Task 2: `Session` et boucle 1 kHz

**Produces:** `Session::start(SessionConfig, Box<dyn RcSource>) -> Result<Session>`, `snapshot()`, `sample(delay_s)`, `poll_events()`, `stats()`, `set_paused`, `reset`, `shutdown`.
- [ ] Cadence : sommeil puis courte attente active ; plus de 5 ms de retard : la simulation ralentit ; retards comptés.
- [ ] Thread MSP : état, blocages et attitude ; suspendu en pause.
- [ ] Betaflight arrêté avec code 0 : relancé. Plantage : événement, simulation gelée, relance sur demande.

### Task 3: `drone-headless`, premier vol

**Commandes :** `vol` (vol scripté et contrôles), `mesure --secondes N`, `radio` (étalonnage guidé), `rejeu <fichier>`.
- [ ] Vol scripté avec le vrai Betaflight : armement, montée, stationnaire, tonneau en Acro ; critères de la section 12 (axes, taux ±5 %, réponse gyro vers moteurs, perte radio, pause 10 s, réapparition 20 essais).
- [ ] Mesures seul et sous charge, avec priorité ; recherche des creux de réponses de l'étape 0.

### Task 4: collisions complètes (`drone-core`)

**Produces:** `World::{empty(), flat(z), from_scene(&dscol::Scene) -> Result<World, WorldError>}` ; `Impact` gagne `object_id: u64`.
- [ ] Section 8 : BVH par maillage, balayage continu, capsules, frottement et restitution des matériaux, arêtes internes neutralisées.
- [ ] Tests de la section 12, ligne « Contacts » ; aucune allocation en vol ; p99 < 150 µs avec contacts.

### Task 5: journal de vol et rejeu

**Produces:** `Recorder` (thread disque), `Replay::open(path)`, rejeu bit à bit.
- [ ] Blocs versionnés, bloc inconnu ignoré, fichier coupé lisible jusqu'à la coupure ; empreinte de l'état chaque seconde.

### Task 6: `drone-cabi`

**Produces:** `ds_get_api(version)`, groupes Session, Place et Réglages ; en-tête C généré ; programme de test en C.
- [ ] Tailles et décalages vérifiés des deux côtés ; `catch_unwind` partout ; panic provoqué ; 20 cycles sans processus restant.
