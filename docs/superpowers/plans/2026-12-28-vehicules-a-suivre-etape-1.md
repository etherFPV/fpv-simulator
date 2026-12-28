# Véhicules à suivre, étape 1

**But** : trois leçons jouables sur `terrain-ecole`. Une voiture en volumes simples roule en boucle ; le joueur la garde dans l'image de sa caméra. On filme et on suit : la toucher est une faute.

**Conception** : « Véhicules à suivre », approuvée le 28/12/2026 (décision 80). Tous les seuils y sont [supposé]. **Hors de cette étape** : modèles 3D, son, arrêts, graine, parcours ouvert, autres niveaux, Acro, note.

Lu dans `groupe-5` à 554c824, `lecons-menu` à a20b70b et `duel-jeu` à 89aa690. Rien n'a été compilé ni mesuré pour ce plan. Les chemins sans préfixe partent de `rust/crates/`.

## Attend
- **Fusionnés d'abord** : écrans des leçons (`lecons-menu`), puis duel (`duel-suite`). Les deux touchent `Game`, `Session`, `drone-cabi` ou `Plugins/`. Relire ensuite les signatures ci-dessous.
- **API C** : prochain numéro libre après 26, pris une seule fois, à la tâche 9. Une seule branche ; rien à demander pour les cartes.

## Règles communes
- Rust décide, Unreal affiche. `drone-rules` : ni horloge, ni fichier, ni allocation dans un pas.
- `drone-core` ne change pas. Sans véhicule : mêmes vols, mêmes journaux, mêmes empreintes.
- Chaque essai est vu échouer une fois, en cassant la règle citée. Avec Betaflight : `#[ignore]`. Un seuil manqué s'écrit ici ; il ne bouge pas.
- Mots à l'écran : « véhicule », « cadre », « suivre » ; jamais « cible » ni « verrouillé ».

## Pièges relevés dans le code
| Piège | Réponse |
|---|---|
| Progression rangée par empreinte de `Lesson::to_toml`, qui écrit `SCHEMA` ; `Mode::to_toml` aussi, pour les records | `SCHEMA` reste à 1 ; schéma écrit selon le contenu (tâches 1 et 2) |
| `probe` (`drone-rules/src/mode.rs:82`) refuse le schéma 2 avant toute lecture | Version la plus récente donnée par l'appelant (tâche 2) |
| Cercle de S1 : quatre arrondis bout à bout, aucune ligne droite | Égalité permise, à 1 mm près (tâche 3) |
| `Lead` mélange calcul et limites d'un drone (`CHANGE`, `TURN_SHARE`) | Limites en paramètres, mêmes opérations dans le même ordre (tâche 4) |
| `drone-rules` ne connaît pas le décor | Le rayon se lit dans `Referee`, qui donne un oui ou non (tâche 6) |
| Angle et champ de caméra réglés dans Unreal seulement | Donnés avant `start`, écrits au journal (tâches 6 et 9) |
| `drone-cabi/src/game.rs:222` traite chaque `Outcome` | Nouvelle fin ajoutée dans le même commit (tâche 5) |

## Partie Rust
### 1. Preuve que rien ne se perd (à faire avant tout autre changement)
Fichiers : `drone-rules/tests/format.rs`, `drone-runtime/tests/progression.rs` (nouveau : il lui faut `drone-rules` et `drone-profile`).
- [ ] Noter en toutes lettres dans l'essai les empreintes `rules_blake3` d'aujourd'hui : leçons 1 à 5 et chaque mode livré.
- [ ] Écrire une progression et un record avec ces empreintes notées, puis les relire avec celles calculées depuis les fichiers livrés.
- **Vu échouer** : `SCHEMA` mis à 2, l'essai doit tomber pour les leçons **et** les modes. **Critère** : essai fusionné ou poussé seul, avant la tâche 2 ; plus jamais modifié ensuite.
### 2. Format de leçon avec un véhicule
Fichiers : `drone-rules/src/actor.rs` (nouveau), `lesson.rs`, `mode.rs`, `lib.rs`, `tests/format.rs`.
```rust
pub(crate) fn probe(text: &str, newest: u32) -> Result<String, ModeError>;   // modes : 1 ; leçons : 2
pub struct Actor { pub id: String, pub vehicle: Vehicle, pub speed_mps: f64, pub turn_mps2: f64,
                   pub path_m: Vec<[f64; 3]>, pub start_m: f64, pub frame: Frame }
pub struct Frame { pub side_deg: f64, pub up_deg: f64, pub distance_m: [f64; 2],
                   pub height_m: [f64; 2], pub around_deg: Option<[f64; 2]> }
pub enum Vehicle { Compact }                                                 // « compacte »
impl Vehicle { pub fn half_m(self) -> DVec3; pub fn wheels(self) -> [DVec2; 4]; }
// Lesson : pub actor: Option<Actor>, pub advised_tilt_deg: Option<f64>
```
- [ ] Schéma 2 exigé avec `[[actor]]` ou `[camera]`, refusé sans ; `to_toml` écrit 1 ou 2 selon le contenu, et n'écrit pas un bloc absent.
- [ ] `rules_blake3` ignore l'angle conseillé, comme les textes.
- [ ] Mesures `framed_s`, `lost_s`, `actor_distance_m`, `actor_side_deg`, avec `target` = nom du véhicule. Les deux premières repartent à chaque étape ; `framed_s min` compte dans le temps permis.
- [ ] Limites de la conception, section 7 : un véhicule, 64 points, vitesses, rayons, bornes dans l'ordre. Voiture de 4,0 × 1,8 × 1,5 m [supposé].
- **Vu échouer** : écrire toujours 2, la tâche 1 tombe. Laisser `probe` accepter 2 pour tous, un mode de schéma 2 n'est plus dit « plus récent ». **Critère** : 30 fichiers faux de plus refusés sans plantage ; écrit puis relu, même leçon.
### 3. Tracé arrondi
Fichier : `drone-rules/src/actor.rs`.
```rust
/// Boucle fermée, à plat, un point tous les 10 cm au plus ; commence à la fin du premier arrondi.
pub fn rounded(path_m: &[[f64; 3]]) -> Result<Vec<Dot>, BadPath>;            // BadPath { point, why }
```
- [ ] Droites et arcs, dans les deux sens de virage. À une jonction, garder la courbure de l'arc : la vitesse y est limitée.
- [ ] Deux arrondis voisins peuvent remplir tout le segment, à 1 mm près ; au-delà, refus avec le numéro du point.

| Essai | Critère | Échoue si |
|---|---|---|
| S1 : (11, 11), (−11, 11), (−11, −11), (11, −11), rayons 11 | accepté ; 69,1 m ; premier point (0, 11), vers l'ouest | l'égalité est refusée |
| S1 avec un rayon de 11,01 | refusé, point nommé | la tolérance est trop large |
| Boucle de S2 | 290,4 m à 1 cm près ; premier point (0, 20), vers le nord | le premier arrondi est compté |
| Points alignés, demi-tour, points confondus | refus, jamais de valeur non finie | l'angle n'est pas contrôlé |
### 4. Allure de voiture, sans toucher à la poursuite
Fichiers : `drone-rules/src/lead.rs`, `tests/lead.rs`.
```rust
pub fn with_limits(route: Route, cap: impl Fn(&Dot) -> f64, change_mps2: f64, from: &[f64]) -> Option<Lead>;
```
- [ ] **D'abord** noter les empreintes des poses du drone de tête, bit à bit, sur 3 tours des trois niveaux de `bando` et `boucle-du-club`.
- [ ] `Lead::new` appelle `with_limits` avec ses valeurs d'aujourd'hui ; `Lead` garde `change_mps2` pour `start`. `Route`, `motion` et `pose` ne changent pas.
- [ ] Voiture : `cap` = la plus petite de la vitesse et de √(`turn_mps2` ÷ courbure) ; 2 m/s² en ligne [supposé].
- **Vu échouer** : `change_mps2` de la voiture donné au drone de tête, les empreintes changent. **Critère** : empreintes égales ; S2 fait 68,75 m en 15 s et quitte la ligne droite à 19,65 s ; S3 finit ses deux premiers virages à 18,0 et 23,9 s ; tous à 0,1 près.
### 5. Règles du suivi
Fichiers : `drone-rules/src/follow.rs` (nouveau), `attempt.rs`, `measure.rs`, `game.rs`, `drone-cabi/src/{game,types}.rs` (seulement la nouvelle fin), `tests/follow.rs`.
```rust
pub struct Camera { pub place_m: DVec3, pub tilt_rad: f64, pub fov_h_rad: f64, pub aspect: f64 }
pub struct FollowSetup { /* véhicule, Lead, hauteurs du sol, cadre, caméra ; serde, comme ChaseSetup */ }
impl FollowSetup { pub fn pose(&self, view: &FollowView, game_ns: u64) -> (DVec3, DQuat); }
pub struct FollowView { pub go_ns: Option<u64>, pub framed_ns: u64, pub lost_ns: u64, pub out: Option<Lost> }
pub enum Lost { Hidden, OffImage, TooFar, TooNear, TooHigh, TooLow, Aside }   // premier vrai, dans cet ordre
impl Game { pub fn hide(&mut self, hidden: bool); }                           // Outcome::HitVehicle
```
- [ ] Angles dans le repère de la caméra ; le plus étroit du cadre et de l'image compte. Hauteur, distance et place depuis le centre du véhicule.
- [ ] Départ : cadré 1 s, ou 10 s après le décollage. Compteurs à zéro à ce moment. Fin d'essai : il continue ; réapparition : il revient à sa place. Caché moins de 0,5 s : sans effet.
- [ ] Contact : boule du drone contre boîte tournée du véhicule, à chaque pas ; l'essai finit par `HitVehicle`, avant toute réussite du même pas.
- [ ] Pose : hauteur et pente lues dans la table ; ni inclinaison en virage, ni allocation.

| Essai, trajectoires fabriquées | Critère | Échoue si |
|---|---|---|
| S1, caméra à 10°, 2,5 m au-dessus du véhicule, nez fixe ; puis nez qui suit | échec ; 20 s cadrées, aussi avec les cadres normal et expert | le nez est ignoré |
| 29,9° puis 30,1° ; caméra à 10° puis 25° ; champ de 50° | cadré, non ; résultats différents ; l'image limite | la caméra de la fiche sert toujours |
| Non cadré 9 s avant le départ, puis 4,9 et 5 s après | rien ; rien ; échec | le temps perdu court trop tôt |
| Caché 0,4 puis 0,6 s | rien ; `Hidden` | — |
| Traversée à 60 m/s ; passage à 10 cm | `HitVehicle` ; rien | — |
| Lectures à 30, 60 et 144 images/s, pause de 10 s | mêmes poses au bit près | la pose dépend de l'appel précédent |
| `tests/no_alloc.rs`, `examples/cout_regles.rs` avec un véhicule | aucune allocation ; p99 sous 10 µs | — |
### 6. Préparation, vue et journal
Fichiers : `drone-runtime/src/follow.rs` (nouveau), `game.rs`, `session.rs`, `journal.rs`, `tests/journal.rs`.
```rust
pub fn prepare(lesson: &Lesson, camera: Camera, course: &Course, world: &World) -> Result<Option<FollowSetup>, FollowRefused>;
// GameSetup : pub follow: Option<Arc<FollowSetup>> ; Session : pub fn vehicle(&mut self, p: &PoseSample) -> Option<(DVec3, DQuat)>
```
- [ ] Sol sous les quatre roues par `World::ray`, le long de la boucle. Refus avec l'endroit : sol absent, saut de 10 cm, pente de 15 %, décor à moins de 0,5 m de la boîte, départ du drone à moins de 5 m [supposé].
- [ ] Vue depuis la place demandée : cachée plus de 1,5 s, ou plus de 40 % du temps : refus. En S1, cette place est le départ.
- [ ] `Referee::step` : un rayon toutes les 10 ms, de la caméra au centre du véhicule, puis `Game::hide`.
- [ ] Journal : bloc `follow` seulement s'il existe, donc journaux d'avant inchangés.
- **Vu échouer** : rayon compté depuis l'heure et non depuis les pas, le rejeu diffère. **Critère** : S1 à S3 acceptées sur `terrain-ecole` ; tracés dans le préau, hors du sol ou trop pentus refusés ; essai rejoué avec mêmes événements, mêmes dates ; un journal d'avant se rejoue.
### 7. Caméra conseillée et leçons livrées
Fichiers : `drone-rules/src/follow.rs`, `drone-runtime/src/catalog.rs`, `extensions/etherfpv.base/`.
```rust
pub enum CameraAdvice { Good, StayLow, Impossible { max_tilt_deg: f64 } }
pub fn camera_advice(actor: &Actor, advised_tilt_deg: f64, camera: &Camera) -> CameraAdvice;
```
- [ ] `regarder-passer` (S1), `suivre-derriere` (S2), `suivre-virages` (S3) : valeurs faciles, Angle, textes en français et en anglais, conseils sur distance et côté. S1 conseillée après la leçon 2, S2 après la 3, S3 après S2.
- [ ] Le contrôle complet d'un contenu et `drone-headless contenu --sceller` appellent `prepare` sur la carte nommée. Version suivante de `etherfpv.base`.
- **Vu échouer** : S2 avec l'ancien cadre expert (25°), caméra à 25° : `Impossible` attendu. **Critère** : à 25°, S1 et S2 faciles rendent `StayLow`, et une place permise existe ; à 10°, `Good` ; plus grand angle de S1 : 34,8° depuis le départ (voiture à 11 m), 37,7° si le drone recule à 25 m.
### 8. Vols avec le vrai Betaflight
Fichiers : `drone-pilot/src/pilot.rs`, `drone-headless/src/lesson.rs`, `scripts/vols.sh`.
- [ ] Nouvel `Order` en Angle : suivre une place mobile, le nez tourné vers un point (`Hold` tient un point fixe et ne le tourne pas). Reprendre `Camera` et `Hands` du duel seulement si elles servent telles quelles.
- [ ] `drone-headless lecon` : S1 et S2 réussies, puis S2 trop près, qui touche la voiture. Un vol de chaque dans `vols.sh`.
- **Vu échouer** : nez jamais tourné, S1 échoue. **Critère** : 5 réussites sur 5 en S1 et en S2, 5 graines ; `HitVehicle` au vol fautif ; `complet` reste sous 5 min. Cela prouve que c'est faisable, pas que c'est facile.

## Partie Unreal, après une relecture indépendante de la partie Rust
### 9. API C
Fichiers : `drone-cabi/src/{lib,types,session,game}.rs`, `scripts/essai-c.sh`.
- [ ] `set_camera(session, tilt_rad, fov_h_rad, aspect)` avant `start` ; après, `DS_ERROR_STATE`. Sans appel : caméra de la fiche, 16:9.
- [ ] `get_vehicle(session, delay_s, DsVehicle*)` : pose au même retard que `sample`, demi-côtés, roues, cadre, temps cadré et demandé, raison de perte, caché. `camera_check` : conseil de la tâche 7, sans session.
- **Vu échouer** : `set_camera` accepté en vol. **Critère** : numéro d'API augmenté une fois ; pose égale à celle de `Session::vehicle`.

### 10. Voiture et affichage
Fichiers : `Plugins/DroneSim/Source/DroneSim/Private/DroneVehicle.{h,cpp}` (nouveaux), `DroneLessonFlight.*`, `DronePawn.cpp`, `DroneSimSubsystem.cpp`, `Plugins/DroneUi/` (avertissement avant le vol, textes).
- [ ] Voiture en formes de base d'Unreal, quatre roues qui tournent et braquent, sans collision ; transparente après un contact.
- [ ] Coins pleins si cadrée, ouverts sinon ; flèche au bord si hors de l'image ou cachée ; limites du cadre ; distance et temps cadré ; une seule raison de perte.
- [ ] Résultat : part du temps cadré, raison la plus fréquente, un conseil. Le reste vient des écrans de leçon.
- [ ] Avant le vol : « reste bas » ou « impossible avec cette caméra », avec l'angle le plus grand. Changer angle ou champ pendant un essai est refusé, ou l'arrête sans le compter.
- **Vu échouer** : pose lue sans le retard de l'image, la voiture se décale des coins. **Critère** : essais de `DroneSim` et `DroneUi`, en français et en anglais.
### 11. Essai dans le jeu
Fichier : `scripts/unreal.sh`.
- [ ] `essai-vehicule` : S1 par les voies d'essai, réussie, puis nez fixe : échec et conseil. Captures regardées, jour et nuit.
- [ ] Coût : même vol avec et sans voiture, 1080p, machine calme. **Critère** : 1 ms de plus au p99 au plus [supposé], image sous 16,6 ms.
- [ ] Aucun mot refusé dans les textes ; `scripts/verifier.sh complet` ; seconde relecture ; demande en brouillon.
- [ ] **Essai jouable de l'utilisateur** : S1 à S3, dix essais chacune. S2 jamais réussie, ou toujours du premier coup : revoir les seuils **avant** de livrer, car les changer ensuite remet leur progression à zéro.

**Limites à écrire dans la notice** : le drone n'est pas repoussé par la voiture ; l'air qu'elle déplace est ignoré ; ses vitesses et ses virages ne sont calés sur aucun vrai véhicule.
