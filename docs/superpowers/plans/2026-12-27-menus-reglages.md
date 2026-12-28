# Menus : commandes, réglages et vol, étapes 2 et 3

**But** : tout régler dans le jeu, à la radio seule, et voler sans surprise à la reprise ni à une radio perdue.
**Document** : conception de l'interface, étapes 2, 3a et 3b (section 12), sections 4.2, 4.4, 5 à 7, 10 et 13, approuvée le 27/12/2026. L'étape 4 (réglages Betaflight réels dans le jeu) vient après et n'est pas ici.
**Départ** : `main` à fb4219b. Déjà livrés par « Menus reliés au catalogue » : accueil par défaut, choix réels, pause, retour, second vol, `interface.toml` abîmé mis de côté.

## Contraintes
- Aucune dépendance nouvelle. Betaflight reste un processus à part, sans code copié : seuls des faits (noms, bornes) et des formules publiques, comparés au vrai programme par des essais.
- Une valeur sans source est étiquetée [supposé]. Aucun seuil changé pour réussir.
- Rien n'est écrit chez le pilote avant sa validation ; l'état d'avant reste toujours lisible.
- Chaque essai est vu échouer une fois, en cassant la règle citée.
- Un menu non livré est absent. « Sans effet ici » n'est jamais caché.

## Lots
| Lot | Livraison | Touche `drone-cabi` ou `Plugins/` | Attend |
|---|---|---|---|
| **A. Betaflight** | lire et appliquer les réglages V1 | non | rien |
| **B. Radio** | reprise, assistant, étalonnage gardé | non | rien |
| **C. Écrans avec le faux** | étape 2 à l'écran | **oui** (`DroneUi`) | météo, aspect des cartes, lot A des modes |
| **D. API radio** | étape 3a | **oui** (`drone-cabi`, `DroneSim`) | C fusionné |
| **E. Liaison au vol** | étape 3b, commandes et vol | **oui** | D fusionné |
| **F. OSD** | étape 3b, affichage en vol | **oui** | E ; OSD du chronomètre fusionné |

- A et B : cette branche, `menus-reglages`. C, D, E et F se suivent, une seule branche ouverte à la fois.
- Une relecture par lot. D prend **le numéro d'API libre suivant** au moment de sa réunion avec `main`.

# Lot A : réglages Betaflight, `drone-bf-link`
Fichiers : `src/{rates,tuning}.rs` nouveaux, `src/{eeprom,process,error,lib}.rs`, `tests/reglages.rs`.
```rust
pub enum RatesType { Betaflight, Raceflight, Kiss, Actual, Quick }
impl RatesType { pub fn limits(self) -> [u16; 3]; }            // rc_rate, srate, expo
pub struct AxisRates { pub rc_rate: u16, pub srate: u16, pub expo: u16, pub limit: u16 }
pub struct Rates { pub kind: RatesType, pub axes: [AxisRates; 3] }
impl Rates {
    pub fn preset(kind: RatesType, preset: Preset) -> Self;    // Soft, Normal, Sharp
    pub fn deg_s(&self, axis: usize, stick: f64) -> f64;       // courbe à dessiner
}
pub struct Tuning { pub rates, pub angle_limit, pub angle_p_gain, pub throttle_limit, pub throttle_percent,
                    pub angle_switch: Option<AngleSwitch> }
impl Tuning { pub fn validate(&self) -> Result<(), TuningError>; }
impl TuningState {
    pub fn read(paths: &SitlPaths, cancelled: &dyn Fn() -> bool) -> Result<Self, LinkError>;
    pub fn apply(&self, paths, required: &Required, wanted: &Tuning, cancelled) -> Result<Self, LinkError>;
}
pub struct EepromVersion { /* … */ pub note: Option<(u64, VersionReason)> }   // date Unix, raison
```
Ordre d'`apply` : bornes ; fichier inchangé depuis la lecture ; version gardée ; lignes changées appliquées sur une **copie** ; Betaflight relancé **sur cette copie** ; chaque valeur et les réglages requis relus ; enfin seulement, remplacement d'un coup.
- [x] `one_step_beyond_each_bound_is_refused` : chaque type, chaque borne, un de plus : refus avant tout envoi.
- [x] `betaflight_shaves_exactly_at_our_bounds` (vrai Betaflight) : 255 partout, ce que Betaflight garde est notre table. Vu échouer avec 210 au lieu de 200.
- [x] `rates_are_kept_and_followed_in_every_type` (vrai Betaflight) : valeurs aux bornes relues après relance ; vitesse demandée par Betaflight à 2 °/s près de notre courbe, cinq positions du manche, signe compris (lacet à l'envers dans Betaflight). A trouvé deux erreurs dans nos formules (Raceflight et Quick).
- [x] `limits_angle_and_throttle_change_the_flight` (vrai Betaflight, armé) : vitesse maximale, angle, force d'Angle, interrupteur déplacé, limite des gaz : chacun change les moteurs ou la consigne.
- [x] `a_failed_change_leaves_the_settings_untouched` (vrai Betaflight) : arrêt pendant l'écriture, arrêt pendant la relance, réglage requis manquant, fichier changé entre-temps : eeprom d'avant au bit près. Le fichier est aussi comparé à chaque instant de l'application. Vu échouer en remplaçant avant la relecture.
- [x] `a_line_refused_by_betaflight_changes_nothing` ; `numbers_never_survive_a_change_of_rates_type` ; `the_angle_switch_never_takes_the_place_of_arming`.
- [x] `a_version_says_when_and_why_and_old_ones_stay_readable`.
- [x] `a_preset_feels_the_same_in_every_type` : trois forces, à 2 % près d'un type à l'autre.

Après relecture, chacun vu échouer d'abord :
- [x] `two_changes_at_once_never_mix` (vrai Betaflight) : un seul gagne, l'autre lit « déjà en cours ». Verrou `reglages.verrou` dans le dossier du drone.
- [x] `a_file_changed_during_the_check_is_not_overwritten` (vrai Betaflight) : fichier relu juste avant son remplacement.
- [x] `same_numbers_are_fine_when_the_response_is_the_same` : de Betaflight à Kiss à force égale ; avec de l'expo, refus.
- [x] `a_linked_mode_keeps_its_place` ; `angle_already_on_the_arm_channel_blocks_nothing_else` : `angle_moved_off_arm()` donne la plage à proposer, sur AUX2.
- [x] `a_restore_already_done_is_never_an_error` ; `a_repair_already_done_is_never_an_error` : `Ok(Some(…))`, un avertissement.

# Lot B : radio, `drone-radio`
Fichiers : `src/{calibration,mapper,wizard,device,shared,thread}.rs`, leurs essais ; `drone-headless/src/radio.rs` (débranchement).
```rust
pub enum ResumeBlock { NoDevice, ArmSwitch, Throttle, Sticks }
impl Mapper { pub fn resume_block(&self) -> Option<ResumeBlock>; pub fn pilot(&self) -> Option<[u16; 16]>; }
impl ResumeCountdown { pub fn update(&mut self, time_s: f64, block: Option<ResumeBlock>) -> f64; }  // 0 : reprendre
pub struct RadioStatus { /* … */ pub pilot, pub resume_block, pub pause_presses: u32, pub respawn_presses: u32 }
pub struct Calibration { /* … */ pub deadzone_percent: u8, pub pause: Option<Switch>, pub respawn: Option<Switch> }
impl CalibrationWizard {
    pub fn advance(&mut self, time_s: f64) -> Result<WizardStep, WizardError>;   // geste tenu, sans clavier
    pub fn skip(&mut self) -> WizardStep;
    pub fn device_lost(&mut self);
}
pub fn choose_device<'a>(devices: &'a [DeviceInfo], wanted: Option<&DeviceId>) -> DeviceChoice<'a>;
```
- [x] `resuming_waits_for_centered_sticks_during_the_whole_countdown` : un manche hors du centre bloque et remet le décompte à trois secondes [supposé].
- [x] `an_arm_switch_already_high_is_never_learned_upside_down` : refus, puis bascule demandée ; attendre ne valide pas. Une voie vraiment à l'envers reste possible. Idem pour un bouton.
- [x] `unplugging_at_any_step_starts_again_and_still_succeeds` : à chacune des dix étapes.
- [x] `held_gestures_are_enough_to_finish` : tout l'étalonnage à la radio seule, main qui tremble, un seul refus par geste ; Angle gardé par roulis à gauche.
- [x] `the_replaced_calibration_stays_readable` : l'ancien reste sous `.precedent.toml` ; un étalonnage refusé ne touche à rien.
- [x] `a_file_from_before_the_new_fields_is_still_read_and_unchanged` : fichier écrit par le code d'avant.
- [x] `pause_and_respawn_switches_command_the_game_and_never_the_drone` ; `a_dead_zone_hides_small_errors_and_keeps_both_ends` ; `game_switches_and_dead_zone_are_checked` ; `the_device_is_never_changed_in_silence`.

Après relecture, chacun vu échouer d'abord (le dernier, en cassant la règle) :
- [x] `the_last_clear_gesture_chooses_the_arm_switch` : deux commandes bougées ou rien de tenu : on redemande.
- [x] `rolling_left_for_long_skips_a_single_step` : retour au centre exigé entre deux étapes passées.
- [x] `after_unplugging_a_paused_flight_the_sticks_must_be_read_again_centered_and_low`.
- [x] `lowering_the_arm_switch_while_paused_is_announced` : `RadioStatus::resume_disarms`, à afficher par le lot E avant le décompte.
- [x] `a_switch_with_one_button_per_position_can_arm` ; `a_switch_that_moves_an_axis_and_buttons_can_arm` : deux ou trois positions ; l'axe est retenu, ses boutons ne servent plus à part.
- [x] `a_rest_taken_off_center_is_taken_again` : message, puis repos repris manches relâchés.
- [x] Interrupteur haut après un rebranchement : `ResumeBlock::ArmSwitch` tout de suite.

**Limite connue** : un interrupteur à un bouton par position, armé au repos malgré la consigne, est appris à l'envers : rien dans ses boutons ne dit où est « armé ».

**Limite connue** : `Mapper::set_owner` ne refuse encore que les gaz. Un refus de plus dans `OwnerRefusal` demande un code dans `drone-cabi`, réservé à la météo aujourd'hui. Tant que le lot D n'est pas fait, **le jeu reprend comme avant**.

# Lot C : écrans de l'étape 2, avec le faux simulateur
Fichiers : `Plugins/DroneUi` seulement (modèle, vue, faux, textes FR et EN, essais), `scripts/ui.sh`.
```cpp
enum class EDroneUiScreen : uint8 { …, Controls, Wizard, Betaflight, Versions, Image, Sound, Osd, Access, Problem };
struct FDroneUiWizard { EDroneUiWizardStep Step; double Held; bool bOptional; FDroneUiMessage Error; TStaticArray<double, 4> Sticks; };
struct FDroneUiTuning { int32 RatesType; TStaticArray<FDroneUiAxisRates, 3> Axes; int32 AngleLimit, AngleGain, ThrottleType, ThrottlePercent, AngleAux; };
// IDroneUiBackend
virtual TArray<FDroneUiPilotDevice> Devices() const = 0;       // nom, état : lu, refusé, étalonné
virtual void ChooseDevice(int32 Index) = 0;
virtual void StartWizard() = 0;  virtual void WizardAct(EDroneUiWizardAct Act) = 0;  // Confirm, Skip, Save, Cancel
virtual TOptional<FDroneUiWizard> Wizard() const = 0;
virtual bool HasTuning() const = 0;                             // faux avant l'étape 4 : l'entrée est absente
virtual void ReadTuning() = 0;  virtual void ApplyTuning(const FDroneUiTuning&) = 0;
virtual TOptional<FDroneUiProblem> Problem() const = 0;         // texte, ce qui est gardé, gestes
```
`FDroneUiPrefs` gagne : appareil choisi, OSD élément par élément et sa taille, unités, son, angle de caméra et champ, taille du texte, animations réduites, durée des messages. Clé absente : valeur par défaut, donc les anciens fichiers se lisent.
- [ ] Étendre `Navigation` : chaque nouvel élément atteint avec haut, bas, valider et retour, avec ou sans appareil. Échoue si un bouton n'est atteint que de côté.
- [ ] `Assistant` : débranchement à chaque étape, « ne touche à rien » pour Angle, interrupteur déjà haut, enregistrement refusé : le faux garde l'ancien étalonnage. Échoue si « Enregistrer » est proposé avant la fin.
- [ ] `Brouillon` : quitter l'écran Betaflight sans « Appliquer » ne change rien ; changer de type charge un préréglage et l'écrit ; un refus rend le brouillon intact, avec sa raison.
- [ ] `Risque` : effacer, réparer, restaurer demandent 1 s ; lâcher à 0,9 s ne fait rien.
- [ ] `ImageRevient` : sans validation en 15 s, l'ancienne définition revient.
- [ ] `Problemes` : chaque ligne du tableau 4.4 a un texte FR et EN et au moins un geste.
- [ ] Étendre `Reglages` : anciens `interface.toml` lus ; abîmé : défauts, message, original conservé. `Place` et `Style` sur chaque nouvel écran, à 150 % et +30 %.
- [ ] Captures jour et nuit de chaque écran, regardées. `scripts/ui.sh essai` et `captures`.

**Écrit le 28/12/2026, ni compilé ni essayé** : commandes, étalonnage, image et son (essais `Options`, `ImageRevient`, `Commandes`, `Assistant`, et `Navigation`, `Reglages`, `Place`, `Textes` étendus).

**Écrit le 28/12/2026 sur une branche à part, ni compilé ni essayé** : Betaflight (avec ses rates, son mode Angle et ses versions), affichage en vol, accessibilité, Problèmes (essais `Brouillon`, `Risque`, `Problemes`, `OsdChoix`, `OsdAlerte`, et `reglages`, `reglages_vrais` dans `essai.c`). Choix faits :
- Chaque écran tient en huit lignes : Betaflight est coupé en quatre écrans, et « Fantôme » passe dans l'affichage en vol. Le réglage « Style » d'`aspect-jeu` ferait une ligne de trop dans Réglages : le mettre dans Image à la fusion.
- Le jeu parle à Betaflight, programme séparé, par `open_tuner` et la suite dans l'API C : un thread à part, une demande à la fois. L'API rend des codes, jamais une phrase ni un chemin.
- Le mode Angle se met sur AUX2, seule voie apprise par l'étalonnage, ou jamais. Une autre voie réglée hors du jeu reste montrée.
- « Copier » ne prend que des phrases des fichiers de textes.
- « Tenir 1 s » vaut pour Réparer, D'origine et reprendre une version : une seconde est un choix [supposé].
- Laissé de côté : la durée des messages, et les menus à la radio.

- Reprendre, réparer et revenir à l'origine sont relus par Betaflight dans un dossier à part, avant de remplacer le fichier : après un échec, « Rien n'a changé » est toujours vrai (`a_change_betaflight_cannot_read_back_never_happened`).
- Réglages changés hors du jeu : le brouillon repart des valeurs relues, et l'écran dit que les changements non appliqués sont perdus.
- Alertes en vol, une seule à la fois, de la plus à la moins urgente : Betaflight muet, hors de la carte, batterie vide, posez-vous, batterie faible, bord de la carte.
- Affichage en vol à 150 % : une ligne trop large grandit moins, jamais sous 100 % (`OsdTaille`).

La partie Rust et C des lots C, D et de ces écrans est compilée et essayée le 28/12/2026, avec le vrai Betaflight, chaque essai vu échouer. La partie Unreal ne l'est pas.

À lancer après la première compilation d'Unreal : `scripts/ui.sh essai`, `scripts/unreal.sh essai`, puis regarder les captures à 150 %.

Choix faits pour les commandes, l'image et le son :
- La limite d'images est « sans limite » par défaut, comme pour le délai mesuré ; 60 et 120 se choisissent. VSync reste éteint et n'est pas proposé.
- Le champ et l'angle de la caméra sont « celui du drone » tant que le pilote ne choisit pas.
- Fenêtre et définition s'essaient ensemble, 15 s. Elles vont dans `interface.toml`, pas dans les fichiers d'Unreal.
- Un axe se lit et s'inverse à l'écran ; inversion et zone morte s'enregistrent aussitôt dans l'étalonnage. Une radio s'étalonne d'abord : rien n'est supposé de son modèle.
- Pas de volume pour les chocs et les alertes : ces sons n'existent pas encore.
- Au premier essai d'une fenêtre, l'ancienne taille est écrite dans `interface.toml` : jeu quitté pendant les 15 s, elle revient au lancement, même si Unreal a gardé l'autre. Une taille abîmée repart seule à zéro.

- Le style (réaliste, manga) reste caché tant que le manga n'est pas fini ; `interface.toml` l'accepte. Sa ligne dans Image existe dans l'historique (`fa2f191`) : neuvième, elle demande de resserrer les lignes.

À lancer après la première compilation :
- [ ] `scripts/essais-menus.sh` : toute la suite Unreal des menus, en 30 minutes au plus, écrans Betaflight, affichage en vol, accessibilité et Problèmes compris.
- [ ] `scripts/ui.sh fenetre` : vrai jeu quitté pendant l'essai, puis relancé. Échoue sans l'écriture de l'ancienne taille.
- [x] `reversed_throttle_never_arms` (vrai Betaflight) : gaz inversés, manche en bas, interrupteur levé : pas armé ; gaz corrigés, interrupteur resté levé : pas armé non plus. `reversed_throttle_sends_full_throttle_at_rest` montre que la radio seule ne l'empêche pas.
- [x] `several_adjustments_keep_the_calibration_from_before_the_first` : `.precedent.toml` reste l'étalonnage d'avant le premier changement à la main.

# Lot D : étape 3a, API C, une version
Fichiers : `drone-radio/src/{mapper,shared}.rs`, `drone-cabi/src/{input,session,types,lib}.rs`, `include/drone_sim.h`, `essai.c`, `Plugins/DroneSim` (liaison seulement).
```c
#define DS_REFUSAL_STICKS 4            /* OwnerRefusal::SticksNotCentered, ajouté ici */
typedef struct DsRadioState { /* …, à la fin : */
  uint32_t has_pilot; uint16_t pilot[16];      /* position réelle, même au menu */
  uint32_t raw_buttons[24];                    /* un bit par code Linux */
  uint32_t resume_block;                       /* DS_RESUME_NONE, _NO_DEVICE, _THROTTLE, _STICKS */
  uint32_t pause_presses, respawn_presses;
} DsRadioState;
typedef struct DsDevice { uint8_t name[128]; uint32_t vendor, product, gamepad, state; } DsDevice;
typedef struct DsWizard { uint32_t active, step, optional, error; } DsWizard;   /* codes, jamais de phrase */
int32_t (*list_devices)(struct DsSession *s, struct DsDevice *out, uint32_t capacity, uint32_t *count);
int32_t (*choose_device)(struct DsSession *s, const struct DsDevice *device);   /* NULL : le seul branché */
int32_t (*wizard_start)(struct DsSession *s);
int32_t (*wizard_do)(struct DsSession *s, uint32_t action);   /* CONFIRM, SKIP, SAVE, CANCEL */
int32_t (*wizard_get)(struct DsSession *s, struct DsWizard *out);
```
**Écrit le 28/12/2026, ni compilé ni essayé**, avec une différence : étalonnage et liste d'appareils sont dans un objet à part, sans session (`open_controls`, `controls_view`, `controls_do`, `controls_choose`, `close_controls`, dans `controls.rs`). Une radio est ainsi rendue avant chaque vol. `choose_device` prend la clé gardée dans `interface.toml`. La reprise après une pause était déjà faite.
- Débranché pendant l'étalonnage : `DS_GESTURE_UNPLUGGED`, affiché jusqu'à la fin du nouveau repos.
- **Limite, interrupteur à un bouton par position** : chaque position est un bouton, toujours un enfoncé. S'il est sur « armé » au repos, l'étalonnage apprend l'envers et l'écran ne peut pas le voir : aucun message. Seule protection : la consigne « interrupteurs désarmés » du repos. Remède : refaire l'étalonnage, interrupteur désarmé.
- L'automate tourne dans le thread de recherche de `input.rs` ; l'affichage ne fait que lire. Une session sans vol suffit : lister et étalonner marchent avant `start`.
- `set_owner` refuse alors les manches hors du centre ; `find()` passe par `choose_device` au lieu du premier trouvé.
- [ ] `menu_actions_never_reach_the_drone` (radio et manette virtuelles) : chaque geste est visible dans `pilot`, `channels` reste neutre. Échoue si `pilot` est copié dans `channels`.
- [ ] `resume_is_refused_until_sticks_are_centered` : `DS_REFUSAL_STICKS`, puis accepté.
- [ ] `the_chosen_device_wins` : deux appareils virtuels, le second choisi ; débranché : aucune voie, jamais l'autre.
- [ ] `wizard_through_the_api` : enregistrement, relecture ; annulé : dossier inchangé au bit près.
- [ ] `essai.c` : tailles, codes, NULL refusés. `scripts/essai-c.sh`.

# Lot E : étape 3b, commandes et vol
Fichiers : `DroneSim` (`IDroneSimFlight`, sous-système, pion ; `ADroneOsd` et `ADroneGameMode` sortis de `DronePawn`), `DroneUiSimBackend`, `scripts/unreal.sh`.
- `IDroneSimFlight` gagne : état de la radio, appareils, assistant, `ResumeBlock`, et `Restart()`. `DroneUiSimBackend::Stick()` rend enfin la position réelle.
- Premier vol : vol libre, carte plate, `calme`, dégâts désactivés ; « Prêt » seulement si `arming_reasons` est vide et le mode Angle vérifié.
- Reprise : `ResumeCountdown` à chaque image ; à zéro, `set_input_owner(DRONE)`.
- Résultat : fourni par les modes ; les manches restent au drone.
- [ ] `essai-menus` à la radio virtuelle : accueil, choix, vol, pause par l'interrupteur, réapparition, retour, autre carte, second vol ; aucun processus restant, aucun décor en double.
- [ ] `Reprise` : roulis tenu en validant : le vol ne repart pas ; relâché : trois secondes, puis vol. Échoue si le décompte ne repart pas de zéro.
- [ ] `RadioPerdue` : débranchée en vol, **aucune voie du clavier** n'est envoyée et Betaflight annonce son failsafe. Échoue avec le code d'aujourd'hui.
- [ ] `UneSeuleFois` : manette DualSense virtuelle, une pression, une action, au menu comme en vol.
- [ ] `-DroneDemo`, `-DroneCapture`, `-DroneCarte=`, `-DroneRendu`, `-DroneLatence` : essais existants inchangés.
- [ ] Lanceur de bureau créé sur la machine par un script ; aucun chemin dans le dépôt.

# Lot F : étape 3b, OSD
Fichiers : `DroneUi` (dessin et choix), `DroneSim` (données), textes.
- Éléments de la section 7, choisis un par un ; étiquettes imposées jamais masquées ; une seule alerte ; contour sombre partout. Reprend le chronomètre des modes et les messages de dégâts, sans les refaire. Schéma du drone après désarmement : couleur **et** symbole par hélice.
- [ ] `OsdChoix` : un élément masqué ne se dessine pas ; « ASSISTÉ » et « non calé » restent.
- [ ] `OsdAlerte` : trois alertes ensemble : la plus grave seule.
- [ ] `scripts/unreal.sh rendu`, machine calme : 0,5 ms au plus. `latence`, deux fois sans et une fois avec : dans la dispersion plus 0,5 ms.

# Fin
- [ ] Par lot : `scripts/verifier.sh complet`, essais Unreal si le lot les touche, relecture, GitHub.
- [ ] Parcours complet du premier lancement à la radio virtuelle, captures regardées.

## Choix faits dans ce plan
| Choix | Raison |
|---|---|
| Relecture sur la copie **avant** de remplacer, au lieu de remplacer puis remettre (10.2, points 3 et 4) | un jeu tué net entre les deux laisserait des réglages jamais relus |
| Betaflight lancé pour lire, puis arrêté, au lieu de rester ouvert avec l'écran | rien à surveiller, port libre pour Configurator |
| Changer de type sans changer les nombres : refus | l'API ne peut pas oublier le préréglage |
| Préréglages à 450, 670 et 900 °/s en butée [supposé] | mêmes sensations d'un type à l'autre |
| Une vitesse maximale plus basse réduit aussi l'angle en mode Angle | constaté dans Betaflight : 10° au lieu de 35° avec 200 °/s ; à écrire à l'écran |
| Interrupteur d'armement douteux : validation à la main | seul le pilote sait où est « armé » ; un bouton apprenant l'envers armerait posé |
| Pause et réapparition apprises à la radio seulement | la manette a déjà Options, lu par Unreal |
| Zone morte à 0 par défaut, 20 % au plus [supposé] | le vol des pilotes actuels ne change pas |
| Entrée « Betaflight » absente du vrai jeu jusqu'à l'étape 4 | règle : un menu non livré est absent |

## Points ouverts
- `quickrates_rc_expo` n'est ni montré ni changé : notre courbe Quick suppose OFF, sa valeur d'origine.
- Configurator ouvert pendant un réglage (10.4) : avertissement à l'étape 4, avec l'écran réel. D'ici là, un changement fait entre lecture et application est refusé.
- Vraie radio et vraie manette : jamais essayées.

## Après relecture (28/12/2026)
- `interface.toml` passe par `save_file` de l'API, la même écriture que les cartes : à côté, vidée sur le disque, puis renommée d'un coup. Il finit par `# fin` : un `.part` sans cette ligne a été coupé et ne sert pas.
- Un étalonnage abîmé qui est remplacé reste sous `.abime.toml` ; `.precedent.toml` garde le dernier lisible.
- `DsControlsView.note` est un code ; le détail, qui peut porter un chemin, va au journal.
- Reprendre une version sans un réglage requis est refusé (`DS_TUNING_UNFIT_VERSION`).
- Rates : noms et unités de Betaflight Configurator pour chaque type ; `rate_limit` s'appelle « Limite » ; la vitesse demandée manche à fond vient de notre courbe, comparée à Betaflight par `rates_are_kept_and_followed_in_every_type`.
- Essai `fenetre` : sous `-RenderOffscreen`, la fausse fenêtre d'Unreal se dit toujours en plein écran, et aucune taille n'est gardée. Il lui faut une vraie fenêtre, dans l'écran virtuel.

## Corrections après audit (28/12/2026, branche `menus-justes`, API 31)
- [x] Interrupteurs Pause et Réapparition de la radio : deux compteurs d'appuis dans `DsRadioState`. Pendant la pause, ils ne font rien : la reprise se demande au menu. Rebonds et curseur qui tremble : relâché sous 1600 µs et 50 ms de repos avant un nouvel appui [supposé].
- [x] Betaflight s'ouvre et se ferme hors du thread du jeu (`FDroneSimTuner`) ; un vol, les records et les extensions attendent cette fermeture comme celle d'un vol.
- [x] Pause : ligne grisée « Quitte le vol pour régler Betaflight ». Réglages, Betaflight : page « PID et filtres », avec la connexion de Configurator et ce qui n'agit pas ici.
- [x] Changer de fenêtre ne met pas le jeu en pause (`bPauseOnLossOfFocus=false`, valeur d'Unreal) : Configurator reste utilisable. Contrôlé par `ui.sh betaflight`.
- [x] La version égale aux réglages écrits par le jeu s'appelle « Réglages d'origine » ; « Hors du jeu » reste pour les autres.
- [x] Appareil branché mais muet plus de 2 s [supposé] : dit par la note 4 de l'écran Commandes, quelle qu'en soit la cause.
- [x] Numéro d'un tour : compté sur tout le vol à l'écran. Le noyau, lui, repart de zéro à chaque réapparition, pour que le rejeu dise la même chose.
- [x] Aide de Configurator, ligne « Réseau local » : pendant un vol, Betaflight écoute sur `0.0.0.0`, ports 5761 et 5762 en TCP, 9003 et 9004 en UDP [Mesuré : `ss -ltun`, 28/12/2026].
- [ ] Groupe 7, proposé : limiter ces ports à la machine sans modifier Betaflight. Lancer aussi le vol en solo dans `Network::own()`, qui existe déjà ; le jeu écoute sur `127.0.0.1:5761` et recopie les octets vers cet espace. Là où le système refuse un tel espace (Ubuntu 24.04 sans réglage), garder l'aide actuelle.
- Une ligne refusée par Betaflight lui-même ne peut pas venir des menus, dont les bornes sont les siennes : essayée en Rust (`sitl.rs`). Le menu est essayé avec un fichier changé hors du jeu.
