//! Structures partagées avec le C. Leurs tailles sont aussi vérifiées dans `tests/essai.c`.
//!
//! Mètres, secondes, radians, repère ENU (x est, y nord, z haut).

use std::ffi::c_char;

pub const DS_API_VERSION: u32 = 40;

pub const DS_OK: i32 = 0;
/// Pointeur nul, place inconnue ou valeur hors limites.
pub const DS_ERROR_ARGUMENT: i32 = 1;
/// Appel fait trop tôt ou trop tard.
pub const DS_ERROR_STATE: i32 = 2;
/// Contenu refusé ou système en échec.
pub const DS_ERROR_FAILED: i32 = 3;
/// Erreur interne : détruire la session.
pub const DS_ERROR_INTERNAL: i32 = 4;
/// Course refusée, une raison par code : le jeu la dit dans la langue du pilote.
/// Trop de vent pour un adversaire.
pub const DS_ERROR_RACE_WIND: i32 = 5;
/// Carte ou drone que l'ordinateur ne sait pas voler.
pub const DS_ERROR_RACE_CONTENT: i32 = 6;
/// Météo ou monde que les adversaires ne connaissent pas.
pub const DS_ERROR_RACE_WEATHER: i32 = 7;
/// Programme des adversaires absent ou non lancé.
pub const DS_ERROR_RACE_PROGRAM: i32 = 8;
/// Autres refus que le jeu dit dans la langue du pilote ; `last_error` garde le détail.
/// Drone fait pour un autre air.
pub const DS_ERROR_AIR: i32 = 9;
/// Trop de vent pour ce monde.
pub const DS_ERROR_WIND: i32 = 10;
/// Leçon demandée sur une autre carte, avec un autre drone ou hors de la Terre.
pub const DS_ERROR_LESSON: i32 = 11;
/// Betaflight n'a pas pu être isolé du réseau : obligatoire dans une partie contre l'ordinateur, ou
/// avec `DRONE_RESEAU=isole`.
pub const DS_ERROR_NETWORK: i32 = 12;

pub const DS_PHASE_STARTING: u32 = 0;
pub const DS_PHASE_FLYING: u32 = 1;
pub const DS_PHASE_PAUSED: u32 = 2;
/// Betaflight muet : tout est figé jusqu'à sa réponse.
pub const DS_PHASE_FROZEN: u32 = 3;
pub const DS_PHASE_RESPAWNING: u32 = 4;
/// `data` de `DS_EVENT_PHASE` : pourquoi le jeu a remis le drone au départ ; 0 : demandé.
pub const DS_RETURN_UNSTABLE: u32 = 1;
pub const DS_RETURN_FELL: u32 = 2;

/// `object` : phase ; `text` : cause, si le simulateur a remis le drone au départ :
/// calcul impossible, ou chute hors de la carte.
pub const DS_EVENT_PHASE: u32 = 0;
/// `object` : objet touché ; `data` : point, normale, vitesse, impulsion.
pub const DS_EVENT_IMPACT: u32 = 1;
/// `object` : alerte de batterie.
pub const DS_EVENT_BATTERY: u32 = 2;
/// `object` : rang du portique ; `data` : fraction du pas, 1 dans le sens de l'azimut.
pub const DS_EVENT_GATE: u32 = 3;
/// Betaflight s'est arrêté, et redémarre seul s'il n'a pas planté. `object` : `DS_SAVED_*`. À
/// l'établi, aussi pour un enregistrement sans arrêt.
pub const DS_EVENT_FC_SAVED: u32 = 4;
/// Rien d'enregistré.
pub const DS_SAVED_UNCHANGED: u64 = 0;
/// Enregistré ; une version de plus, si le contenu change.
pub const DS_SAVED_KEPT: u64 = 1;
/// Coupé pendant l'écriture : la dernière version est remise.
pub const DS_SAVED_RESTORED: u64 = 2;
/// Betaflight a planté : `relaunch` pour continuer.
pub const DS_EVENT_FC_CRASHED: u32 = 5;
pub const DS_EVENT_FC_SILENT: u32 = 6;
/// Réglages Betaflight inadaptés : armement bloqué.
pub const DS_EVENT_SETTINGS: u32 = 7;
/// Journal arrêté par une erreur du disque.
pub const DS_EVENT_RECORDING_STOPPED: u32 = 8;
/// Vol terminé par une erreur.
pub const DS_EVENT_FAILED: u32 = 9;
/// `object` : numéro de la demande.
pub const DS_EVENT_REQUEST_DONE: u32 = 10;
pub const DS_EVENT_REQUEST_FAILED: u32 = 11;
/// Radio trouvée, ou problème de radio.
pub const DS_EVENT_RADIO: u32 = 12;
/// `object` de `DS_EVENT_RADIO`. Étalonnage du pilote chargé.
pub const DS_RADIO_CALIBRATED: u64 = 0;
/// Trouvée, mais avec le réglage par défaut.
pub const DS_RADIO_DEFAULT: u64 = 1;
/// Appareil illisible, ou plusieurs branchés sans choix.
pub const DS_RADIO_PROBLEM: u64 = 2;
/// Pièce abîmée. `object` : `DS_PART_*` plus le rang du rotor ; `data` : dégât avant et après
/// (pour une pale, fraction manquante), énergie du choc en joules (sangle : variation de
/// vitesse en m/s), point dans le corps, vitesse d'approche, rang de la pale.
pub const DS_EVENT_DAMAGE: u32 = 13;
/// Pièces de `DS_EVENT_DAMAGE`. Pale, moteur et bras : ajouter le rang du rotor, de 0 à 3.
pub const DS_PART_BLADE: u64 = 0;
pub const DS_PART_MOTOR: u64 = 16;
pub const DS_PART_ARM: u64 = 32;
pub const DS_PART_FRAME: u64 = 48;
/// Éléments de la batterie.
pub const DS_PART_CELLS: u64 = 49;
/// Sangle rompue : batterie éjectée.
pub const DS_PART_STRAP: u64 = 50;
/// Le drone a armé ou bougé juste après `set_damage`, `repair` ou une demande de météo : demande
/// ignorée.
pub const DS_EVENT_REFUSED: u32 = 14;
/// Règles du mode. `object` : `DS_GAME_*`, qui dit aussi le contenu de `data`. Temps en secondes.
pub const DS_EVENT_GAME: u32 = 15;
/// `object` : `DS_RECORD_*`. Record battu : `data` = temps en s, puis 1 s'il est classé.
pub const DS_EVENT_RECORD: u32 = 16;
/// La météo demandée en vol souffle : son vent autour des obstacles est prêt. Lire `get_weather`.
/// Avec un texte, en vol ou au départ : ce vent est simplifié, à montrer au joueur.
pub const DS_EVENT_WEATHER: u32 = 17;
/// Monde choisi. `object` : `DS_WORLD_*` ; `text` : à montrer.
pub const DS_EVENT_WORLD: u32 = 19;
/// Au départ et à chaque retour au départ, sans air : aucune hélice ne peut pousser.
pub const DS_WORLD_NO_AIR: u64 = 0;
/// Le préréglage du monde a changé, mais les réglages du joueur sont gardés. Pour les remplacer :
/// `reset_world_settings`, avant un autre `start`.
pub const DS_WORLD_SETTINGS_KEPT: u64 = 1;
/// Ports de Betaflight. `object` : `DS_NETWORK_*` ; `text` : le détail. Le vol continue.
pub const DS_EVENT_NETWORK: u32 = 21;
/// Betaflight n'a pas pu être isolé : tout le réseau local peut le joindre pendant ce vol. À
/// dire au joueur. Envoyé au lancement, puis une fois en vol.
pub const DS_NETWORK_OPEN: u64 = 0;
/// Betaflight est isolé, mais Configurator ne peut pas s'y brancher : port 5761 déjà pris.
pub const DS_NETWORK_NO_CONFIGURATOR: u64 = 1;
/// Obstacles de la carte dans le vent. Ignorés : sol plat, rien de haut, aucun vent, ou carte trop
/// grande.
pub const DS_OBSTACLES_IGNORED: u32 = 0;
/// Calcul en cours, moins de 1 s en général. En vol, l'ancienne météo souffle encore.
pub const DS_OBSTACLES_PENDING: u32 = 1;
/// Les murs abritent : `shelter` vaut 0, même si un autre a été demandé.
pub const DS_OBSTACLES_FELT: u32 = 2;
/// Temps sec, ou autre monde que la Terre.
pub const DS_PRECIPITATION_NONE: u32 = 0;
pub const DS_PRECIPITATION_RAIN: u32 = 1;
pub const DS_PRECIPITATION_SNOW: u32 = 2;
pub const DS_GAME_ARMED: u64 = 0;
/// Interrupteur levé, mais Betaflight refuse. `data` : raisons, pour `arming_reasons`.
pub const DS_GAME_ARM_BLOCKED: u64 = 1;
pub const DS_GAME_DISARMED: u64 = 2;
pub const DS_GAME_TAKEOFF: u64 = 3;
/// `data` : vitesse perdue dans le choc, m/s.
pub const DS_GAME_CRASH: u64 = 4;
/// Drone remis au départ : tour et série annulés.
pub const DS_GAME_RESPAWN: u64 = 5;
pub const DS_GAME_LAP_START: u64 = 6;
/// Passage attendu franchi. `data` : rang du passage, temps depuis la ligne, 1 si l'écart est
/// connu, écart au meilleur tour, 1 si la marge est connue, marge entre drone et bord en m.
pub const DS_GAME_GATE: u64 = 7;
/// Passé à côté, le passage reste attendu. `data` : rang du passage, écart au centre vers la
/// gauche puis vers le haut, en m.
pub const DS_GAME_GATE_MISSED: u64 = 8;
/// `data` : numéro du tour depuis la réapparition ; temps, `DS_UNRANKED_*`, 1 si assisté ; puis
/// les mêmes pour les trois derniers tours ensemble, temps 0 s'il en manque.
pub const DS_GAME_LAP: u64 = 9;
/// Sorti de la carte : tour et série annulés.
pub const DS_GAME_LEFT_MAP: u64 = 10;
/// Une étape de leçon commence. `data` : son rang ; la première commence au décollage.
pub const DS_GAME_LESSON_STEP: u64 = 11;
/// Essai d'une leçon fini. `data` : `DS_OUTCOME_*`, puis 1 si un conseil est donné, vu dans tant
/// de tant de derniers essais. `DS_TEXT_ADVICE` a le texte.
pub const DS_GAME_LESSON_END: u64 = 12;
/// Drone remis à l'endroit, désarmé : le pilote est allé le retourner à la main. Un petit drone
/// l'est sans demande, les autres par `upright`. `data` : secondes ajoutées au tour en cours, 0
/// s'il n'y en a pas. Sans texte : à l'écran de le dire dans la langue du joueur, comme les deux
/// suivants.
pub const DS_GAME_UPRIGHT: u64 = 13;
/// Pas la place de le remettre à l'endroit. `data[0]` = 1 : revenu au départ, et ceci suit
/// `DS_GAME_RESPAWN`. 0, en vol libre : il reste où il est, au pilote de demander le retour.
pub const DS_GAME_NO_ROOM: u64 = 14;
/// Petit drone posé sur le dos et encore armé : désarmer pour que le jeu le remette à l'endroit.
/// Dit une fois par chute.
pub const DS_GAME_ON_BACK: u64 = 15;
/// Personne de la leçon touchée hors d'un essai, souvent juste après sa fin. Dit une fois par
/// essai ; pendant un essai, c'est `DS_OUTCOME_PERSON`. `DS_TEXT_ADVICE` a le texte.
pub const DS_GAME_LESSON_PERSON: u64 = 16;

pub const DS_OUTCOME_SUCCESS: u32 = 0;
pub const DS_OUTCOME_CRASH: u32 = 1;
pub const DS_OUTCOME_TIME_UP: u32 = 2;
/// Consigne manquée.
pub const DS_OUTCOME_FAILED: u32 = 3;
pub const DS_OUTCOME_LEFT_MAP: u32 = 4;
pub const DS_OUTCOME_RESPAWNED: u32 = 5;
pub const DS_OUTCOME_MODE_CHANGED: u32 = 6;
pub const DS_OUTCOME_DISARMED: u32 = 7;
/// Météo ou dégâts changés : cet essai ne compte pas.
pub const DS_OUTCOME_REFUSED: u32 = 8;
/// Betaflight arrêté ou muet : cet essai ne compte pas.
pub const DS_OUTCOME_BETAFLIGHT: u32 = 9;
/// Calcul du vol impossible : cet essai ne compte pas.
pub const DS_OUTCOME_UNSTABLE: u32 = 10;
/// Le drone a touché la personne de la leçon.
pub const DS_OUTCOME_PERSON: u32 = 11;

pub const DS_MODE_FREE: u32 = 0;
pub const DS_MODE_RACE: u32 = 1;
pub const DS_MODE_LESSON: u32 = 3;

/// Mode de vol qu'une leçon attend. Le jeu ne le change jamais : l'essai attend le pilote.
pub const DS_WANTED_ANY: u32 = 0;
pub const DS_WANTED_ANGLE: u32 = 1;
pub const DS_WANTED_ACRO: u32 = 2;

pub const DS_SHAPE_NONE: u32 = 0;
pub const DS_SHAPE_SPHERE: u32 = 1;
/// Boîte posée le long des axes du monde.
pub const DS_SHAPE_BOX: u32 = 2;

/// Consigne de l'étape en cours, ou de la première avant le décollage.
pub const DS_TEXT_STEP: u32 = 0;
/// Conseil du dernier essai, ou ce qui l'a arrêté ; vide après une réussite.
pub const DS_TEXT_ADVICE: u32 = 1;
/// Course contre l'ordinateur : voir `add_opponent` et `get_race`. Aucun record.
pub const DS_MODE_VERSUS: u32 = 2;

/// Course contre l'ordinateur. `seat` : la place concernée, 0 pour le joueur ; `object` :
/// `DS_RACE_*` ci-dessous ; `text` : à montrer.
pub const DS_EVENT_RACE: u32 = 18;
pub const DS_RACE_SIGNAL: u64 = 0;
/// Le joueur est remis au départ, et le décompte refait.
pub const DS_RACE_FALSE_START: u64 = 1;
/// Second faux départ : le joueur continue et sera dernier.
pub const DS_RACE_PENALTY: u64 = 2;
/// Adversaire absent, en panne ou tombé : la course continue sans lui.
pub const DS_RACE_OUT: u64 = 3;
/// `data[0]` de `DS_RACE_OUT`, pour dire la raison dans une autre langue que `text`.
pub const DS_OUT_OTHER: u32 = 0;
/// Tombé après un choc.
pub const DS_OUT_CRASHED: u32 = 1;
/// Absent au départ : pas prêt à temps, en panne ou refusé par la machine.
pub const DS_OUT_NOT_READY: u32 = 2;
/// Machine trop lente : plus d'une seconde perdue par cette place.
pub const DS_RACE_LATE: u64 = 4;
pub const DS_RACE_FINISHED: u64 = 5;
pub const DS_RACE_OVER_NEWS: u64 = 6;
/// Décollage avant le décompte : le joueur est remis au départ, sans faute.
pub const DS_RACE_TOO_EARLY: u64 = 7;

/// `DsRace.phase`. Le joueur ou un adversaire n'est pas prêt.
pub const DS_RACE_WAITING: u32 = 0;
pub const DS_RACE_COUNTDOWN: u32 = 1;
pub const DS_RACE_RUNNING: u32 = 2;
pub const DS_RACE_OVER: u32 = 3;

pub const DS_SEAT_RACING: u32 = 0;
pub const DS_SEAT_FINISHED: u32 = 1;
pub const DS_SEAT_OUT: u32 = 2;

pub const DS_LEVEL_BEGINNER: u32 = 0;
pub const DS_LEVEL_MEDIUM: u32 = 1;
pub const DS_LEVEL_GOOD: u32 = 2;

/// Duel laser contre l'ordinateur : voir `add_opponent` et `get_duel`. Aucun record.
pub const DS_MODE_DUEL: u32 = 4;

/// Duel. `seat` : la place concernée, 0 pour le joueur ; `object` : `DS_DUEL_*` ci-dessous ;
/// `text` : à montrer, parfois vide.
pub const DS_EVENT_DUEL: u32 = 20;
/// Cette place vient d'être touchée.
pub const DS_DUEL_HIT: u64 = 0;
/// Cette place repart d'un départ. Le joueur doit armer de nouveau.
pub const DS_DUEL_RESPAWN: u64 = 1;
/// Cette place a ses quatre hélices comme neuves.
pub const DS_DUEL_REPAIRED: u64 = 2;
/// `DsDuel.result` est connu.
pub const DS_DUEL_OVER: u64 = 3;
/// Le duel ne peut pas se jouer ici : `text` dit pourquoi, `data[0]` aussi (`DS_REFUSED_*`). Le vol
/// continue, sans duel.
pub const DS_DUEL_REFUSED: u64 = 4;
/// Cette place est restée posée trop longtemps : l'autre marque un point, sans touche.
pub const DS_DUEL_IDLE: u64 = 5;
/// `data[0]` de `DS_DUEL_REFUSED`, pour dire la raison dans une autre langue que `text`.
/// L'adversaire n'a pas démarré, ou n'est pas prêt après une minute.
pub const DS_REFUSED_RIVAL: u32 = 0;
/// Le système ne donne pas la priorité temps réel.
pub const DS_REFUSED_PRIORITY: u32 = 1;
/// Machine trop lente pour deux drones.
pub const DS_REFUSED_BUSY: u32 = 2;
/// Le drone du joueur n'est pas prêt après une minute.
pub const DS_REFUSED_PLAYER: u32 = 3;

/// `DsDuel.result`
pub const DS_RESULT_NONE: u32 = 0;
pub const DS_RESULT_WON: u32 = 1;
pub const DS_RESULT_LOST: u32 = 2;
pub const DS_RESULT_DRAW: u32 = 3;
/// Adversaire perdu : ni victoire, ni défaite.
pub const DS_RESULT_NO_RESULT: u32 = 4;
/// Voir `DS_DUEL_REFUSED`.
pub const DS_RESULT_REFUSED: u32 = 5;

/// Largeur du tir, la même pour les deux places.
pub const DS_CONE_BEGINNER: u32 = 0;
pub const DS_CONE_NORMAL: u32 = 1;
pub const DS_CONE_EXPERT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DsDuelSeat {
    /// Touches réussies.
    pub score: u32,
    /// Points dus à l'inactivité de l'autre. Ils comptent avec `score` pour gagner, sans être des
    /// touches.
    pub idle_points: u32,
    /// Les deux réunis : ce qui fait gagner.
    pub points: u32,
    pub respawns: u32,
    /// Touches reçues par chaque hélice, de 0 à 3 : elle pousse moins à chacune.
    pub rotor_hits: [u32; 4],
    /// De 0 à 1 : touche.
    pub gauge: f64,
    /// Avant de pouvoir tirer de nouveau, de 1 à 0.
    pub reload: f64,
    /// Temps passé posé au stand, de 0 à 1 : réparé.
    pub repair: f64,
    /// Avant la réapparition demandée ; 0 : aucune.
    pub respawn_ns: u64,
    /// Posée trop longtemps : avant de donner un point à l'autre ; 0 : rien à dire. Redécoller, et
    /// rester en vol une seconde, efface ce compte.
    pub idle_ns: u64,
    /// 1 : l'autre drone n'est caché par rien. Seulement alors, montrer son contour.
    pub sees: u32,
    /// 1 : ne peut ni tirer, ni être touchée.
    pub is_protected: u32,
    /// 1 : tombée. Le joueur demande à repartir en baissant l'interrupteur, ou par `game_command`.
    pub fallen: u32,
    /// 1 : touchée depuis moins d'une seconde.
    pub shot: u32,
    /// D'où venait ce tir, vu de dessus et du nez du drone : 0 devant, positif à droite, en radians.
    pub shot_bearing_rad: f64,
    /// Le joueur : toujours 0, `sample` le donne. 0 aussi avant la première pose de l'adversaire et
    /// après la fin.
    pub shown: u32,
    pub reserved: u32,
    /// Comme dans `DsSeatState`, au même instant que `sample` avec ce retard.
    pub position_m: [f64; 3],
    pub attitude_wxyz: [f64; 4],
    pub velocity_mps: [f64; 3],
}

/// Où un drone posé retrouve ses hélices.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DsStand {
    pub center_m: [f64; 3],
    pub radius_m: f64,
    /// Avant de servir de nouveau ; 0 : libre.
    pub rest_ns: u64,
}

/// Duel en cours ou fini.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsDuel {
    /// `DS_RESULT_*`
    pub result: u32,
    /// `DS_LEVEL_*` de l'adversaire.
    pub level: u32,
    /// `DS_CONE_*`
    pub cone: u32,
    /// `points` pour gagner avant la fin du temps.
    pub touches: u32,
    /// Temps de jeu restant. Il s'arrête pendant une protection.
    pub left_ns: u64,
    /// Rayon du cercle de visée, en part de la demi-largeur de l'image du drone.
    pub cone_in_image: f64,
    /// Place 0 : le joueur.
    pub seats: [DsDuelSeat; 2],
    pub stands: [DsStand; 2],
}

/// Joueur compris.
pub const DS_MAX_RACE_SEATS: usize = 4;

/// Un adversaire, avec le drone du joueur. Textes copiés par `add_opponent`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsOpponent {
    /// Programme `drone-pilot`, livré à côté de cette bibliothèque.
    pub program: *const c_char,
    /// Dossier de l'extension ouverte par `open_catalog`.
    pub extension: *const c_char,
    /// La carte donnée à `load_map`.
    pub map: *const c_char,
    /// Un dossier par adversaire, créé au besoin.
    pub workdir: *const c_char,
    /// Ses défauts en sont tirés.
    pub seed: u64,
    /// `DS_LEVEL_*`
    pub level: u32,
    /// En duel, `DS_CONE_*` ; en course, 0.
    pub cone: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DsRaceSeat {
    /// `DS_SEAT_*`
    pub state: u32,
    /// Depuis 1 ; même rang pour deux arrivées à la même date.
    pub rank: u32,
    /// Tours finis. Une réapparition en garde le compte et refait le tour en cours.
    pub laps: u32,
    /// `DS_LEVEL_*`, sauf pour le joueur.
    pub level: u32,
    /// Temps d'arrivée depuis le signal ; 0 : pas arrivé.
    pub time_ns: u64,
    /// Sur le joueur, au dernier passage franchi par les deux ; négatif : devant lui. À lire
    /// seulement si `has_gap` vaut 1.
    pub gap_ns: i64,
    pub has_gap: u32,
    /// 1 : la machine n'a pas suivi, son temps est faussé.
    pub late: u32,
    /// 0 : rien à dessiner, avant sa première pose, après son arrivée ou son abandon. Toujours 0
    /// pour le joueur, que `sample` donne.
    pub shown: u32,
    pub reserved: u32,
    /// Comme dans `DsSeatState`, au même instant que `sample` avec ce retard.
    pub position_m: [f64; 3],
    pub attitude_wxyz: [f64; 4],
    pub velocity_mps: [f64; 3],
}

/// Course contre l'ordinateur en cours.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsRace {
    /// `DS_RACE_WAITING` à `DS_RACE_OVER`.
    pub phase: u32,
    /// Pendant le décompte : 3, 2, 1, puis 0 pendant une attente tirée au sort.
    pub countdown_s: u32,
    /// Tours à finir.
    pub laps: u32,
    pub seat_count: u32,
    /// Depuis le signal, pauses exclues.
    pub time_ns: u64,
    /// Place 0 : le joueur.
    pub seats: [DsRaceSeat; DS_MAX_RACE_SEATS],
}

/// Profil, record ou fantôme illisible ou impossible à écrire. `data` : `DS_NOTE_*`.
pub const DS_RECORD_NOTE: u32 = 0;
pub const DS_RECORD_LAP: u32 = 1;
pub const DS_RECORD_THREE_LAPS: u32 = 2;
/// Essai d'une leçon enregistré. `data` : réussites parmi les derniers essais, nombre de ces
/// essais, essais en tout, 1 si la leçon est terminée.
pub const DS_RECORD_TRY: u32 = 3;

/// Fichier du profil illisible, remplacé ou mis de côté.
pub const DS_NOTE_FILE: u32 = 0;
/// Record ou essai impossible à écrire.
pub const DS_NOTE_UNSAVED: u32 = 1;
/// Temps écarté : disque trop lent.
pub const DS_NOTE_SLOW_DISK: u32 = 2;
/// Trois tours écartés : simulation ralentie dans l'un d'eux.
pub const DS_NOTE_SLOWED: u32 = 3;
/// Record gardé, mais sans fantôme.
pub const DS_NOTE_NO_GHOST: u32 = 4;
/// Radio ou manette changée pendant l'essai d'une leçon.
pub const DS_NOTE_DEVICE: u32 = 5;

/// Aucun profil, aucun tour, ou record non battu.
pub const DS_SAVED_NOTHING: u32 = 0;
pub const DS_SAVED_PENDING: u32 = 1;
pub const DS_SAVED_WRITTEN: u32 = 2;
pub const DS_SAVED_FAILED: u32 = 3;

pub const DS_FLIGHT_ACRO: u32 = 0;
pub const DS_FLIGHT_ASSISTED: u32 = 1;

pub const DS_DEVICE_RADIO: u32 = 0;
pub const DS_DEVICE_GAMEPAD: u32 = 1;

/// Remet au départ, comme `reset`. Pour quitter un mode : une autre session.
pub const DS_COMMAND_RESTART: u32 = 0;

pub const DS_PLACE_INSIDE: u32 = 0;
/// À avertir : le sol finit bientôt.
pub const DS_PLACE_NEAR_EDGE: u32 = 1;
/// Tour annulé. Proposer la réapparition : baisser l'interrupteur, ou `DS_COMMAND_RESTART`.
pub const DS_PLACE_OUTSIDE: u32 = 2;

/// Pourquoi un temps n'est pas classé, en bits. 0 : classé.
pub const DS_UNRANKED_SLOWED: u32 = 1;
pub const DS_UNRANKED_FROZEN: u32 = 2;
pub const DS_UNRANKED_DAMAGE: u32 = 4;
pub const DS_UNRANKED_WEATHER: u32 = 8;
pub const DS_UNRANKED_WORLD: u32 = 16;
/// Ni radio ni manette, ou appareil changé.
pub const DS_UNRANKED_DEVICE: u32 = 32;
pub const DS_UNRANKED_MODE: u32 = 64;
/// Drone modifié, ou non livré avec le jeu.
pub const DS_UNRANKED_PHYSICS: u32 = 128;

/// Intact ou diminué : le drone peut repartir tel quel.
pub const DS_VERDICT_FIT: u32 = 0;
/// Hélice sans pale ou batterie éjectée : `mend` suffit.
pub const DS_VERDICT_FIELD: u32 = 1;
/// Bras rompu, moteur bloqué, châssis cassé ou batterie détruite : il ne revolera pas.
pub const DS_VERDICT_GROUNDED: u32 = 2;
/// Les chocs n'abîment rien.
pub const DS_DAMAGE_OFF: u32 = 0;
/// Hélices seulement, et toujours de quoi rentrer.
pub const DS_DAMAGE_SIMPLIFIED: u32 = 1;
/// Tout casse selon l'énergie du choc, et le drone vole ensuite avec ce qui lui reste : une
/// hélice perdue le fait tomber. Seuils estimés, non calés.
pub const DS_DAMAGE_REALISTIC: u32 = 2;

pub const DS_BATTERY_OK: u32 = 0;
pub const DS_BATTERY_LOW: u32 = 1;
pub const DS_BATTERY_LAND: u32 = 2;
pub const DS_BATTERY_EMPTY: u32 = 3;

pub const DS_PRIORITY_NORMAL: u32 = 0;
pub const DS_PRIORITY_NICE: u32 = 1;
pub const DS_PRIORITY_REALTIME: u32 = 2;

/// Au départ : comme une radio débranchée.
pub const DS_INPUT_NONE: u32 = 0;
/// Radio ou manette choisie par `choose_device`, sinon la seule branchée. Une radio est réservée au jeu dès ce moment ; une
/// manette reste lisible, car elle sert aussi aux menus.
pub const DS_INPUT_RADIO: u32 = 1;
/// Voies données par `set_channels` : clavier ou essai.
pub const DS_INPUT_CALLER: u32 = 2;
/// Comme `DS_INPUT_CALLER`, mais compté comme une radio : un tour peut être classé. Pour les
/// vols d'essai ; le jeu livré ne doit jamais la choisir.
pub const DS_INPUT_TEST_RADIO: u32 = 3;

pub const DS_OWNER_MENU: u32 = 0;
pub const DS_OWNER_DRONE: u32 = 1;

pub const DS_REFUSAL_NONE: u32 = 0;
pub const DS_REFUSAL_NO_DEVICE: u32 = 1;
pub const DS_REFUSAL_ARM_SWITCH: u32 = 2;
/// Remettre les gaz où ils étaient avant la pause.
pub const DS_REFUSAL_THROTTLE: u32 = 3;

pub const DS_ARM_FREE: u32 = 0;
pub const DS_ARM_FORCED_OFF: u32 = 1;
/// L'interrupteur doit repasser en bas.
pub const DS_ARM_SWITCH_LOW_FIRST: u32 = 2;
pub const DS_ARM_THROTTLE_NOT_LOW: u32 = 3;

pub const DS_RESUME_NONE: u32 = 0;
pub const DS_RESUME_NO_DEVICE: u32 = 1;
/// Remettre les gaz où ils étaient avant la pause.
pub const DS_RESUME_THROTTLE: u32 = 2;
/// Drone désarmé par le jeu ou un débranchement : baisser l'interrupteur d'armement.
pub const DS_RESUME_ARM_SWITCH: u32 = 3;
/// Remettre roulis, tangage et lacet au centre.
pub const DS_RESUME_STICKS: u32 = 4;

/// Branché, mais le système refuse son ouverture.
pub const DS_DEVICE_UNREADABLE: u32 = 0;
/// Lu avec un réglage par défaut : à étalonner si c'est une radio.
pub const DS_DEVICE_DEFAULT: u32 = 1;
pub const DS_DEVICE_CALIBRATED: u32 = 2;

/// Commence l'étalonnage de l'appareil lu.
pub const DS_CONTROL_START: u32 = 0;
pub const DS_CONTROL_CONFIRM: u32 = 1;
/// Étape facultative seulement.
pub const DS_CONTROL_SKIP: u32 = 2;
/// À `DS_STEP_DONE` : rien n'est écrit avant.
pub const DS_CONTROL_SAVE: u32 = 3;
pub const DS_CONTROL_CANCEL: u32 = 4;
/// `value` : 0 roulis, 1 tangage, 2 gaz, 3 lacet. Enregistré aussitôt.
pub const DS_CONTROL_INVERT: u32 = 5;
/// `value` : zone morte d'une manette, en %. Enregistrée aussitôt.
pub const DS_CONTROL_DEADZONE: u32 = 6;
/// `value` : mode de manches d'une manette, de 1 à 4. Enregistré aussitôt.
pub const DS_CONTROL_MODE: u32 = 7;

pub const DS_STEP_REST: u32 = 0;
pub const DS_STEP_EXTREMES: u32 = 1;
pub const DS_STEP_THROTTLE: u32 = 2;
pub const DS_STEP_YAW: u32 = 3;
pub const DS_STEP_PITCH: u32 = 4;
pub const DS_STEP_ROLL: u32 = 5;
pub const DS_STEP_ARM: u32 = 6;
pub const DS_STEP_ANGLE: u32 = 7;
pub const DS_STEP_PAUSE: u32 = 8;
pub const DS_STEP_RESPAWN: u32 = 9;
pub const DS_STEP_DONE: u32 = 10;

/// Dernier geste refusé.
pub const DS_GESTURE_OK: u32 = 0;
pub const DS_GESTURE_NOTHING: u32 = 1;
pub const DS_GESTURE_TRAVEL: u32 = 2;
pub const DS_GESTURE_NONE: u32 = 3;
pub const DS_GESTURE_SEVERAL: u32 = 4;
pub const DS_GESTURE_NOT_BACK: u32 = 5;
pub const DS_GESTURE_OFF_CENTER: u32 = 6;
pub const DS_GESTURE_ARM_HIGH: u32 = 7;
/// Appareil débranché : tout a repris au début.
pub const DS_GESTURE_UNPLUGGED: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsDevice {
    /// À garder dans les réglages du joueur, et à rendre à `choose_device`.
    pub key: [u8; 176],
    pub name: [u8; 128],
    pub gamepad: u32,
    /// `DS_DEVICE_UNREADABLE`, `_DEFAULT` ou `_CALIBRATED`.
    pub state: u32,
}

pub const DS_NOTE_NONE: u32 = 0;
/// L'appareil choisi n'est pas branché.
pub const DS_NOTE_ABSENT: u32 = 1;
/// Plusieurs appareils branchés, aucun choisi.
pub const DS_NOTE_SEVERAL: u32 = 2;
/// Deux appareils du même modèle.
pub const DS_NOTE_TWINS: u32 = 3;
/// Le système refuse la lecture de l'appareil.
pub const DS_NOTE_UNREADABLE: u32 = 4;
/// Étalonnage enregistré abîmé, ou d'un autre appareil.
pub const DS_NOTE_BAD_CALIBRATION: u32 = 5;
/// Moins de quatre axes de manches.
pub const DS_NOTE_NO_STICKS: u32 = 6;
/// Étalonnage non enregistré.
pub const DS_NOTE_NOT_SAVED: u32 = 7;
/// Radio jamais étalonnée : ses axes ne sont pas connus.
pub const DS_NOTE_CALIBRATE_FIRST: u32 = 8;
/// La liste des appareils ne se lit pas.
pub const DS_NOTE_SEARCH: u32 = 9;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsControlsView {
    /// Les huit premiers.
    pub devices: [DsDevice; 8],
    pub device_count: u32,
    /// Rang de l'appareil lu ; `UINT32_MAX` : aucun, `note` dit pourquoi si un appareil est là.
    pub used: u32,
    pub has_sticks: u32,
    /// Roulis, tangage, gaz, lacet, étalonnés, en millièmes : -1000 à 1000, gaz de 0 à 1000.
    pub sticks: [i32; 4],
    pub inverted: [u32; 4],
    pub deadzone_percent: u32,
    /// Mode de manches d'une manette, de 1 à 4 ; 0 pour une radio, ou une autre disposition.
    pub stick_mode: u32,
    /// Manette : manche gauche (droite, haut) puis manche droit, là où sont les doigts, en millièmes.
    pub hands: [i32; 4],
    /// Armement, puis mode Angle : bouton du noyau Linux, ou `UINT32_MAX` (interrupteur, ou rien).
    pub buttons: [u32; 2],
    /// Les mêmes, tenus ou levés en ce moment.
    pub held: [u32; 2],
    pub wizard_active: u32,
    /// `DS_STEP_*`
    pub wizard_step: u32,
    pub wizard_optional: u32,
    /// `DS_GESTURE_*`
    pub wizard_error: u32,
    /// Enregistrements réussis depuis l'ouverture.
    pub saves: u32,
    /// `DS_NOTE_*` : problème à dire au joueur, dans sa langue.
    pub note: u32,
    /// Le même en détail, pour le journal seulement : il peut porter un chemin de la machine.
    pub detail: [u8; 256],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsEnvironment {
    pub gravity: f64,
    /// Densité de l'air, kg/m³ ; 0 dans le vide.
    pub rho: f64,
    pub sound_speed: f64,
    pub battery_r_factor: f64,
    pub thin_air_factor: f64,
    pub wind_mps: [f64; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsSeatState {
    /// Numéro du pas de 1 ms.
    pub step: u64,
    pub time_s: f64,
    pub phase: u32,
    /// 0 : Betaflight n'a encore rien dit, `armed` et la suite ne valent rien.
    pub has_report: u32,
    pub position_m: [f64; 3],
    /// Du corps (x avant, y gauche, z haut) vers le monde.
    pub attitude_wxyz: [f64; 4],
    pub velocity_mps: [f64; 3],
    /// Ordre Betaflight : arrière droit, avant droit, arrière gauche, avant gauche.
    pub rotor_rad_s: [f64; 4],
    pub battery_v: f64,
    pub current_a: f64,
    pub used_mah: f64,
    pub battery_alert: u32,
    pub armed: u32,
    pub angle_mode: u32,
    /// Bits de Betaflight ; 0 : rien n'empêche d'armer.
    pub arming_blocks: u32,
    /// 0 : radio débranchée.
    pub has_channels: u32,
    pub sim_priority: u32,
    pub fc_priority: u32,
    /// µs, ordre AETR puis auxiliaires.
    pub channels: [u16; 16],
    /// 0 : la simulation s'est arrêtée.
    pub running: u32,
    /// Temps vécu par la météo : il ne passe qu'en vol. 0 sans météo.
    pub weather_time_s: f64,
}

/// Météo du vol en cours, ou choisie avant `start`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWeather {
    pub seed: u64,
    /// À 10 m de haut, hors rafale, abri compris.
    pub wind_mps: f64,
    /// D'où vient le vent, depuis le nord, sens horaire.
    pub wind_from_deg: f64,
    /// Vent et rafale ensemble, abri compris.
    pub gust_mps: f64,
    /// Air du vol : celui de la météo, ou celui du milieu.
    pub rho: f64,
    pub sound_speed: f64,
    /// Soleil : à lire seulement si `has_sun` vaut 1.
    pub sun_elevation_deg: f64,
    /// Depuis le nord, sens horaire.
    pub sun_azimuth_deg: f64,
    pub visibility_m: f64,
    /// De 0 à 1 ; à lire seulement si `has_cloud_cover` vaut 1.
    pub cloud_cover: f64,
    /// Facteur sur la turbulence théorique : constantes publiées, non calée.
    pub turbulence: f64,
    /// 0 : à l'air libre ; 1 : aucun vent.
    pub shelter: f64,
    /// Équivalent en eau, en mm/h. Image seulement : la pluie ne change pas le vol.
    pub precipitation_mm_h: f64,
    /// 1 si la météo écrit son soleil. 0 : garder celui de la carte.
    pub has_sun: u32,
    /// 1 si la météo écrit ses nuages. 0 : garder le ciel de la carte.
    pub has_cloud_cover: u32,
    /// `DS_OBSTACLES_*`
    pub obstacles: u32,
    /// `DS_PRECIPITATION_*`
    pub precipitation: u32,
    /// 1 : le drone part d'une maison fermée. Aucun vent n'y entre : ne parler ni de lui, ni du
    /// dehors.
    pub closed: u32,
    pub reserved: u32,
}

/// Nœuds rendus en un appel de `package_roofs`.
pub const DS_MAX_ROOFS: u32 = 4_000_000;
/// Points lus en un appel de `sample_wind`.
pub const DS_MAX_WIND_POINTS: u32 = 256;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsEvent {
    pub step: u64,
    pub kind: u32,
    pub seat: u32,
    pub object: u64,
    pub data: [f64; 8],
    /// Message à montrer, en français, UTF-8.
    pub text: [u8; 256],
}

/// Rien ne dit si un logiciel est relié à Betaflight.
pub const DS_APP_UNKNOWN: u32 = 0;
pub const DS_APP_FREE: u32 = 1;
pub const DS_APP_CONNECTED: u32 = 2;

/// Établi : USB branché, batterie débranchée.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsBench {
    /// Ce que Betaflight demande à chaque moteur, de 0 à 1. Aucun ne tourne.
    pub asked: [f32; 4],
    /// `DS_APP_*` : le logiciel Betaflight.
    pub app: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsDamage {
    /// Réglage du vol en cours.
    pub level: u32,
    /// Pales par hélice.
    pub blade_count: u32,
    /// Fraction manquante par rotor, puis par pale. 1 : pale perdue.
    pub blade_missing: [[f64; 4]; 4],
    /// Usure par rotor, de 0 à 1. 1 : moteur bloqué.
    pub motor: [f64; 4],
    /// 1 : bras rompu.
    pub arm: [f64; 4],
    /// 1 : châssis cassé.
    pub frame: f64,
    /// Éléments de la batterie. 1 : batterie détruite.
    pub cells: f64,
    /// 1 : batterie éjectée.
    pub strap: f64,
    /// `DS_VERDICT_*`.
    pub verdict: u32,
    /// Posé, arrêté et penché de plus de 25°, où Betaflight refuse d'armer avec son réglage par
    /// défaut : 1 s'il est désarmé, `upright` peut le retourner ; 2 s'il est encore armé, il faut
    /// d'abord désarmer. 0 sinon, et toujours en vol.
    pub overturned: u32,
}

/// Mode de jeu en cours. Meilleurs temps, écart et dernier tour suivent `poll_events`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsGameState {
    /// `DS_MODE_*`
    pub kind: u32,
    /// 1 : lever l'interrupteur armera.
    pub ready: u32,
    pub lap_running: u32,
    /// Tours finis depuis la dernière réapparition.
    pub laps: u32,
    /// Temps du tour en cours, au même instant que `sample` avec ce retard.
    pub lap_ns: u64,
    /// 0 : aucun. Meilleurs temps de cette session, sans ceux d'une simulation ralentie ; oubliés
    /// si la météo, le milieu ou les dégâts changent.
    pub last_lap_ns: u64,
    pub best_lap_ns: u64,
    /// Trois tours qui se suivent.
    pub best_three_ns: u64,
    /// Au dernier portique, contre le meilleur tour ; à lire seulement si `has_delta` vaut 1.
    pub delta_ns: i64,
    pub has_delta: u32,
    /// Rang du portique attendu ; `UINT32_MAX` : aucun.
    pub next_gate: u32,
    /// 1 dans le sens de son azimut.
    pub next_forward: u32,
    /// `DS_UNRANKED_*` du tour en cours, ou du prochain.
    pub unranked: u32,
    pub crashes: u32,
    /// Rang du passage qui a le plus coûté au dernier tour ; `UINT32_MAX` : aucun.
    pub worst_pass: u32,
    /// `DS_PLACE_*`
    pub place: u32,
    /// Une aide au pilotage est active.
    pub assisted: u32,
    /// Depuis le premier décollage, drone armé.
    pub flight_s: f64,
    pub max_speed_mps: f64,
    /// 0 : aucun. Records du profil pour les conditions du tour en cours ou du dernier.
    pub record_lap_ns: u64,
    pub record_three_ns: u64,
    /// À lire seulement si `has_ghost` vaut 1, au même instant que `sample` avec ce retard.
    pub ghost_position_m: [f64; 3],
    pub ghost_attitude_wxyz: [f64; 4],
    pub has_ghost: u32,
    /// `DS_SAVED_*` : écriture du dernier tour.
    pub saved: u32,
    /// Rang de l'étape de l'essai en cours ; `UINT32_MAX` : pas décollé, essai fini, ou pas une
    /// leçon.
    pub lesson_step: u32,
    /// Étapes de la leçon ; 0 : ce n'en est pas une.
    pub lesson_steps: u32,
    /// 1 : aucun essai ne partira avant que le pilote change de mode de vol.
    pub wrong_flight: u32,
    /// `DS_UNRANKED_*` refusées en leçon : aucun essai ne partira.
    pub lesson_refused: u32,
    /// 1 : décollé avant que tout soit prêt ; l'essai ne partira qu'après s'être posé et désarmé.
    pub lesson_land: u32,
    pub reserved: u32,
}

/// Un texte entier, en UTF-8, terminé par un zéro.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsText {
    pub fr: [u8; 256],
    pub en: [u8; 256],
}

/// Mode de jeu ou leçon, lu dans le catalogue. Un identifiant vide : au choix du joueur.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsModeInfo {
    /// `DS_MODE_*`
    pub kind: u32,
    /// `DS_WANTED_*`
    pub flight_mode: u32,
    /// Leçon terminée : `needed` réussites sur les `last` derniers essais. 0 pour un mode.
    pub needed: u32,
    pub last: u32,
    /// But de la leçon ; vide pour un mode.
    pub text: DsText,
    pub map: [u8; 136],
    pub drone: [u8; 136],
    pub weather: [u8; 136],
    /// Première leçon conseillée avant celle-ci, jamais imposée ; vide : aucune.
    pub prerequisite: [u8; 136],
}

/// Où l'étape demande d'aller, à montrer dans le décor.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsLessonZone {
    pub center_m: [f64; 3],
    /// Demi-côtés, ou trois fois le rayon.
    pub half_m: [f64; 3],
    /// `DS_SHAPE_*`
    pub shape: u32,
}

/// Essais d'une leçon avec un appareil, pour ses règles d'aujourd'hui.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsProgress {
    /// Réussites parmi les `last` derniers essais, et nombre de ces essais.
    pub successes: u32,
    pub tries: u32,
    pub total: u32,
    /// 1 : terminée. Le reste, même après des échecs.
    pub done: u32,
    /// Date de fin, en secondes depuis 1970 ; 0 : pas terminée.
    pub done_unix_s: i64,
}

/// Choix du joueur, comme pour `load_mode`, `open_map`, `choose_vehicle`, `load_weather` et
/// `set_damage`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsRecordQuery {
    pub mode: *const c_char,
    pub map: *const c_char,
    pub drone: *const c_char,
    /// NULL : aucune.
    pub weather: *const c_char,
    /// NULL : graine de la météo.
    pub seed: *const u64,
    pub shelter: f64,
    /// `DS_DAMAGE_*`
    pub damage: u32,
    pub reserved: u32,
    /// NULL : la Terre. Sinon, `drone` est celui que ce monde impose.
    pub world: *const c_char,
}

/// Monde choisi par `load_world`. Textes terminés par un zéro.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorld {
    pub gravity: f64,
    /// kg/m³ ; 0 sans air : aucune hélice ne pousse, et aucun son ne porte.
    pub rho: f64,
    pub sound_speed: f64,
    /// Une météo plus forte est refusée, rafales comprises.
    pub wind_max_mps: f64,
    /// Hauteur du départ au-dessus de celui de la carte.
    pub start_height_m: f64,
    /// Identifiant complet du drone imposé.
    pub drone: [u8; 208],
    /// Nom du ciel à montrer.
    pub sky: [u8; 72],
    /// Ce qui est réaliste, supposé et limité : à montrer avant le vol.
    pub about_fr: [u8; 1200],
    pub about_en: [u8; 1200],
}

/// Ce que donneront des choix de vol, dit avant de voler.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsOutlook {
    /// `DS_OBSTACLES_FELT` ou `DS_OBSTACLES_IGNORED` : le vent suivra-t-il les murs et les arbres ?
    pub obstacles: u32,
    /// 1 : un record des mêmes choix existe, mais sur une autre version de cette carte.
    pub other_map: u32,
    /// 1 : drone trop grand pour courir sur une carte faite pour un plus petit. Le vol libre reste
    /// permis.
    pub too_big: u32,
}

/// Records d'un pilotage. Temps à 0 : aucun.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsRecord {
    pub lap_ns: u64,
    pub three_ns: u64,
    /// Date du plus récent des deux, en secondes depuis 1970.
    pub unix_s: i64,
    /// `DS_FLIGHT_*`
    pub flight: u32,
    /// `DS_DEVICE_*`
    pub device: u32,
    pub ranked: u32,
    /// Le meilleur tour a un fantôme.
    pub has_ghost: u32,
}

/// Drone choisi, lu dans sa fiche. Repère du corps : x devant, y à gauche, z en haut.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsVehicle {
    pub camera_pos_m: [f64; 3],
    /// Vers le haut, en radians. En duel, celle du mode : l'axe du tir est le centre de l'image.
    pub camera_tilt_rad: f64,
    /// Champ horizontal, en radians.
    pub camera_fov_rad: f64,
    /// Plus petite sphère centrée sur le drone qui le contient, hélices comprises.
    pub diameter_m: f64,
    /// Régime des moteurs en stationnaire, sur Terre, au niveau de la mer.
    pub hover_rad_s: f64,
    /// 0 : la fiche ne décrit pas la solidité, `set_damage` reste à `DS_DAMAGE_OFF`.
    pub can_be_damaged: u32,
    pub cells: u32,
    /// Batterie comprise.
    pub mass_kg: f64,
}

/// Depuis le départ, pauses exclues.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsStats {
    pub steps: u64,
    pub replies: u64,
    pub worst_second_replies: u64,
    pub late_steps: u64,
    pub slowdowns: u64,
    pub wake_p50_us: f64,
    pub wake_p99_us: f64,
    pub wake_max_us: f64,
    pub compute_p50_us: f64,
    pub compute_p99_us: f64,
    pub max_gap_steps: u64,
    pub long_gaps: u64,
    pub events_lost: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsRadioState {
    pub connected: u32,
    pub access_denied: u32,
    /// 0 : le moteur du jeu lit aussi cet appareil. Normal pour une manette.
    pub grabbed: u32,
    /// Manette de jeu : moins précise qu'une radio.
    pub gamepad: u32,
    pub owner: u32,
    pub owner_pending: u32,
    pub owner_refusal: u32,
    pub arm_block: u32,
    pub has_channels: u32,
    pub channels: [u16; 16],
    /// Gaz du pilote, en µs, même au menu ; 0 : inconnus.
    pub throttle_us: u32,
    /// Pause en vol : où remettre les gaz avant de reprendre ; 0 : rien à réaligner.
    pub held_throttle_us: u32,
    pub name: [u8; 128],
    /// Valeurs brutes, par code d'axe Linux.
    pub raw_axes: [i32; 64],
    /// `DS_RESUME_*` : ce qui manque pour reprendre un vol en pause. `set_input_owner` ne
    /// contrôle que les gaz et l'interrupteur.
    pub resume_block: u32,
    /// 1 : reprendre maintenant couperait les moteurs en l'air.
    pub resume_disarms: u32,
    /// Appuis comptés sur les interrupteurs Pause et Réapparition de l'étalonnage. Repartent de
    /// zéro au branchement.
    pub pause_presses: u32,
    pub respawn_presses: u32,
    /// Mode de manches d'une manette, de 1 à 4 ; 0 pour une radio, ou une autre disposition.
    pub stick_mode: u32,
}

pub const DS_GATE: u32 = 0;
/// Drapeau : `side` dit de quel côté passer.
pub const DS_GATE_FLAG: u32 = 1;
/// Haie : passer au-dessus.
pub const DS_GATE_HURDLE: u32 = 2;

pub const DS_SIDE_NONE: u32 = 0;
pub const DS_SIDE_LEFT: u32 = 1;
pub const DS_SIDE_RIGHT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsMaterial {
    pub restitution: f64,
    pub friction: f64,
}

/// Maillage dans son repère local, en mètres ; triangles antihoraires vus de l'extérieur.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsMesh {
    /// Nom montré en cas de refus.
    pub name: *const c_char,
    /// x, y, z de chaque sommet.
    pub vertices: *const f32,
    /// Trois rangs de sommets par triangle.
    pub triangles: *const u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    /// Rang du matériau.
    pub material: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsInstance {
    pub object_id: u64,
    pub position_m: [f64; 3],
    pub rotation_wxyz: [f64; 4],
    pub scale: f64,
    /// Rang du maillage.
    pub mesh: u32,
    pub reserved: u32,
}

/// Câble ou poteau.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsCapsule {
    pub ends_m: [[f64; 3]; 2],
    pub radius_m: f64,
    pub object_id: u64,
    pub material: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsGate {
    /// Unique dans le parcours.
    pub id: *const c_char,
    pub center_m: [f64; 3],
    /// Depuis l'est, sens antihoraire.
    pub azimuth_deg: f64,
    pub tilt_deg: f64,
    pub width_m: f64,
    pub height_m: f64,
    pub kind: u32,
    pub side: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsPass {
    /// Rang du portique.
    pub gate: u32,
    /// 1 dans le sens de l'azimut, 0 dans l'autre.
    pub forward: u32,
}

/// Décor et parcours à écrire.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsMap {
    pub materials: *const DsMaterial,
    pub meshes: *const DsMesh,
    pub instances: *const DsInstance,
    pub capsules: *const DsCapsule,
    pub gates: *const DsGate,
    pub passes: *const DsPass,
    pub start_m: [f64; 3],
    pub start_azimuth_deg: f64,
    pub material_count: u32,
    pub mesh_count: u32,
    pub instance_count: u32,
    pub capsule_count: u32,
    pub gate_count: u32,
    pub pass_count: u32,
    /// Rang du passage qui sert de ligne de chronométrage.
    pub finish: u32,
    /// 0 : carte de vol libre, sans passage. Ni course ni contre-la-montre.
    pub laps: u32,
}

/// Contenu d'un paquet, valable jusqu'à `close_package`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsPackageView {
    pub map: DsMap,
    /// À donner tels quels à `load_map`, avec `map_hash`.
    pub dscol: *const u8,
    pub dscol_len: usize,
    pub course: *const u8,
    pub course_len: usize,
    pub map_hash: [u8; 32],
    pub content_id: *const c_char,
    /// Vide si la carte n'est pas publiée.
    pub version: *const c_char,
    /// Toujours 0 : le contrôle d'une carte vaut pour un seul drone, et le drone choisi n'est pas
    /// connu ici.
    pub validated: u32,
    pub reserved: u32,
}

/// Fichiers présents, de la bonne taille. Les empreintes ne sont pas encore contrôlées : elles
/// le sont par `choose_vehicle` et `open_map`, qui peuvent donc refuser ce contenu.
pub const DS_CONTENT_AVAILABLE: u32 = 0;
/// Il manque un fichier.
pub const DS_CONTENT_MISSING: u32 = 1;
/// Mal écrit, mal signé, ou que ce jeu n'accepte pas. Réinstaller n'y change rien.
pub const DS_CONTENT_REFUSED: u32 = 2;
/// Un fichier a changé ou est en trop : à réinstaller.
pub const DS_CONTENT_DAMAGED: u32 = 3;

/// Un contenu d'une extension.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsContent {
    /// Identifiant complet : « extension/nom ».
    pub id: *const c_char,
    /// « drone », « map », « weather », « mode » ou « lesson ». Ignorer un genre inconnu.
    pub kind: *const c_char,
    pub title_fr: *const c_char,
    pub title_en: *const c_char,
    /// Version de l'extension.
    pub version: *const c_char,
    /// Explication de `state`, vide pour un contenu disponible.
    pub problem: *const c_char,
    /// `DS_CONTENT_*`, vu à l'ouverture du catalogue.
    pub state: u32,
    /// 1 si l'extension déclare le drone comparé à de vrais vols. 0 : « non calé ».
    pub calibrated: u32,
    /// Ambiances d'une carte : « clear », « overcast », « evening » ou « night », la première par défaut.
    /// Nul si `look_count` vaut 0 : temps clair. Ignorer un nom inconnu.
    pub looks: *const *const c_char,
    pub look_count: u32,
    /// 1 si personne n'a vérifié son extension : à dire partout où le contenu se choisit.
    pub community: u32,
    /// `DS_CHECK_*` d'un drone « local/ », vu à l'ouverture. `DS_CHECK_FAILED` : à rappeler avant
    /// le vol.
    pub check: u32,
    pub reserved: u32,
    /// Carte : identifiant complet du drone conseillé, vide sinon. Il peut manquer au catalogue.
    pub drone: *const c_char,
}

/// Contenus de la base, puis de chaque extension du joueur, dans leur ordre, puis les drones de
/// l'atelier, « local/nom » : même titre dans les deux langues, version vide. Valables jusqu'à `close_catalog`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsCatalogView {
    pub contents: *const DsContent,
    pub count: u32,
    pub reserved: u32,
}

/// Signée par une clé du jeu.
pub const DS_EXTENSION_OFFICIAL: u32 = 0;
/// Personne ne l'a vérifiée.
pub const DS_EXTENSION_COMMUNITY: u32 = 1;
/// Refusée : rien ne dit qui l'a faite.
pub const DS_EXTENSION_UNKNOWN: u32 = 2;

/// Une extension du joueur, ou celle d'une archive trouvée. Refusée, elle n'a ni titre, ni auteur,
/// ni contenu. Titres et auteur viennent d'un inconnu : 80 caractères au plus, sans caractère
/// caché, à afficher sans mise en forme.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsExtension {
    /// Vide pour une archive refusée.
    pub id: *const c_char,
    pub title_fr: *const c_char,
    pub title_en: *const c_char,
    pub author: *const c_char,
    pub version: *const c_char,
    /// Version où `restore_extension` peut revenir, ou vide.
    pub backup: *const c_char,
    /// Explication de `state`, ou vide.
    pub problem: *const c_char,
    /// Version plus récente déjà installée ici, ou vide. À dire nettement avant de confirmer, puis
    /// `older` vaut 1.
    pub newer: *const c_char,
    /// Archive, à redonner à `install_extension`. Vide pour une extension installée.
    pub archive: *const c_char,
    /// Place prise, sans le manifeste.
    pub bytes: u64,
    /// Ce qu'elle ajoute.
    pub contents: *const DsContent,
    pub content_count: u32,
    /// `DS_CONTENT_*`.
    pub state: u32,
    /// `DS_EXTENSION_*`.
    pub status: u32,
    pub reserved: u32,
    /// Empreinte de ce qui est montré, à redonner à `install_extension`.
    pub shown: [u8; 32],
}

/// Extensions dans l'ordre des noms, valables tant que l'objet est ouvert.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsExtensionsView {
    pub extensions: *const DsExtension,
    pub count: u32,
    pub reserved: u32,
}

/// Relit les réglages.
pub const DS_TUNER_READ: u32 = 0;
/// Réglages d'origine du drone. Marche aussi quand rien n'a pu être lu.
pub const DS_TUNER_RESET: u32 = 1;
/// `value` : numéro d'une version gardée.
pub const DS_TUNER_RESTORE: u32 = 2;
/// Remet les seuls réglages sans lesquels le drone ne vole pas juste.
pub const DS_TUNER_REPAIR: u32 = 3;

/// `drone_prepared` : aucun réglage Betaflight pour ce drone.
pub const DS_PREPARED_NEVER: u32 = 0;
pub const DS_PREPARED_READY: u32 = 1;
/// Montage du joueur : des pièces ont changé depuis la dernière lecture par `open_tuner`.
pub const DS_PREPARED_CHANGED: u32 = 2;
/// Fichier abîmé ou d'une autre version de Betaflight : `start` le refusera.
pub const DS_PREPARED_DAMAGED: u32 = 3;
/// Montage du joueur : rien ne dit avec quelles pièces ces réglages ont été faits.
pub const DS_PREPARED_UNKNOWN: u32 = 4;

/// Dernière demande refusée : le fichier du pilote n'a pas changé.
pub const DS_TUNING_OK: u32 = 0;
/// `name` : `value`, au lieu de `min` à `max`.
pub const DS_TUNING_OUT_OF_RANGE: u32 = 1;
/// Le type de rates change, mais pas ses nombres.
pub const DS_TUNING_OTHER_TYPE: u32 = 2;
pub const DS_TUNING_ANGLE_SWITCH: u32 = 3;
/// Interrupteur Angle sur la voie qui arme.
pub const DS_TUNING_ANGLE_ON_ARM: u32 = 4;
/// Plus de place dans Betaflight pour l'interrupteur Angle.
pub const DS_TUNING_NO_FREE_RANGE: u32 = 5;
/// Fichier de réglages abîmé, ou d'une autre version de Betaflight.
pub const DS_TUNING_DAMAGED: u32 = 6;
/// Réglage requis à réparer : `DS_TUNER_REPAIR`.
pub const DS_TUNING_REQUIRED: u32 = 7;
/// L'armement n'est pas sur AUX1 en position haute : `DS_TUNER_RESET`.
pub const DS_TUNING_ARM: u32 = 8;
/// Réglages changés hors du jeu entre-temps, ou version disparue ; ils viennent d'être relus.
pub const DS_TUNING_CHANGED: u32 = 9;
/// Un autre jeu ou Betaflight est ouvert.
pub const DS_TUNING_IN_USE: u32 = 10;
/// Betaflight n'a pas gardé `name`.
pub const DS_TUNING_NOT_KEPT: u32 = 11;
/// Betaflight ne démarre pas, ne répond pas ou refuse la configuration.
pub const DS_TUNING_BETAFLIGHT: u32 = 12;
/// Fichier ou dossier illisible.
pub const DS_TUNING_FILES: u32 = 13;
/// Le programme Betaflight est absent.
pub const DS_TUNING_MISSING: u32 = 14;
/// Il manque à la version choisie un réglage nécessaire au vol ; les réglages en place sont bons.
pub const DS_TUNING_UNFIT_VERSION: u32 = 15;
/// Betaflight n'a pas pu être isolé, et `DRONE_RESEAU=isole` interdit d'ouvrir ses ports.
pub const DS_TUNING_NETWORK: u32 = 16;

/// Réglages du pilote, dans les unités de Betaflight.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DsTuning {
    /// 0 Betaflight, 1 Raceflight, 2 Kiss, 3 Actual, 4 Quick.
    pub rates_type: u32,
    /// Roulis, tangage, lacet : RC rate, super rate, expo, et la limite en °/s, rarement
    /// atteinte. Le sens des trois premiers dépend du type.
    pub axes: [[u32; 4]; 3],
    /// Inclinaison maximale en mode Angle, °.
    pub angle_limit: u32,
    pub angle_gain: u32,
    /// 0 aucune limite de gaz, 1 course réduite, 2 coupée au-dessus.
    pub throttle_type: u32,
    pub throttle_percent: u32,
    /// 2 pour AUX2 ; 0 : jamais en mode Angle.
    pub angle_aux: u32,
    pub angle_min_us: u32,
    pub angle_max_us: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DsTuningVersion {
    /// Date Unix en secondes, 0 si elle n'est pas connue.
    pub unix_s: u64,
    pub number: u32,
    /// 0 inconnue, 1 changée hors du jeu, 2 réglage, 3 réparation, 4 reprise, 5 origine,
    /// 6 copie, 7 logiciel Betaflight.
    pub reason: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsTunerView {
    /// Les plus récentes d'abord.
    pub versions: [DsTuningVersion; 8],
    pub version_count: u32,
    /// Une demande est en cours : la suivante est refusée.
    pub busy: u32,
    pub has_tuning: u32,
    pub tuning: DsTuning,
    /// `DS_TUNING_*`, jamais de phrase : elle pourrait porter un chemin de la machine.
    pub problem: u32,
    pub value: u32,
    pub min: u32,
    pub max: u32,
    /// Changements réussis depuis l'ouverture.
    pub done: u32,
    /// Nom d'un réglage dans Betaflight, ou vide.
    pub name: [u8; 32],
    /// 1 : Betaflight n'a pas pu être isolé. Tout le réseau local peut le joindre pendant une
    /// demande : à dire au joueur.
    pub open_network: u32,
}

/// Montage jamais vérifié en vol automatique.
pub const DS_CHECK_NEVER: u32 = 0;
/// Il vole avec Betaflight, en simulation. Ne dit rien d'un vrai drone.
pub const DS_CHECK_FLOWN: u32 = 1;
/// Dernière vérification ratée : il peut mal voler.
pub const DS_CHECK_FAILED: u32 = 2;

/// Garde le brouillon, puis fabrique ses fichiers. Refusé si le montage est impossible.
pub const DS_WORKSHOP_KEEP: u32 = 0;
/// Fait voler le montage gardé par Betaflight, une à deux minutes.
pub const DS_WORKSHOP_VALIDATE: u32 = 1;
/// Arrête ce vol. Accepté pendant une demande ; sans vol, sans effet.
pub const DS_WORKSHOP_STOP: u32 = 2;

pub const DS_WORKSHOP_OK: u32 = 0;
/// Montage impossible : voir `findings`. Rien n'est écrit.
pub const DS_WORKSHOP_IMPOSSIBLE: u32 = 1;
/// Fiche changée hors du jeu : la voici, le brouillon est perdu.
pub const DS_WORKSHOP_CONFLICT: u32 = 2;
/// À garder d'abord.
pub const DS_WORKSHOP_NOT_KEPT: u32 = 3;
/// Vol automatique raté : voir `failed`.
pub const DS_WORKSHOP_FAILED: u32 = 4;
/// Le système ne permet pas d'isoler le vol automatique.
pub const DS_WORKSHOP_NO_ISOLATION: u32 = 5;
/// Betaflight ou le programme de vol est absent, ou ne démarre pas.
pub const DS_WORKSHOP_NO_PROGRAM: u32 = 6;
/// Arrêté sur demande ; le résultat d'avant reste.
pub const DS_WORKSHOP_STOPPED: u32 = 7;
/// Trop long, arrêté ; le résultat d'avant reste.
pub const DS_WORKSHOP_TIMEOUT: u32 = 8;
/// Un autre programme se sert de l'atelier.
pub const DS_WORKSHOP_BUSY: u32 = 9;
/// Trop de drones, ou trop de révisions de celui-ci.
pub const DS_WORKSHOP_LIMIT: u32 = 10;
/// Pièce ou fiche absente, abîmée ou incomplète.
pub const DS_WORKSHOP_PART: u32 = 11;
/// Fichier ou dossier que le système refuse.
pub const DS_WORKSHOP_FILES: u32 = 12;
/// Erreur interne ; la demande suivante repart.
pub const DS_WORKSHOP_INTERNAL: u32 = 13;

/// Hélices, moteurs, batterie : ordre de `parts` et de `part_counts`.
pub const DS_WORKSHOP_PROP: u32 = 0;
pub const DS_WORKSHOP_MOTOR: u32 = 1;
pub const DS_WORKSHOP_BATTERY: u32 = 2;
/// Pièce laissée comme elle est, ou inconnue : mélange, ou fiche absente.
pub const DS_WORKSHOP_SAME: u32 = u32::MAX;

/// Hélices qui se touchent, en mm. `value` puis `limit` sont dans l'unité dite ici.
pub const DS_FINDING_PROPS_TOUCH: u32 = 1;
/// Hélice qui touche une pièce, en mm.
pub const DS_FINDING_PROP_HITS: u32 = 2;
/// Fixation différente de celle du châssis, en mm.
pub const DS_FINDING_MOUNT: u32 = 3;
/// Trop d'éléments de batterie.
pub const DS_FINDING_VOLTAGE: u32 = 4;
/// Moteur incliné, en degrés.
pub const DS_FINDING_TILTED: u32 = 5;
/// Poussée trop faible, en fois le poids.
pub const DS_FINDING_THRUST: u32 = 6;
/// Trop de gaz pour tenir en l'air, en %.
pub const DS_FINDING_HOVER: u32 = 7;
/// Masse de batterie douteuse, en g par élément et par Ah.
pub const DS_FINDING_BATTERY_MASS: u32 = 8;
/// Trop de courant, en A.
pub const DS_FINDING_MOTOR_CURRENT: u32 = 9;
pub const DS_FINDING_ESC_CURRENT: u32 = 10;
pub const DS_FINDING_BATTERY_CURRENT: u32 = 11;
/// Équilibre décalé, en mm.
pub const DS_FINDING_BALANCE: u32 = 12;
/// Bout de pale trop rapide, en Mach.
pub const DS_FINDING_MACH: u32 = 13;
/// Hélice sans essai, déduite d'une voisine. Sans valeur.
pub const DS_FINDING_PROP_UNTESTED: u32 = 14;
/// Drone caréné, effet de l'anneau non calculé. Sans valeur.
pub const DS_FINDING_DUCTED: u32 = 15;
/// Deux pièces qui se traversent, en mm.
pub const DS_FINDING_PARTS_CROSS: u32 = 16;
/// Hélice sans essai, ni voisine assez proche : rien n'est calculé. Sans valeur.
pub const DS_FINDING_NO_BENCH: u32 = 17;

/// Provenance la plus faible des valeurs employées.
pub const DS_SOURCE_SUPPOSED: u32 = 0;
pub const DS_SOURCE_TO_CALIBRATE: u32 = 1;
pub const DS_SOURCE_COMPUTED: u32 = 2;

/// Ce qu'un montage sait faire, sur Terre. Jamais comparé à un vrai vol.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DsWorkshopReport {
    pub mass_kg: f64,
    /// Fois le poids.
    pub thrust: f64,
    pub max_current_a: f64,
    /// Gaz en stationnaire, 0 à 1 : bas et haut de la fourchette. 0 : ne tient pas en l'air.
    pub hover: [f64; 2],
    /// Stationnaire, promenade, freestyle, course : fourchette en secondes. 0 : trop lourd.
    pub endurance_s: [[f64; 2]; 4],
    pub cells: u32,
    /// `DS_SOURCE_*`, pour toutes ces valeurs.
    pub source: u32,
    /// Part du poids que portent les moteurs avant, en stationnaire.
    pub front_share: f64,
    /// Accélération en roulis puis en tangage, en rad/s² : moteurs d'un côté à fond, de l'autre
    /// arrêtés. À comparer entre deux montages.
    pub agility: [f64; 2],
}

/// Les quatre moteurs en carré.
pub const DS_LAYOUT_X: u32 = 0;
/// Plus long que large.
pub const DS_LAYOUT_STRETCHED_X: u32 = 1;
/// Bras avant écartés, hors de la vue de la caméra.
pub const DS_LAYOUT_DEAD_CAT: u32 = 2;
/// Moteurs posés autrement : seule une autre disposition les déplace. Ne se demande pas.
pub const DS_LAYOUT_OTHER: u32 = 3;
/// Châssis sans mesures de bras : ses moteurs ne bougent pas. Ne se demande pas.
pub const DS_LAYOUT_FIXED: u32 = 4;

/// Forme d'un drone. Longueurs en m, du centre du châssis à l'axe du moteur ; batterie vers l'avant
/// depuis ce centre ; caméra en degrés vers le haut.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DsWorkshopShape {
    /// `DS_LAYOUT_*`
    pub layout: u32,
    pub reserved: u32,
    pub front_m: f64,
    pub rear_m: f64,
    pub battery_m: f64,
    pub camera_deg: f64,
}

/// Matière d'un triangle : le thème choisit la couleur.
pub const DS_ROLE_CARBON: u32 = 0;
pub const DS_ROLE_METAL: u32 = 1;
pub const DS_ROLE_COPPER: u32 = 2;
pub const DS_ROLE_PLASTIC: u32 = 3;
pub const DS_ROLE_BOARD: u32 = 4;
pub const DS_ROLE_CHIP: u32 = 5;
pub const DS_ROLE_WRAP: u32 = 6;
pub const DS_ROLE_LENS: u32 = 7;

/// Morceau du dessin, déjà posé et tourné, en repère FLU du drone.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorkshopPiece {
    /// `name` : emplacement de la fiche, comme `motor.front_left`, ou `arm.front_left`. Un
    /// emplacement a parfois plusieurs morceaux. `material` ne sert pas.
    pub mesh: DsMesh,
    /// Un `DS_ROLE_*` par triangle.
    pub roles: *const u32,
    /// Déplacement en vue éclatée.
    pub apart_m: [f32; 3],
    /// Hélice : un point de l'axe, et sa direction vers le haut.
    pub center_m: [f32; 3],
    pub axis: [f32; 3],
    /// 1 : sens direct autour de `axis` ; -1 : sens inverse ; 0 : ne tourne pas.
    pub spin: i32,
    /// 1 : dessiné, mais absent des fiches.
    pub uncounted: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorkshopModel {
    pub pieces: *const DsWorkshopPiece,
    /// 0 : montage illisible, rien à dessiner.
    pub count: u32,
    pub reserved: u32,
    pub cg_m: [f64; 3],
}

/// Une raison par genre. Les refus d'abord, puis les avertissements.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DsWorkshopFinding {
    pub value: f64,
    pub limit: f64,
    /// `DS_FINDING_*`
    pub code: u32,
    /// 1 : le montage est impossible. 0 : simple avertissement.
    pub refusal: u32,
    /// Genre et rang de la pièce à essayer, ou `DS_WORKSHOP_SAME`.
    pub try_slot: u32,
    pub try_part: u32,
}

/// Une ligne de la liste des drones : les modèles d'abord.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorkshopDrone {
    /// « local/nom », à donner à `choose_vehicle` ; vide pour un modèle.
    pub id: [u8; 80],
    /// Coupé au besoin.
    pub name: [u8; 128],
    /// Rang de ses pièces, ou `DS_WORKSHOP_SAME`.
    pub parts: [u32; 3],
    /// 1 : le garder en fait une copie.
    pub model: u32,
    /// 1 : gardé, prêt à voler.
    pub ready: u32,
    /// `DS_CHECK_*`
    pub check: u32,
    pub shape: DsWorkshopShape,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorkshopPart {
    pub id: [u8; 80],
    /// 1 : fiche de cette machine, dont le nom peut aider.
    pub local: u32,
    pub reserved: u32,
    pub mass_kg: f64,
    /// Hélice : diamètre et pas en m, pales. Moteur : KV. Batterie : éléments, Ah. 0 : inconnu.
    pub values: [f64; 3],
}

/// Le brouillon et la dernière demande.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DsWorkshopView {
    /// Une demande est en cours : la suivante est refusée, sauf `DS_WORKSHOP_STOP`.
    pub busy: u32,
    /// Demandes finies, réussies ou non.
    pub done: u32,
    /// `DS_WORKSHOP_*`, jamais de phrase : elle pourrait porter un chemin de la machine.
    pub problem: u32,
    /// Après `DS_WORKSHOP_FAILED` : 1 batterie pleine, 2 faible, 3 les deux.
    pub failed: u32,
    /// Vol automatique en cours, depuis `elapsed_s`.
    pub flying: u32,
    pub drone_count: u32,
    pub part_counts: [u32; 3],
    /// Rang du drone choisi, et pièces demandées.
    pub drone: u32,
    pub parts: [u32; 3],
    /// 1 : rien à garder, le drone est prêt à voler.
    pub kept: u32,
    /// 0 : `before` ou `after` n'a pas pu être calculé.
    pub has_before: u32,
    pub has_after: u32,
    pub finding_count: u32,
    pub reserved: u32,
    pub elapsed_s: f64,
    /// Le drone tel qu'il est gardé, et le brouillon.
    pub before: DsWorkshopReport,
    pub after: DsWorkshopReport,
    pub findings: [DsWorkshopFinding; 16],
    /// Forme demandée, puis bornes de chaque mesure.
    pub shape: DsWorkshopShape,
    pub shape_low: DsWorkshopShape,
    pub shape_high: DsWorkshopShape,
    /// Point de départ de chaque disposition, `DS_LAYOUT_X` d'abord ; la caméra ne change pas.
    pub shape_starts: [DsWorkshopShape; 3],
    /// Vivacité (`agility`) du drone livré dont celui-ci vient ; 0 : inconnue.
    pub origin_agility: [f64; 2],
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<DsExtension>() == 136);
    assert!(size_of::<DsExtensionsView>() == 16);
    assert!(size_of::<DsTuning>() == 80);
    assert!(size_of::<DsVehicle>() == 72);
    assert!(size_of::<DsWorkshopReport>() == 136);
    assert!(size_of::<DsWorkshopShape>() == 40);
    assert!(size_of::<DsWorkshopPiece>() == 96);
    assert!(size_of::<DsWorkshopModel>() == 40);
    assert!(size_of::<DsWorkshopFinding>() == 32);
    assert!(size_of::<DsWorkshopDrone>() == 272);
    assert!(size_of::<DsWorkshopPart>() == 120);
    assert!(size_of::<DsWorkshopView>() == 1120);
    assert!(size_of::<DsTuningVersion>() == 16);
    assert!(size_of::<DsTunerView>() == 280);
    assert!(offset_of!(DsTuning, angle_limit) == 52);
    assert!(size_of::<DsContent>() == 88);
    assert!(size_of::<DsCatalogView>() == 16);
    assert!(size_of::<DsPackageView>() == 200);
    assert!(size_of::<DsMesh>() == 40);
    assert!(size_of::<DsInstance>() == 80);
    assert!(size_of::<DsCapsule>() == 72);
    assert!(size_of::<DsGate>() == 72);
    assert!(size_of::<DsMap>() == 112);
    assert!(size_of::<DsEnvironment>() == 64);
    assert!(size_of::<DsSeatState>() == 232);
    assert!(offset_of!(DsSeatState, position_m) == 24);
    assert!(offset_of!(DsSeatState, battery_v) == 136);
    assert!(offset_of!(DsSeatState, channels) == 188);
    assert!(offset_of!(DsSeatState, weather_time_s) == 224);
    assert!(size_of::<DsWeather>() == 128);
    assert!(size_of::<DsGameState>() == 208);
    assert!(offset_of!(DsGameState, ghost_position_m) == 120);
    assert!(size_of::<DsRecordQuery>() == 64);
    assert!(size_of::<DsWorld>() == 2720);
    assert!(offset_of!(DsWorld, about_fr) == 320);
    assert!(size_of::<DsRecord>() == 40);
    assert!(size_of::<DsOutlook>() == 12);
    assert!(size_of::<DsModeInfo>() == 1072);
    assert!(size_of::<DsProgress>() == 24);
    assert!(size_of::<DsLessonZone>() == 56);
    assert!(offset_of!(DsGameState, has_delta) == 56);
    assert!(offset_of!(DsGameState, flight_s) == 88);
    assert!(size_of::<DsEvent>() == 344);
    assert!(offset_of!(DsEvent, text) == 88);
    assert!(size_of::<DsStats>() == 104);
    assert!(size_of::<DsDamage>() == 232);
    assert!(size_of::<DsBench>() == 20);
    assert!(size_of::<DsRadioState>() == 480);
};
