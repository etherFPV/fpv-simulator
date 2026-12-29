//! API C du simulateur. Un seul symbole exporté : [`ds_get_api`].
//!
//! Règle des threads : voir [`DsApi`]. Aucun appel n'attend la simulation, sauf `destroy`. Rust
//! ne garde aucun pointeur reçu. Aucune erreur ne traverse la frontière : chaque fonction rend un
//! code, et `last_error` l'explique.
#![allow(clippy::missing_safety_doc)] // le contrat ci-dessus vaut pour toutes les fonctions

mod catalog;
mod controls;
mod damage;
mod duel;
mod game;
mod input;
mod map;
mod package;
mod race;
mod records;
mod session;
mod tuning;
mod types;
mod wind;
mod workshop;

pub use catalog::{DsCatalog, DsOffers};
use content_id::LOCAL;
pub use controls::DsControls;
use glam::DVec2;
use hangar_core::workspace::Programs;
pub use package::DsPackage;
pub use session::DsSession;
use session::{Failure, attempt};
use std::ffi::{CStr, OsStr, c_char};
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
pub use tuning::DsTuner;
pub use types::*;
pub use workshop::DsWorkshop;

// `destroy` depuis un autre thread.
const _: () = {
    const fn sent_between_threads<T: Send>() {}
    sent_between_threads::<DsSession>();
};

/// Table des fonctions. `seat` vaut toujours 0 : les adversaires se lisent par `get_race`.
///
/// Threads : une `DsSession` s'utilise depuis un seul, celui du jeu, y compris pour
/// `choose_vehicle` ; seul `destroy` peut venir d'un autre, une fois tous les autres appels finis.
/// Un `DsCatalog` ouvert ne change plus : `catalog_view`, `catalog_extensions` et `open_map` peuvent
/// s'appeler depuis un autre thread, même en même temps. L'appelant n'appelle `close_catalog` et
/// `close_package` qu'une fois finis tous les appels et toutes les lectures de l'objet.
#[repr(C)]
pub struct DsApi {
    pub version: u32,
    pub size: u32,
    /// `calibrations` : dossier des étalonnages de radio, ou NULL.
    pub create: unsafe extern "C" fn(calibrations: *const c_char, out: *mut *mut DsSession) -> i32,
    /// Arrête tout et attend la fin : moins de 3 s. NULL accepté.
    pub destroy: unsafe extern "C" fn(s: *mut DsSession) -> i32,
    /// Copie le message, terminé par un zéro. Rend sa longueur complète.
    pub last_error:
        unsafe extern "C" fn(s: *const DsSession, buf: *mut c_char, len: usize) -> usize,
    /// Fichier `physics.toml`. Avant `start`.
    pub set_vehicle:
        unsafe extern "C" fn(s: *mut DsSession, seat: u32, toml: *const u8, len: usize) -> i32,
    /// Fichiers `.dscol` et `course.json`. Sans décor : sol plan à l'altitude 0. Sans parcours :
    /// départ à l'origine. `expected_hash` : 32 octets, ou NULL ; une autre carte est refusée.
    /// Avant `start` ; la fin arrive par un événement.
    pub load_map: unsafe extern "C" fn(
        s: *mut DsSession,
        dscol: *const u8,
        dscol_len: usize,
        course: *const u8,
        course_len: usize,
        expected_hash: *const u8,
        request: *mut u32,
    ) -> i32,
    /// Retire la météo : la donner ensuite. En vol, ignoré si le drone est armé. Refusé si un
    /// monde est choisi.
    pub set_environment: unsafe extern "C" fn(s: *mut DsSession, e: *const DsEnvironment) -> i32,
    /// Lance Betaflight et le vol. Un fichier `settings` absent ou illisible est refusé ici ;
    /// un échec du lancement arrive par `DS_EVENT_FAILED`. NULL : réglages du drone choisi par
    /// `choose_vehicle`. Un `workdir` par drone : les réglages ne servent qu'à le créer, et un
    /// `workdir` existant garde les siens. Hors de la Terre, le sous-dossier du monde sert à la
    /// place : les réglages du pilote sur Terre ne changent jamais. `settings` y est refusé.
    pub start: unsafe extern "C" fn(
        s: *mut DsSession,
        betaflight: *const c_char,
        settings: *const c_char,
        workdir: *const c_char,
        seed: u64,
    ) -> i32,
    pub set_paused: unsafe extern "C" fn(s: *mut DsSession, paused: u32) -> i32,
    /// En duel, `DS_ERROR_STATE` si le joueur n'est pas tombé.
    pub reset: unsafe extern "C" fn(s: *mut DsSession, seat: u32) -> i32,
    /// Relance Betaflight après un plantage.
    pub relaunch: unsafe extern "C" fn(s: *mut DsSession, seat: u32) -> i32,
    /// État il y a `delay_s` secondes ; 0,016 donne un mouvement fluide.
    pub sample: unsafe extern "C" fn(
        s: *mut DsSession,
        seat: u32,
        delay_s: f64,
        out: *mut DsSeatState,
    ) -> i32,
    /// `count == capacity` : il en reste peut-être.
    pub poll_events: unsafe extern "C" fn(
        s: *mut DsSession,
        events: *mut DsEvent,
        capacity: u32,
        count: *mut u32,
    ) -> i32,
    pub get_stats: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsStats) -> i32,
    /// N'écrase jamais un fichier.
    pub start_recording: unsafe extern "C" fn(s: *mut DsSession, path: *const c_char) -> i32,
    pub stop_recording: unsafe extern "C" fn(s: *mut DsSession) -> i32,
    pub set_input_source: unsafe extern "C" fn(s: *mut DsSession, seat: u32, source: u32) -> i32,
    /// 16 voies de 800 à 2200 µs, ou NULL pour simuler une radio débranchée.
    pub set_channels:
        unsafe extern "C" fn(s: *mut DsSession, seat: u32, channels: *const u16) -> i32,
    /// Donne les manches au menu ou au drone. La réponse se lit dans `DsRadioState`.
    pub set_input_owner: unsafe extern "C" fn(s: *mut DsSession, owner: u32) -> i32,
    pub get_radio_state: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsRadioState) -> i32,
    /// Contrôle un décor et son parcours, puis écrit `.dscol` et `course.json`. Rien n'est écrit
    /// en cas de refus ; `error` reçoit alors l'explication. Attend le disque.
    pub write_map: unsafe extern "C" fn(
        map: *const DsMap,
        dscol: *const c_char,
        course: *const c_char,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Explique `arming_blocks` au pilote. Rend la longueur du texte complet, sans le zéro final.
    pub arming_reasons: unsafe extern "C" fn(blocks: u32, buf: *mut c_char, len: usize) -> usize,
    /// Lit et contrôle un paquet `.dsmap`. En cas de refus, `error` reçoit l'explication et
    /// `out` vaut NULL. Attend le disque.
    pub open_package: unsafe extern "C" fn(
        dir: *const c_char,
        out: *mut *mut DsPackage,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub package_view: unsafe extern "C" fn(p: *const DsPackage, out: *mut DsPackageView) -> i32,
    /// NULL accepté.
    pub close_package: unsafe extern "C" fn(p: *mut DsPackage) -> i32,
    /// `DS_DAMAGE_OFF` au départ. En vol : refusé si l'interrupteur est levé, puis suivi à la
    /// prochaine réapparition, qui rend toujours un drone neuf.
    pub set_damage: unsafe extern "C" fn(s: *mut DsSession, level: u32) -> i32,
    /// Remet le drone à neuf sur place. Refusé si l'interrupteur est levé ou si le drone bouge.
    pub repair: unsafe extern "C" fn(s: *mut DsSession, seat: u32) -> i32,
    pub get_damage: unsafe extern "C" fn(s: *mut DsSession, seat: u32, out: *mut DsDamage) -> i32,
    /// Réparation de terrain, sur place : hélices changées, batterie remise si elle n'est pas
    /// détruite. Le reste garde ses dégâts, la charge ne change pas. Mêmes refus que `repair`,
    /// et en pause. Vol libre seulement : `DS_ERROR_STATE` en course, en leçon et en duel.
    pub mend: unsafe extern "C" fn(s: *mut DsSession, seat: u32) -> i32,
    /// Le pilote va retourner son drone à la main : remis à plat sur place, mêmes dégâts, même
    /// batterie. Une aide du jeu, pas le mode tortue de Betaflight. Vol libre seulement ; refusé
    /// en pause, si l'interrupteur est levé, si le drone bouge ou s'il n'est pas penché. Posé à
    /// côté, à un mètre au plus, s'il n'a pas la place là où il est ; sinon rien ne bouge et
    /// un événement de refus le dit : revenir au départ reste le choix du joueur.
    pub upright: unsafe extern "C" fn(s: *mut DsSession, seat: u32) -> i32,
    /// État du drone à montrer tant qu'il dure : le geste utile, puis toutes les causes. Vide
    /// si le drone est intact et à l'endroit.
    pub get_damage_text:
        unsafe extern "C" fn(s: *mut DsSession, seat: u32, out: *mut DsText) -> i32,
    /// Dès que `set_vehicle` ou `choose_vehicle` a réussi.
    pub get_vehicle: unsafe extern "C" fn(s: *mut DsSession, seat: u32, out: *mut DsVehicle) -> i32,
    /// Ouvre le dossier d'une extension : noms et tailles contrôlés ici, empreintes au
    /// chargement. Un contenu incomplet reste dans la liste, avec son état ; les autres servent.
    /// Extension refusée : `error` reçoit l'explication et `out` vaut NULL. Attend le disque.
    pub open_catalog: unsafe extern "C" fn(
        dir: *const c_char,
        out: *mut *mut DsCatalog,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub catalog_view: unsafe extern "C" fn(c: *const DsCatalog, out: *mut DsCatalogView) -> i32,
    /// Les cartes ouvertes et les drones choisis restent valables. NULL accepté.
    pub close_catalog: unsafe extern "C" fn(c: *mut DsCatalog) -> i32,
    /// Drone et réglages Betaflight du catalogue. Un `id` sans « / » vise `etherfpv.base`. En cas
    /// de refus, le drone précédent reste choisi. Sur un monde, seul le sien est accepté. Avant
    /// `start`. Attend le disque.
    pub choose_vehicle: unsafe extern "C" fn(
        s: *mut DsSession,
        seat: u32,
        c: *const DsCatalog,
        id: *const c_char,
    ) -> i32,
    /// Comme `open_package`, pour une carte du catalogue. À rendre par `close_package`.
    pub open_map: unsafe extern "C" fn(
        c: *const DsCatalog,
        id: *const c_char,
        out: *mut *mut DsPackage,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Météo du catalogue, avant `start` ou en vol. `seed` NULL : graine de la météo. `shelter` :
    /// 0 à l'air libre, 1 sans aucun vent ; compté 0 si les murs de la carte abritent déjà. En cas
    /// de refus, la météo précédente reste ; refusé si l'interrupteur est levé. Attend le disque.
    /// Le vent autour des obstacles se calcule à part : `start` l'attend ; en vol, il souffle dès
    /// qu'il est prêt et le drone désarmé (`DS_EVENT_WEATHER`), si `poll_events` est appelé.
    pub load_weather: unsafe extern "C" fn(
        s: *mut DsSession,
        c: *const DsCatalog,
        id: *const c_char,
        seed: *const u64,
        shelter: f64,
    ) -> i32,
    /// Comme `load_weather`, depuis un texte TOML. `toml` NULL : plus de météo, retour au vent de
    /// `set_environment`.
    pub set_weather: unsafe extern "C" fn(
        s: *mut DsSession,
        toml: *const u8,
        len: usize,
        seed: *const u64,
        shelter: f64,
    ) -> i32,
    /// `DS_ERROR_STATE` sans météo. En vol : celle que le drone subit vraiment.
    pub get_weather: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsWeather) -> i32,
    /// Vent en `count` points (au plus `DS_MAX_WIND_POINTS`), au même instant que `sample` avec ce
    /// retard. `points` et `winds` : x, y, z de chaque point, ENU, en m puis en m/s.
    pub sample_wind: unsafe extern "C" fn(
        s: *mut DsSession,
        points: *const f64,
        count: u32,
        delay_s: f64,
        winds: *mut f64,
    ) -> i32,
    /// Mode de jeu du catalogue, après la fin de `load_map` et avant `start` ; un nouveau
    /// `load_map` le retire. Une course sur une carte sans parcours est refusée, un duel hors de sa
    /// carte aussi. Sans mode : ni règles, ni chronomètre. Attend le disque.
    pub load_mode:
        unsafe extern "C" fn(s: *mut DsSession, c: *const DsCatalog, id: *const c_char) -> i32,
    /// `DS_COMMAND_*`. `DS_ERROR_STATE` sans mode, ou en duel si le joueur n'est pas tombé.
    pub game_command: unsafe extern "C" fn(s: *mut DsSession, command: u32) -> i32,
    /// `DS_ERROR_STATE` sans mode, ou avant `start`.
    pub get_game_state:
        unsafe extern "C" fn(s: *mut DsSession, delay_s: f64, out: *mut DsGameState) -> i32,
    /// Explique `DS_UNRANKED_*` au pilote. Rend la longueur du texte complet, sans le zéro final.
    pub unranked_reasons: unsafe extern "C" fn(bits: u32, buf: *mut c_char, len: usize) -> usize,
    /// Garde les tours du mode de jeu dans `<root>/profiles/<id>/`, créé au besoin. Avant `start` ;
    /// facultatif. Un profil illisible n'empêche pas de voler : `DS_EVENT_RECORD` dit pourquoi.
    /// `destroy` attend la dernière écriture.
    pub open_profile:
        unsafe extern "C" fn(s: *mut DsSession, root: *const c_char, id: *const c_char) -> i32,
    /// Records à battre pour ces choix : quatre au plus, un par pilotage qui en a. Sans session,
    /// depuis tout thread, même pendant un vol. Ne crée aucun dossier. Relit la carte et tout le profil : attend le
    /// disque. Avec `DS_OK`, `error` reçoit les notes du profil, comme une fiche illisible.
    pub records_get: unsafe extern "C" fn(
        c: *const DsCatalog,
        root: *const c_char,
        id: *const c_char,
        query: *const DsRecordQuery,
        out: *mut DsRecord,
        count: *mut u32,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Clé de `DsDevice`, avant le premier `set_input_source`. NULL : le seul appareil branché.
    /// Absent, il n'est jamais remplacé par un autre : `DS_EVENT_RADIO` le dit.
    pub choose_device: unsafe extern "C" fn(s: *mut DsSession, key: *const c_char) -> i32,
    /// Lit les appareils pour les menus, sans session. `calibrations` : même dossier que `create`.
    /// `key` : comme `choose_device`. Une radio est alors réservée : fermer avant un vol.
    pub open_controls: unsafe extern "C" fn(
        calibrations: *const c_char,
        key: *const c_char,
        out: *mut *mut DsControls,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub controls_view: unsafe extern "C" fn(c: *const DsControls, out: *mut DsControlsView) -> i32,
    /// Change d'appareil. Abandonne l'étalonnage en cours.
    pub controls_choose: unsafe extern "C" fn(c: *mut DsControls, key: *const c_char) -> i32,
    /// `DS_CONTROL_*`. La suite se lit dans `controls_view`.
    pub controls_do: unsafe extern "C" fn(c: *mut DsControls, action: u32, value: u32) -> i32,
    /// Rend l'appareil. NULL accepté.
    pub close_controls: unsafe extern "C" fn(c: *mut DsControls) -> i32,
    /// Lit et change les réglages Betaflight d'un drone, sans session. `workdir` : celui de
    /// `start`, le même pour tous les mondes. `world` : NULL pour la Terre ; sinon, seuls les
    /// réglages de ce monde sont lus et écrits, et `drone` est celui qu'il impose. Betaflight tourne le temps de chaque demande : fermer avant un vol.
    pub open_tuner: unsafe extern "C" fn(
        c: *const DsCatalog,
        drone: *const c_char,
        world: *const c_char,
        betaflight: *const c_char,
        workdir: *const c_char,
        out: *mut *mut DsTuner,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub tuner_view: unsafe extern "C" fn(t: *const DsTuner, out: *mut DsTunerView) -> i32,
    /// Refusé en entier, ou appliqué en entier. La suite se lit dans `tuner_view`.
    pub tuner_apply: unsafe extern "C" fn(t: *mut DsTuner, wanted: *const DsTuning) -> i32,
    /// `DS_TUNER_*`
    pub tuner_do: unsafe extern "C" fn(t: *mut DsTuner, action: u32, value: u32) -> i32,
    /// Annule la demande en cours. NULL accepté.
    pub close_tuner: unsafe extern "C" fn(t: *mut DsTuner) -> i32,
    /// Met dans `out` un type de rates et son préréglage : 0 doux, 1 normal, 2 vif. Le reste de
    /// `out` ne change pas.
    pub tuning_preset:
        unsafe extern "C" fn(rates_type: u32, preset: u32, out: *mut DsTuning) -> i32,
    /// Plus petites et plus grandes valeurs permises pour ce type de rates.
    pub tuning_bounds:
        unsafe extern "C" fn(rates_type: u32, low: *mut DsTuning, high: *mut DsTuning) -> i32,
    /// Style de l'image et ambiance montrés, comme `realistic` et `evening` : notés avec un record,
    /// sans rien changer au vol ni au record à battre. Facultatif, avant `start`.
    pub note_view:
        unsafe extern "C" fn(s: *mut DsSession, style: *const c_char, look: *const c_char) -> i32,
    /// `open_catalog`, plus les extensions du joueur rangées dans `extensions`, qui peut manquer.
    /// Une extension refusée ne touche qu'elle-même : `catalog_extensions` dit pourquoi, ses
    /// contenus n'existent pas. NULL : la base seule.
    pub open_library: unsafe extern "C" fn(
        base: *const c_char,
        extensions: *const c_char,
        out: *mut *mut DsCatalog,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Extensions du joueur, bonnes ou refusées, sans la base.
    pub catalog_extensions:
        unsafe extern "C" fn(c: *const DsCatalog, out: *mut DsExtensionsView) -> i32,
    /// Efface ce qu'une coupure a laissé. Au lancement, avant `open_library`. Avec `DS_OK`,
    /// `error` reçoit ce qui ne s'efface pas, une ligne chacun : à dire au joueur, puis continuer.
    pub clean_extensions: unsafe extern "C" fn(
        extensions: *const c_char,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Lit les archives `.dext` posées dans `folder`, sans rien écrire. Dossier absent : aucune.
    /// `extensions` dit seulement quelles versions ont déjà été installées.
    /// Comme les trois suivantes : attend le disque, depuis tout thread, sans session ; ne change
    /// pas un catalogue ouvert, à fermer puis à rouvrir ensuite.
    pub list_offers: unsafe extern "C" fn(
        folder: *const c_char,
        extensions: *const c_char,
        out: *mut *mut DsOffers,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub offers_view: unsafe extern "C" fn(o: *const DsOffers, out: *mut DsExtensionsView) -> i32,
    /// NULL accepté.
    pub close_offers: unsafe extern "C" fn(o: *mut DsOffers) -> i32,
    /// `shown` : 32 octets, ceux de l'offre montrée au joueur ; une autre archive est refusée.
    /// `older` : 1 si le joueur a confirmé vouloir une version plus ancienne que `newer`. En
    /// cas d'échec, l'ancienne version reste. Déjà installée : `DS_OK`.
    pub install_extension: unsafe extern "C" fn(
        archive: *const c_char,
        extensions: *const c_char,
        shown: *const u8,
        older: u32,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Efface l'extension et sa version de secours. Les records restent.
    pub remove_extension: unsafe extern "C" fn(
        extensions: *const c_char,
        id: *const c_char,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Revient à la version de secours ; l'autre prend sa place.
    pub restore_extension: unsafe extern "C" fn(
        extensions: *const c_char,
        id: *const c_char,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Mode de jeu, ou leçon (contenu « lesson » du catalogue, choisie aussi par `load_mode`, avec
    /// sa carte et son drone). Sans session, depuis tout thread. Attend le disque.
    pub mode_info: unsafe extern "C" fn(
        c: *const DsCatalog,
        id: *const c_char,
        out: *mut DsModeInfo,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Progression d'une leçon avec un `DS_DEVICE_*`, à part des records. Sans session, depuis
    /// tout thread, même pendant un vol. Ne crée aucun dossier. Attend le disque. Avec `DS_OK`,
    /// `error` reçoit une note si elle est abîmée ; celles des records viennent de `records_get`.
    pub progress_get: unsafe extern "C" fn(
        c: *const DsCatalog,
        root: *const c_char,
        id: *const c_char,
        lesson: *const c_char,
        device: u32,
        out: *mut DsProgress,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Texte `DS_TEXT_*` de la leçon en cours. Le conseil change pendant `poll_events`.
    /// `DS_ERROR_STATE` avant `start`, ou hors d'une leçon.
    pub get_game_text: unsafe extern "C" fn(s: *mut DsSession, what: u32, out: *mut DsText) -> i32,
    /// Zone de l'étape en cours, ou de la première avant le décollage. Mêmes erreurs que
    /// `get_game_text`.
    pub get_lesson_zone: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsLessonZone) -> i32,
    /// Ajoute un adversaire, trois au plus, un seul en duel, après un `load_mode` de genre
    /// `DS_MODE_VERSUS` ou `DS_MODE_DUEL` et avant `start`, qui les lance tous. Refusé en course si
    /// l'ordinateur ne connaît pas de tracé de cette carte pour le drone choisi. Changer de drone, de carte ou de mode les retire tous.
    /// `start` est à appeler depuis un thread qui dure : sa fin tue les adversaires. `destroy` les
    /// arrête. Attend le disque.
    pub add_opponent: unsafe extern "C" fn(
        s: *mut DsSession,
        c: *const DsCatalog,
        opponent: *const DsOpponent,
    ) -> i32,
    /// `DS_ERROR_STATE` sans adversaire, ou avant `start`. Suit `poll_events`.
    pub get_race: unsafe extern "C" fn(s: *mut DsSession, delay_s: f64, out: *mut DsRace) -> i32,
    /// Vitesse que Betaflight demande manche à fond, en °/s, limite comprise : roulis, tangage,
    /// lacet.
    pub tuning_full_stick: unsafe extern "C" fn(t: *const DsTuning, out: *mut [f64; 3]) -> i32,
    /// Remplace un fichier du joueur d'un coup, et crée son dossier : une coupure laisse l'ancien ou
    /// le nouveau, entiers. À côté, `<path>.part` sert le temps d'écrire.
    pub save_file: unsafe extern "C" fn(
        path: *const c_char,
        bytes: *const u8,
        len: usize,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Ce que donneront ces choix. `root` NULL : sans profil, `other_map` vaut 0. Sans session,
    /// depuis tout thread. Relit la carte et attend le disque.
    pub outlook: unsafe extern "C" fn(
        c: *const DsCatalog,
        root: *const c_char,
        id: *const c_char,
        query: *const DsRecordQuery,
        out: *mut DsOutlook,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Identifiant de la carte chargée, à noter avec chaque record : `outlook` s'en sert. Aucun
    /// effet sur le vol. Facultatif, après `load_map` et avant `start`.
    pub note_map: unsafe extern "C" fn(s: *mut DsSession, id: *const c_char) -> i32,
    /// Monde du catalogue, avant `start` : il impose son air, sa gravité, son drone et les réglages
    /// Betaflight qui vont avec. `id` NULL : retour sur Terre, drone à choisir de nouveau, et
    /// l'air de `set_environment` oublié. Refusé si la météo ou le mode déjà choisis n'y sont pas
    /// possibles ; le monde précédent reste alors.
    /// Ensuite, tout autre drone et `set_environment` sont refusés. Attend le disque.
    pub load_world:
        unsafe extern "C" fn(s: *mut DsSession, c: *const DsCatalog, id: *const c_char) -> i32,
    /// `DS_ERROR_STATE` sur Terre.
    pub get_world: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsWorld) -> i32,
    /// Avant `start`, sur un monde choisi : il refera ses réglages Betaflight avec le préréglage du
    /// monde. Les anciens restent parmi les versions gardées. `DS_ERROR_STATE` sur Terre.
    pub reset_world_settings: unsafe extern "C" fn(s: *mut DsSession) -> i32,
    /// `out` vaut 1 si l'ordinateur a un tracé de cette carte pour ce drone, donc peut y faire la
    /// course ; 0 sinon, contenu inconnu compris. N'attend pas le disque. Depuis tout thread.
    pub rivals_fly: unsafe extern "C" fn(
        c: *const DsCatalog,
        map: *const c_char,
        drone: *const c_char,
        out: *mut u32,
    ) -> i32,
    /// Altitude du point le plus haut du décor à chaque nœud d'une grille, en m : dessous, il ne
    /// pleut pas. `low_m` : x et y du premier nœud ; `count` : nœuds selon x puis y,
    /// `DS_MAX_ROOFS` au plus en tout ; `out` : autant de valeurs, x d'abord, `-inf` s'il n'y a
    /// rien. Les arbres n'abritent pas. Depuis tout thread.
    pub package_roofs: unsafe extern "C" fn(
        p: *const DsPackage,
        low_m: *const f64,
        step_m: f64,
        count: *const u32,
        out: *mut f32,
    ) -> i32,
    /// Atelier : change hélices, moteurs et batterie d'un drone, sans session. `data` : dossier du
    /// joueur, créé au besoin ; rien n'est écrit ailleurs. `headless` et `betaflight` : programmes
    /// du vol automatique, qui peuvent manquer. N'attend rien : `busy`, puis le premier modèle
    /// choisi et les listes remplies, ou `DS_WORKSHOP_FILES` si le dossier est illisible.
    /// `settings` : `workdir` du 5 pouces livré. Une copie gardée reçoit une fois les réglages que
    /// le pilote y a faits, dans `settings`, un tiret, puis l'identifiant du nouveau drone.
    pub open_workshop: unsafe extern "C" fn(
        data: *const c_char,
        headless: *const c_char,
        betaflight: *const c_char,
        settings: *const c_char,
        out: *mut *mut DsWorkshop,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    pub workshop_view: unsafe extern "C" fn(w: *const DsWorkshop, out: *mut DsWorkshopView) -> i32,
    /// Rang dans la liste, moins de `drone_count`. Relire après chaque `done`.
    pub workshop_drone:
        unsafe extern "C" fn(w: *const DsWorkshop, index: u32, out: *mut DsWorkshopDrone) -> i32,
    /// `slot` : `DS_WORKSHOP_PROP`, `MOTOR` ou `BATTERY`. Ne change plus après l'ouverture.
    pub workshop_part: unsafe extern "C" fn(
        w: *const DsWorkshop,
        slot: u32,
        index: u32,
        out: *mut DsWorkshopPart,
    ) -> i32,
    /// Essai à blanc de ces trois pièces et de cette forme sur ce drone : devient le brouillon, rien
    /// n'est écrit. `shape` NULL : la forme que le drone a déjà. `DS_ERROR_ARGUMENT` hors des bornes.
    pub workshop_try: unsafe extern "C" fn(
        w: *mut DsWorkshop,
        drone: u32,
        parts: *const [u32; 3],
        shape: *const DsWorkshopShape,
    ) -> i32,
    /// Dessin du brouillon, ou du drone tel qu'il est gardé si `kept` vaut 1. `DS_ERROR_STATE`
    /// pendant une demande. Valable jusqu'à la demande suivante, ou la fermeture.
    pub workshop_model:
        unsafe extern "C" fn(w: *const DsWorkshop, kept: u32, out: *mut DsWorkshopModel) -> i32,
    /// `DS_WORKSHOP_KEEP`, `VALIDATE` ou `STOP`. La suite se lit dans `workshop_view`.
    pub workshop_do: unsafe extern "C" fn(w: *mut DsWorkshop, action: u32) -> i32,
    /// Abandonne le brouillon. NULL accepté. Attend la demande en cours : pour ne rien figer,
    /// demander `DS_WORKSHOP_STOP`, puis fermer quand `busy` vaut 0.
    pub close_workshop: unsafe extern "C" fn(w: *mut DsWorkshop) -> i32,
    /// `open_library`, plus les drones « local/nom » de l'atelier. `player` : le `data` de
    /// `open_workshop`, ou NULL. `choose_vehicle` les relit, mais la liste date de l'ouverture :
    /// rouvrir après l'atelier. Relit chaque drone : hors du fil du jeu s'il y en a beaucoup.
    pub open_player_library: unsafe extern "C" fn(
        base: *const c_char,
        extensions: *const c_char,
        player: *const c_char,
        out: *mut *mut DsCatalog,
        error: *mut c_char,
        error_len: usize,
    ) -> i32,
    /// Personne simulée de la leçon en cours : `center_m` est le point du sol où elle se tient,
    /// celui d'où la leçon mesure ses distances. `DS_SHAPE_NONE` : la leçon n'en a pas. Le
    /// drone la heurte. Mêmes erreurs que `get_game_text`.
    pub get_lesson_person: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsLessonZone) -> i32,
    /// Duel en cours ou fini. `DS_ERROR_STATE` hors d'un duel, ou avant `start`. Suit `poll_events`,
    /// au rythme qu'on veut : les touches se jugent à chaque pas du vol, pas ici.
    pub get_duel: unsafe extern "C" fn(s: *mut DsSession, delay_s: f64, out: *mut DsDuel) -> i32,
    /// Met dans `out` `DS_PREPARED_*`. Mêmes `drone`, `world` et `workdir` que `open_tuner`. Lit
    /// le disque, sans lancer Betaflight.
    pub drone_prepared: unsafe extern "C" fn(
        c: *const DsCatalog,
        drone: *const c_char,
        world: *const c_char,
        workdir: *const c_char,
        out: *mut u32,
    ) -> i32,
    /// Avant `start` : établi. Betaflight tourne et se règle, aucun moteur n'a de courant. Seul :
    /// `start` est refusé avec un mode ou un adversaire.
    pub set_bench: unsafe extern "C" fn(s: *mut DsSession, on: u32) -> i32,
    /// `DS_ERROR_STATE` hors de l'établi.
    pub get_bench: unsafe extern "C" fn(s: *mut DsSession, out: *mut DsBench) -> i32,
}

static API: DsApi = DsApi {
    version: DS_API_VERSION,
    size: size_of::<DsApi>() as u32,
    create,
    destroy,
    last_error,
    set_vehicle,
    load_map,
    set_environment,
    start,
    set_paused,
    reset,
    relaunch,
    sample,
    poll_events,
    get_stats,
    start_recording,
    stop_recording,
    set_input_source,
    set_channels,
    set_input_owner,
    get_radio_state,
    write_map,
    arming_reasons,
    open_package,
    package_view,
    close_package,
    set_damage,
    repair,
    get_damage,
    mend,
    upright,
    get_damage_text,
    get_vehicle,
    open_catalog,
    catalog_view,
    close_catalog,
    choose_vehicle,
    open_map,
    load_weather,
    set_weather,
    get_weather,
    sample_wind,
    load_mode,
    game_command,
    get_game_state,
    unranked_reasons,
    open_profile,
    records_get,
    choose_device,
    open_controls,
    controls_view,
    controls_choose,
    controls_do,
    close_controls,
    open_tuner,
    tuner_view,
    tuner_apply,
    tuner_do,
    close_tuner,
    tuning_preset,
    tuning_bounds,
    note_view,
    open_library,
    catalog_extensions,
    clean_extensions,
    list_offers,
    offers_view,
    close_offers,
    install_extension,
    remove_extension,
    restore_extension,
    mode_info,
    progress_get,
    get_game_text,
    get_lesson_zone,
    add_opponent,
    get_race,
    tuning_full_stick,
    save_file,
    outlook,
    note_map,
    load_world,
    get_world,
    reset_world_settings,
    rivals_fly,
    package_roofs,
    open_workshop,
    workshop_view,
    workshop_drone,
    workshop_part,
    workshop_try,
    workshop_model,
    workshop_do,
    close_workshop,
    open_player_library,
    get_lesson_person,
    get_duel,
    drone_prepared,
    set_bench,
    get_bench,
};

/// Table des fonctions, valable tant que la bibliothèque est chargée. NULL si la version
/// demandée n'est pas exactement celle-ci.
#[unsafe(no_mangle)]
pub extern "C" fn ds_get_api(version: u32) -> *const DsApi {
    if version == DS_API_VERSION {
        &raw const API
    } else {
        std::ptr::null()
    }
}

/// Appelle `f` si le pointeur et la place sont bons.
///
/// # Safety
/// `s` est nul, ou vient de `create` et n'est utilisé que par ce thread.
unsafe fn with(
    s: *mut DsSession,
    seat: u32,
    f: impl FnOnce(&mut DsSession) -> Result<(), Failure>,
) -> i32 {
    // SAFETY: contrat de la fonction.
    let Some(s) = (unsafe { s.as_mut() }) else {
        return DS_ERROR_ARGUMENT;
    };
    attempt(s, |s| {
        if seat != 0 {
            return Err(Failure::Argument(
                "Place inconnue : seule la place 0 existe",
            ));
        }
        f(s)
    })
}

/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn path(p: *const c_char) -> Result<PathBuf, Failure> {
    if p.is_null() {
        return Err(Failure::Argument("Chemin manquant"));
    }
    // SAFETY: contrat de la fonction.
    let bytes = unsafe { CStr::from_ptr(p) }.to_bytes();
    Ok(PathBuf::from(OsStr::from_bytes(bytes)))
}

/// # Safety
/// `p` est nul ou désigne `len` octets.
unsafe fn bytes<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if p.is_null() {
        return &[];
    }
    // SAFETY: contrat de la fonction.
    unsafe { std::slice::from_raw_parts(p, len) }
}

/// # Safety
/// `out` est nul ou modifiable.
unsafe fn put<T>(out: *mut T, value: T) -> Result<(), Failure> {
    if out.is_null() {
        return Err(Failure::Argument("Destination manquante"));
    }
    // SAFETY: contrat de la fonction.
    unsafe { out.write(value) };
    Ok(())
}

unsafe extern "C" fn create(calibrations: *const c_char, out: *mut *mut DsSession) -> i32 {
    if out.is_null() {
        return DS_ERROR_ARGUMENT;
    }
    // SAFETY: nul accepté ; sinon chaîne C selon le contrat.
    let dir = unsafe { path(calibrations) }.ok();
    let made = catch_unwind(AssertUnwindSafe(|| Box::new(DsSession::new(dir))));
    let (code, session) = match made {
        Ok(s) => (DS_OK, Box::into_raw(s)),
        Err(_) => (DS_ERROR_INTERNAL, std::ptr::null_mut()),
    };
    // SAFETY: non nul, et modifiable selon le contrat.
    unsafe { out.write(session) };
    code
}

unsafe extern "C" fn destroy(s: *mut DsSession) -> i32 {
    if s.is_null() {
        return DS_OK;
    }
    // SAFETY: vient de `create`, et l'appelant ne s'en sert plus.
    let s = unsafe { Box::from_raw(s) };
    match catch_unwind(AssertUnwindSafe(|| drop(s))) {
        Ok(()) => DS_OK,
        Err(_) => DS_ERROR_INTERNAL,
    }
}

unsafe extern "C" fn last_error(s: *const DsSession, buf: *mut c_char, len: usize) -> usize {
    // SAFETY: nul, ou vient de `create`.
    let text = unsafe { s.as_ref() }.map_or("", DsSession::error);
    // SAFETY: contrat de l'API.
    unsafe { copy_text(text, buf, len) }
}

/// Copie un texte terminé par un zéro, coupé au besoin. Rend sa longueur complète.
///
/// # Safety
/// `buf` est nul ou désigne `len` octets modifiables.
unsafe fn copy_text(text: &str, buf: *mut c_char, len: usize) -> usize {
    if !buf.is_null() && len > 0 {
        let n = text.floor_char_boundary(len - 1);
        // SAFETY: n + 1 <= len octets modifiables selon le contrat.
        unsafe {
            buf.copy_from_nonoverlapping(text.as_ptr().cast(), n);
            buf.add(n).write(0);
        }
    }
    text.len()
}

unsafe extern "C" fn arming_reasons(blocks: u32, buf: *mut c_char, len: usize) -> usize {
    let reasons: Vec<_> = drone_bf_link::ArmingBlocks(blocks).reasons().collect();
    // SAFETY: contrat de l'API.
    unsafe { copy_text(&reasons.join(", "), buf, len) }
}

unsafe extern "C" fn unranked_reasons(bits: u32, buf: *mut c_char, len: usize) -> usize {
    let reasons: Vec<_> = drone_runtime::Reasons(bits).texts().collect();
    // SAFETY: contrat de l'API.
    unsafe { copy_text(&reasons.join(" ; "), buf, len) }
}

/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn word<'a>(p: *const c_char, missing: &'static str) -> Result<&'a [u8], Failure> {
    if p.is_null() {
        return Err(Failure::Argument(missing));
    }
    // SAFETY: contrat de la fonction.
    Ok(unsafe { CStr::from_ptr(p) }.to_bytes())
}

/// Dossier des profils. Vide, il désignerait le dossier de travail du jeu.
///
/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn profiles(p: *const c_char) -> Result<PathBuf, Failure> {
    // SAFETY: contrat de la fonction.
    let root = unsafe { path(p) }?;
    if root.as_os_str().is_empty() {
        return Err(Failure::Argument("Chemin vide"));
    }
    Ok(root)
}

unsafe extern "C" fn open_profile(
    s: *mut DsSession,
    root: *const c_char,
    id: *const c_char,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            s.open_profile(profiles(root)?, word(id, "Profil manquant")?)
        })
    }
}

unsafe extern "C" fn note_view(
    s: *mut DsSession,
    style: *const c_char,
    look: *const c_char,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            s.note_view([
                word(style, "Style manquant")?,
                word(look, "Ambiance manquante")?,
            ])
        })
    }
}

/// # Safety
/// Les textes de `q` sont nuls ou des chaînes C, valables tant que la réponse sert.
unsafe fn question(q: &DsRecordQuery) -> Result<records::Query<'_>, Failure> {
    // SAFETY: contrat de la fonction.
    unsafe {
        Ok(records::Query {
            mode: word(q.mode, "Mode manquant")?,
            map: word(q.map, "Carte manquante")?,
            drone: word(q.drone, "Drone manquant")?,
            weather: word(q.weather, "").ok(),
            seed: q.seed.as_ref().copied(),
            shelter: q.shelter,
            damage: q.damage,
            world: word(q.world, "").ok(),
        })
    }
}

unsafe extern "C" fn rivals_fly(
    c: *const DsCatalog,
    map: *const c_char,
    drone: *const c_char,
    out: *mut u32,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        answer(out, std::ptr::null_mut(), 0, || {
            let (c, map) = wanted(c, map)?;
            let fly = c.rivals_fly(map, word(drone, "Drone manquant")?)?;
            Ok((fly.into(), String::new()))
        })
    }
}

unsafe extern "C" fn outlook(
    c: *const DsCatalog,
    root: *const c_char,
    id: *const c_char,
    query: *const DsRecordQuery,
    out: *mut DsOutlook,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        answer(out, error, error_len, || {
            let c = c.as_ref().ok_or(Failure::Argument("Catalogue manquant"))?;
            let q = query
                .as_ref()
                .ok_or(Failure::Argument("Question manquante"))?;
            let q = question(q)?;
            let found = if root.is_null() {
                records::outlook(c, None, &q)
            } else {
                let id = String::from_utf8_lossy(word(id, "Profil manquant")?);
                records::outlook(c, Some((&profiles(root)?, &id)), &q)
            };
            Ok((found?, String::new()))
        })
    }
}

unsafe extern "C" fn note_map(s: *mut DsSession, id: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.note_map(word(id, "Carte manquante")?)) }
}

unsafe extern "C" fn records_get(
    c: *const DsCatalog,
    root: *const c_char,
    id: *const c_char,
    query: *const DsRecordQuery,
    out: *mut DsRecord,
    count: *mut u32,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    let read = || {
        if out.is_null() || count.is_null() {
            return Err(Failure::Argument("Destination manquante"));
        }
        // SAFETY: pointeurs nuls ou valables selon le contrat de l'API.
        unsafe {
            let c = c.as_ref().ok_or(Failure::Argument("Catalogue manquant"))?;
            let q = query
                .as_ref()
                .ok_or(Failure::Argument("Question manquante"))?;
            let root = profiles(root)?;
            let id = String::from_utf8_lossy(word(id, "Profil manquant")?);
            let query = question(q)?;
            records::read(c, &root, &id, &query)
        }
    };
    let (code, found, text) = match catch_unwind(AssertUnwindSafe(read)) {
        Ok(Ok((found, notes))) => (DS_OK, found, notes),
        Ok(Err(failure)) => {
            let (code, text) = failure.explain();
            (code, vec![], text)
        }
        Err(_) => (
            DS_ERROR_INTERNAL,
            vec![],
            "Erreur interne pendant la lecture des records".into(),
        ),
    };
    // SAFETY: `out` a quatre places et `best_times` rend quatre pilotages au plus ; rien n'y est
    // écrit s'il est nul, car la liste est alors vide.
    unsafe {
        if !found.is_empty() {
            out.copy_from_nonoverlapping(found.as_ptr(), found.len());
        }
        if !count.is_null() {
            count.write(found.len() as u32);
        }
        copy_text(&text, error, error_len);
    }
    code
}

/// Écrit ce que rend `f`, et l'explication ou les notes. En cas d'échec, `out` ne change pas.
///
/// # Safety
/// `out` est nul ou modifiable ; `error` est nul ou désigne `error_len` octets modifiables.
unsafe fn answer<T>(
    out: *mut T,
    error: *mut c_char,
    error_len: usize,
    f: impl FnOnce() -> Result<(T, String), Failure>,
) -> i32 {
    // SAFETY: contrat de la fonction.
    let run = || f().and_then(|(value, notes)| unsafe { put(out, value) }.map(|()| notes));
    let (code, text) = match catch_unwind(AssertUnwindSafe(run)) {
        Ok(Ok(notes)) => (DS_OK, notes),
        Ok(Err(f)) => f.explain(),
        Err(_) => (
            DS_ERROR_INTERNAL,
            "Erreur interne pendant la lecture".into(),
        ),
    };
    // SAFETY: contrat de la fonction.
    unsafe { copy_text(&text, error, error_len) };
    code
}

unsafe extern "C" fn mode_info(
    c: *const DsCatalog,
    id: *const c_char,
    out: *mut DsModeInfo,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        answer(out, error, error_len, || {
            let (c, id) = wanted(c, id)?;
            let info = match c.duel(id)? {
                Some(mode) => records::duel_info(&mode),
                None => records::info(&c.play(id)?),
            };
            Ok((info, String::new()))
        })
    }
}

unsafe extern "C" fn progress_get(
    c: *const DsCatalog,
    root: *const c_char,
    id: *const c_char,
    lesson: *const c_char,
    device: u32,
    out: *mut DsProgress,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        answer(out, error, error_len, || {
            let (c, lesson) = wanted(c, lesson)?;
            let root = profiles(root)?;
            let id = String::from_utf8_lossy(word(id, "Profil manquant")?);
            records::lesson(c, &root, &id, lesson, device)
        })
    }
}

unsafe extern "C" fn get_game_text(s: *mut DsSession, what: u32, out: *mut DsText) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.game_text(what)?)) }
}

unsafe extern "C" fn get_lesson_zone(s: *mut DsSession, out: *mut DsLessonZone) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.lesson_zone()?)) }
}

unsafe extern "C" fn get_lesson_person(s: *mut DsSession, out: *mut DsLessonZone) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.lesson_person()?)) }
}

/// Clé d'un appareil ; NULL ou vide : aucune.
///
/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn device_key(p: *const c_char) -> Option<String> {
    // SAFETY: contrat de la fonction.
    let key = unsafe { word(p, "") }.ok()?;
    (!key.is_empty()).then(|| String::from_utf8_lossy(key).into_owned())
}

unsafe extern "C" fn choose_device(s: *mut DsSession, key: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.choose_device(device_key(key))) }
}

unsafe extern "C" fn open_controls(
    calibrations: *const c_char,
    key: *const c_char,
    out: *mut *mut DsControls,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            DsControls::open(profiles(calibrations)?, device_key(key))
        })
    }
}

/// # Safety
/// `c` est nul, ou vient de `open_controls`, de `open_tuner` ou de `open_workshop`.
unsafe fn control<T>(c: *const T, f: impl FnOnce(&T) -> Result<(), Failure>) -> i32 {
    // SAFETY: contrat de la fonction.
    let Some(c) = (unsafe { c.as_ref() }) else {
        return DS_ERROR_ARGUMENT;
    };
    match catch_unwind(AssertUnwindSafe(|| f(c))) {
        Ok(Ok(())) => DS_OK,
        Ok(Err(failure)) => failure.explain().0,
        Err(_) => DS_ERROR_INTERNAL,
    }
}

unsafe extern "C" fn controls_view(c: *const DsControls, out: *mut DsControlsView) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(c, |c| put(out, c.view())) }
}

unsafe extern "C" fn controls_choose(c: *mut DsControls, key: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(c, |c| c.choose(device_key(key))) }
}

unsafe extern "C" fn controls_do(c: *mut DsControls, action: u32, value: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(c, |c| c.act(action, value)) }
}

unsafe extern "C" fn close_controls(c: *mut DsControls) -> i32 {
    if !c.is_null() {
        // SAFETY: vient de `open_controls`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(c) });
    }
    DS_OK
}

unsafe extern "C" fn open_tuner(
    c: *const DsCatalog,
    drone: *const c_char,
    world: *const c_char,
    betaflight: *const c_char,
    workdir: *const c_char,
    out: *mut *mut DsTuner,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            let (c, id) = wanted(c, drone)?;
            let (elf, workdir) = (path(betaflight)?, profiles(workdir)?);
            if world.is_null() {
                return DsTuner::open(c.drone(id)?, elf, workdir);
            }
            DsTuner::open_on(c.world(wanted(c, world)?.1)?, id, elf, workdir)
        })
    }
}

unsafe extern "C" fn drone_prepared(
    c: *const DsCatalog,
    drone: *const c_char,
    world: *const c_char,
    workdir: *const c_char,
    out: *mut u32,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        control(c, |c| {
            let (id, workdir) = (wanted(c, drone)?.1, profiles(workdir)?);
            let own = catalog::resolve(id)?.extension() == LOCAL;
            let world = match world.is_null() {
                true => None,
                false => Some(c.world(wanted(c, world)?.1)?),
            };
            put(
                out,
                tuning::prepared(&c.drone(id)?, own, workdir, world.as_ref()),
            )
        })
    }
}

unsafe extern "C" fn tuner_view(t: *const DsTuner, out: *mut DsTunerView) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(t, |t| put(out, t.view())) }
}

unsafe extern "C" fn tuner_apply(t: *mut DsTuner, wanted: *const DsTuning) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        control(t, |t| {
            t.apply(
                wanted
                    .as_ref()
                    .ok_or(Failure::Argument("Réglages manquants"))?,
            )
        })
    }
}

unsafe extern "C" fn tuner_do(t: *mut DsTuner, action: u32, value: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(t, |t| t.act(action, value)) }
}

unsafe extern "C" fn close_tuner(t: *mut DsTuner) -> i32 {
    if !t.is_null() {
        // SAFETY: vient de `open_tuner`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(t) });
    }
    DS_OK
}

unsafe extern "C" fn open_workshop(
    data: *const c_char,
    headless: *const c_char,
    betaflight: *const c_char,
    settings: *const c_char,
    out: *mut *mut DsWorkshop,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            let programs = Programs {
                headless: path(headless)?,
                betaflight: path(betaflight)?,
            };
            DsWorkshop::open(&profiles(data)?, programs, path(settings)?)
        })
    }
}

unsafe extern "C" fn workshop_view(w: *const DsWorkshop, out: *mut DsWorkshopView) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(w, |w| put(out, w.view())) }
}

unsafe extern "C" fn workshop_drone(
    w: *const DsWorkshop,
    index: u32,
    out: *mut DsWorkshopDrone,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(w, |w| put(out, w.drone(index)?)) }
}

unsafe extern "C" fn workshop_part(
    w: *const DsWorkshop,
    slot: u32,
    index: u32,
    out: *mut DsWorkshopPart,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(w, |w| put(out, w.part(slot, index)?)) }
}

unsafe extern "C" fn workshop_try(
    w: *mut DsWorkshop,
    drone: u32,
    parts: *const [u32; 3],
    shape: *const DsWorkshopShape,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        control(w, |w| {
            let parts = parts
                .as_ref()
                .ok_or(Failure::Argument("Pièces manquantes"))?;
            w.attempt(drone, *parts, shape.as_ref().copied())
        })
    }
}

unsafe extern "C" fn workshop_model(
    w: *const DsWorkshop,
    kept: u32,
    out: *mut DsWorkshopModel,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(w, |w| put(out, w.model(kept != 0)?)) }
}

unsafe extern "C" fn workshop_do(w: *mut DsWorkshop, action: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { control(w, |w| w.act(action)) }
}

unsafe extern "C" fn close_workshop(w: *mut DsWorkshop) -> i32 {
    if !w.is_null() {
        // SAFETY: vient de `open_workshop`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(w) });
    }
    DS_OK
}

unsafe extern "C" fn tuning_preset(rates_type: u32, preset: u32, out: *mut DsTuning) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        // Copié d'abord : aucune référence ne vit pendant l'écriture.
        let made = out
            .as_ref()
            .copied()
            .ok_or(Failure::Argument("Réglages manquants"));
        let made = made.and_then(|now| tuning::preset(rates_type, preset, now));
        made.and_then(|made| put(out, made))
            .map_or_else(|f| f.explain().0, |()| DS_OK)
    }
}

unsafe extern "C" fn tuning_bounds(
    rates_type: u32,
    low: *mut DsTuning,
    high: *mut DsTuning,
) -> i32 {
    let bounds = match tuning::bounds(rates_type) {
        Ok(bounds) => bounds,
        Err(failure) => return failure.explain().0,
    };
    // SAFETY: contrat de l'API.
    let done = unsafe { put(low, bounds[0]).and_then(|()| put(high, bounds[1])) };
    done.map_or_else(|f| f.explain().0, |()| DS_OK)
}

unsafe extern "C" fn tuning_full_stick(t: *const DsTuning, out: *mut [f64; 3]) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        let speeds = t.as_ref().ok_or(Failure::Argument("Réglages manquants"));
        let speeds = speeds.and_then(tuning::full_stick);
        speeds
            .and_then(|speeds| put(out, speeds))
            .map_or_else(|f| f.explain().0, |()| DS_OK)
    }
}

unsafe extern "C" fn load_mode(s: *mut DsSession, c: *const DsCatalog, id: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let (c, id) = wanted(c, id)?;
            s.load_mode(c, id)
        })
    }
}

unsafe extern "C" fn load_world(s: *mut DsSession, c: *const DsCatalog, id: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            if id.is_null() {
                return s.leave_world();
            }
            let (c, id) = wanted(c, id)?;
            s.load_world(c, id)
        })
    }
}

unsafe extern "C" fn add_opponent(
    s: *mut DsSession,
    c: *const DsCatalog,
    opponent: *const DsOpponent,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let o = opponent.as_ref();
            let o = o.ok_or(Failure::Argument("Adversaire manquant"))?;
            let (c, map) = wanted(c, o.map)?;
            let choice = race::Choice {
                program: path(o.program)?,
                extension: path(o.extension)?,
                map: catalog::resolve(map)?.to_string(),
                workdir: path(o.workdir)?,
                seed: o.seed,
                level: o.level,
                cone: o.cone,
            };
            s.add_opponent(c, choice)
        })
    }
}

unsafe extern "C" fn reset_world_settings(s: *mut DsSession) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.reset_world_settings()) }
}

unsafe extern "C" fn get_world(s: *mut DsSession, out: *mut DsWorld) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.world()?)) }
}

unsafe extern "C" fn get_race(s: *mut DsSession, delay_s: f64, out: *mut DsRace) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.race(delay_s)?)) }
}

unsafe extern "C" fn get_duel(s: *mut DsSession, delay_s: f64, out: *mut DsDuel) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.duel(delay_s)?)) }
}

unsafe extern "C" fn game_command(s: *mut DsSession, command: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.game_command(command)) }
}

unsafe extern "C" fn get_game_state(s: *mut DsSession, delay_s: f64, out: *mut DsGameState) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.game(delay_s)?)) }
}

unsafe extern "C" fn write_map(
    map: *const DsMap,
    dscol: *const c_char,
    course: *const c_char,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API : pointeurs nuls ou valables, tableaux de la longueur annoncée.
    let done = catch_unwind(|| unsafe {
        let map = map.as_ref().ok_or(Failure::Argument("Décor manquant"))?;
        map::write(map, &path(dscol)?, &path(course)?)
    });
    let (code, text) = match done {
        Ok(Ok(())) => (DS_OK, String::new()),
        Ok(Err(f)) => f.explain(),
        Err(_) => (DS_ERROR_INTERNAL, "Erreur interne pendant l'export".into()),
    };
    // SAFETY: contrat de l'API.
    unsafe { copy_text(&text, error, error_len) };
    code
}

unsafe extern "C" fn save_file(
    to: *const c_char,
    from: *const u8,
    len: usize,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API : chaîne C, et `len` octets.
    let done = catch_unwind(|| unsafe {
        let to = path(to)?;
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Failure::Failed(e.to_string()))?;
        }
        map::save(&to, bytes(from, len))
    });
    let (code, text) = match done {
        Ok(Ok(())) => (DS_OK, String::new()),
        Ok(Err(f)) => f.explain(),
        Err(_) => (
            DS_ERROR_INTERNAL,
            "Erreur interne pendant l'écriture".into(),
        ),
    };
    // SAFETY: contrat de l'API.
    unsafe { copy_text(&text, error, error_len) };
    code
}

/// Rend l'objet ouvert par `f`, ou NULL et l'explication.
///
/// # Safety
/// `out` est nul ou modifiable ; `error` est nul ou désigne `error_len` octets modifiables.
unsafe fn open<T>(
    out: *mut *mut T,
    error: *mut c_char,
    error_len: usize,
    f: impl FnOnce() -> Result<T, Failure>,
) -> i32 {
    if out.is_null() {
        return DS_ERROR_ARGUMENT;
    }
    let (code, text, made) = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(made)) => (DS_OK, String::new(), Box::into_raw(Box::new(made))),
        Ok(Err(f)) => {
            let (code, text) = f.explain();
            (code, text, std::ptr::null_mut())
        }
        Err(_) => {
            let text = "Erreur interne pendant la lecture".into();
            (DS_ERROR_INTERNAL, text, std::ptr::null_mut())
        }
    };
    // SAFETY: `out` est non nul ; le reste vient du contrat de la fonction.
    unsafe {
        out.write(made);
        copy_text(&text, error, error_len);
    }
    code
}

/// # Safety
/// `c` est nul ou vient de `open_catalog` ; `id` est nul ou désigne une chaîne C.
unsafe fn wanted<'a>(
    c: *const DsCatalog,
    id: *const c_char,
) -> Result<(&'a DsCatalog, &'a [u8]), Failure> {
    // SAFETY: contrat de la fonction.
    let c = unsafe { c.as_ref() }.ok_or(Failure::Argument("Catalogue manquant"))?;
    if id.is_null() {
        return Err(Failure::Argument("Identifiant manquant"));
    }
    // SAFETY: contrat de la fonction.
    Ok((c, unsafe { CStr::from_ptr(id) }.to_bytes()))
}

unsafe extern "C" fn open_catalog(
    dir: *const c_char,
    out: *mut *mut DsCatalog,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            DsCatalog::open(&path(dir)?, None, None)
        })
    }
}

unsafe extern "C" fn open_library(
    base: *const c_char,
    extensions: *const c_char,
    out: *mut *mut DsCatalog,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { open_player_library(base, extensions, std::ptr::null(), out, error, error_len) }
}

unsafe extern "C" fn open_player_library(
    base: *const c_char,
    extensions: *const c_char,
    player: *const c_char,
    out: *mut *mut DsCatalog,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API ; nul accepté pour `extensions` et `player`.
    unsafe {
        open(out, error, error_len, || {
            let (root, player) = (path(extensions).ok(), path(player).ok());
            DsCatalog::open(&path(base)?, root.as_deref(), player.as_deref())
        })
    }
}

unsafe extern "C" fn catalog_extensions(c: *const DsCatalog, out: *mut DsExtensionsView) -> i32 {
    // SAFETY: `c` est nul ou vient de `open_catalog` ; `out` est nul ou modifiable.
    match unsafe { c.as_ref() }.map(|c| unsafe { put(out, c.extensions()) }) {
        Some(Ok(())) => DS_OK,
        _ => DS_ERROR_ARGUMENT,
    }
}

/// Fait `f`, puis copie son message, ou pourquoi elle a échoué.
///
/// # Safety
/// `error` est nul ou désigne `error_len` octets modifiables.
unsafe fn told(
    error: *mut c_char,
    error_len: usize,
    f: impl FnOnce() -> Result<String, Failure>,
) -> i32 {
    let (code, text) = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(text)) => (DS_OK, text),
        Ok(Err(f)) => f.explain(),
        Err(_) => (DS_ERROR_INTERNAL, "Erreur interne".into()),
    };
    // SAFETY: contrat de la fonction.
    unsafe { copy_text(&text, error, error_len) };
    code
}

/// Dossier des extensions. Vide, il désignerait le dossier de travail du jeu.
///
/// # Safety
/// `p` est nul ou désigne une chaîne C.
unsafe fn extensions_root(p: *const c_char) -> Result<PathBuf, Failure> {
    // SAFETY: contrat de la fonction.
    let root = unsafe { path(p) }?;
    if root.as_os_str().is_empty() {
        return Err(Failure::Argument("Dossier des extensions vide"));
    }
    Ok(root)
}

/// # Safety
/// `id` est nul ou désigne une chaîne C.
unsafe fn extension_id(id: *const c_char) -> Result<String, Failure> {
    // SAFETY: contrat de la fonction.
    let id = unsafe { word(id, "Extension manquante") }?;
    Ok(String::from_utf8_lossy(id).into_owned())
}

unsafe extern "C" fn clean_extensions(
    extensions: *const c_char,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        told(error, error_len, || {
            let stuck = drone_install::clean(&extensions_root(extensions)?);
            let stuck = stuck.map_err(catalog::failed)?;
            let lines: Vec<_> = stuck.iter().map(ToString::to_string).collect();
            Ok(lines.join("\n"))
        })
    }
}

unsafe extern "C" fn list_offers(
    folder: *const c_char,
    extensions: *const c_char,
    out: *mut *mut DsOffers,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            DsOffers::open(&path(folder)?, &extensions_root(extensions)?)
        })
    }
}

unsafe extern "C" fn offers_view(o: *const DsOffers, out: *mut DsExtensionsView) -> i32 {
    // SAFETY: `o` est nul ou vient de `list_offers` ; `out` est nul ou modifiable.
    match unsafe { o.as_ref() }.map(|o| unsafe { put(out, o.view()) }) {
        Some(Ok(())) => DS_OK,
        _ => DS_ERROR_ARGUMENT,
    }
}

unsafe extern "C" fn close_offers(o: *mut DsOffers) -> i32 {
    if !o.is_null() {
        // SAFETY: vient de `list_offers`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(o) });
    }
    DS_OK
}

unsafe extern "C" fn install_extension(
    archive: *const c_char,
    extensions: *const c_char,
    shown: *const u8,
    older: u32,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API ; `shown` est nul ou désigne 32 octets.
    unsafe {
        told(error, error_len, || {
            let (archive, root) = (path(archive)?, extensions_root(extensions)?);
            let shown = shown.cast::<[u8; 32]>().as_ref();
            let shown = shown.ok_or(Failure::Argument("Empreinte manquante"))?;
            let shown = blake3::Hash::from_bytes(*shown);
            let done =
                drone_install::install(&archive, &root, &catalog::keys()?, shown, older != 0);
            done.map_err(catalog::failed).map(|_| String::new())
        })
    }
}

unsafe extern "C" fn remove_extension(
    extensions: *const c_char,
    id: *const c_char,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        told(error, error_len, || {
            let (root, id) = (extensions_root(extensions)?, extension_id(id)?);
            let done = drone_install::remove(&root, &id);
            done.map_err(catalog::failed).map(|()| String::new())
        })
    }
}

unsafe extern "C" fn restore_extension(
    extensions: *const c_char,
    id: *const c_char,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        told(error, error_len, || {
            let (root, id) = (extensions_root(extensions)?, extension_id(id)?);
            let done = drone_install::restore(&root, &id, &catalog::keys()?);
            done.map_err(catalog::failed).map(|_| String::new())
        })
    }
}

unsafe extern "C" fn catalog_view(c: *const DsCatalog, out: *mut DsCatalogView) -> i32 {
    // SAFETY: `c` est nul ou vient de `open_catalog` ; `out` est nul ou modifiable.
    match unsafe { c.as_ref() }.map(|c| unsafe { put(out, c.view()) }) {
        Some(Ok(())) => DS_OK,
        _ => DS_ERROR_ARGUMENT,
    }
}

unsafe extern "C" fn close_catalog(c: *mut DsCatalog) -> i32 {
    if !c.is_null() {
        // SAFETY: vient de `open_catalog`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(c) });
    }
    DS_OK
}

unsafe extern "C" fn choose_vehicle(
    s: *mut DsSession,
    seat: u32,
    c: *const DsCatalog,
    id: *const c_char,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, seat, |s| {
            let (c, id) = wanted(c, id)?;
            s.choose_vehicle(c, id)
        })
    }
}

unsafe extern "C" fn open_map(
    c: *const DsCatalog,
    id: *const c_char,
    out: *mut *mut DsPackage,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        open(out, error, error_len, || {
            let (c, id) = wanted(c, id)?;
            c.map(id)
        })
    }
}

unsafe extern "C" fn open_package(
    dir: *const c_char,
    out: *mut *mut DsPackage,
    error: *mut c_char,
    error_len: usize,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { open(out, error, error_len, || DsPackage::open(&path(dir)?)) }
}

unsafe extern "C" fn package_view(p: *const DsPackage, out: *mut DsPackageView) -> i32 {
    // SAFETY: `p` est nul ou vient de `open_package` ; `out` est nul ou modifiable.
    match unsafe { p.as_ref() }.map(|p| unsafe { put(out, p.view()) }) {
        Some(Ok(())) => DS_OK,
        _ => DS_ERROR_ARGUMENT,
    }
}

unsafe extern "C" fn package_roofs(
    p: *const DsPackage,
    low_m: *const f64,
    step_m: f64,
    count: *const u32,
    out: *mut f32,
) -> i32 {
    if low_m.is_null() || count.is_null() || out.is_null() {
        return DS_ERROR_ARGUMENT;
    }
    // SAFETY: `p` est nul ou vient de `open_package` ; deux valeurs derrière chaque pointeur.
    let (p, low, count) = unsafe {
        (
            p.as_ref(),
            *low_m.cast::<[f64; 2]>(),
            *count.cast::<[u32; 2]>(),
        )
    };
    let (low, many) = (
        DVec2::from_array(low),
        u64::from(count[0]) * u64::from(count[1]),
    );
    let sound = low.is_finite() && step_m.is_finite() && step_m > 0.0;
    let Some(p) = p.filter(|_| sound && many <= u64::from(DS_MAX_ROOFS)) else {
        return DS_ERROR_ARGUMENT;
    };
    let top = p.roofs(low, step_m, count.map(|n| n as usize));
    // SAFETY: l'appelant donne `count[0] × count[1]` places.
    unsafe { out.copy_from_nonoverlapping(top.as_ptr(), top.len()) };
    DS_OK
}

unsafe extern "C" fn close_package(p: *mut DsPackage) -> i32 {
    if !p.is_null() {
        // SAFETY: vient de `open_package`, et l'appelant ne s'en sert plus.
        drop(unsafe { Box::from_raw(p) });
    }
    DS_OK
}

unsafe extern "C" fn set_vehicle(s: *mut DsSession, seat: u32, toml: *const u8, len: usize) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| s.set_vehicle(bytes(toml, len))) }
}

unsafe extern "C" fn load_map(
    s: *mut DsSession,
    dscol: *const u8,
    dscol_len: usize,
    course: *const u8,
    course_len: usize,
    expected_hash: *const u8,
    request: *mut u32,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let hash = expected_hash.cast::<[u8; 32]>().as_ref();
            let id = s.load_map(bytes(dscol, dscol_len), bytes(course, course_len), hash)?;
            put(request, id)
        })
    }
}

unsafe extern "C" fn set_environment(s: *mut DsSession, e: *const DsEnvironment) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let e = e.as_ref().ok_or(Failure::Argument("Milieu manquant"))?;
            s.set_environment(e)
        })
    }
}

unsafe extern "C" fn start(
    s: *mut DsSession,
    betaflight: *const c_char,
    settings: *const c_char,
    workdir: *const c_char,
    seed: u64,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let settings = (!settings.is_null()).then(|| path(settings)).transpose()?;
            s.start(path(betaflight)?, settings, path(workdir)?, seed)
        })
    }
}

unsafe extern "C" fn set_paused(s: *mut DsSession, paused: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.set_paused(paused != 0)) }
}

unsafe extern "C" fn reset(s: *mut DsSession, seat: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, DsSession::restart) }
}

unsafe extern "C" fn set_damage(s: *mut DsSession, level: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.set_damage(level)) }
}

unsafe extern "C" fn repair(s: *mut DsSession, seat: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| s.repair()) }
}

unsafe extern "C" fn get_damage(s: *mut DsSession, seat: u32, out: *mut DsDamage) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| put(out, s.damage()?)) }
}

unsafe extern "C" fn mend(s: *mut DsSession, seat: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| s.mend()) }
}

unsafe extern "C" fn set_bench(s: *mut DsSession, on: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.set_bench(on != 0)) }
}

unsafe extern "C" fn get_bench(s: *mut DsSession, out: *mut DsBench) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.bench()?)) }
}

unsafe extern "C" fn upright(s: *mut DsSession, seat: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| s.upright()) }
}

unsafe extern "C" fn get_damage_text(s: *mut DsSession, seat: u32, out: *mut DsText) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, seat, |s| {
            put(out, session::both(&damage::state(&s.damage()?)))
        })
    }
}

unsafe extern "C" fn get_vehicle(s: *mut DsSession, seat: u32, out: *mut DsVehicle) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| put(out, s.vehicle()?)) }
}

unsafe extern "C" fn relaunch(s: *mut DsSession, seat: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, DsSession::relaunch) }
}

unsafe extern "C" fn sample(
    s: *mut DsSession,
    seat: u32,
    delay_s: f64,
    out: *mut DsSeatState,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| put(out, s.sample(delay_s)?)) }
}

unsafe extern "C" fn poll_events(
    s: *mut DsSession,
    events: *mut DsEvent,
    capacity: u32,
    count: *mut u32,
) -> i32 {
    // SAFETY: contrat de l'API ; au plus `capacity` écritures.
    unsafe {
        with(s, 0, |s| {
            put(count, 0)?;
            if events.is_null() {
                return Err(Failure::Argument("Destination manquante"));
            }
            let mut n = 0;
            for e in s.events(capacity as usize) {
                events.add(n as usize).write(e);
                n += 1;
            }
            put(count, n)
        })
    }
}

unsafe extern "C" fn get_stats(s: *mut DsSession, out: *mut DsStats) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.stats()?)) }
}

unsafe extern "C" fn start_recording(s: *mut DsSession, file: *const c_char) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.start_recording(&path(file)?)) }
}

unsafe extern "C" fn stop_recording(s: *mut DsSession) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.order(|f| f.stop_recording())) }
}

unsafe extern "C" fn set_input_source(s: *mut DsSession, seat: u32, source: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, seat, |s| s.set_input_source(source)) }
}

unsafe extern "C" fn set_channels(s: *mut DsSession, seat: u32, channels: *const u16) -> i32 {
    // SAFETY: contrat de l'API : nul ou 16 valeurs.
    unsafe {
        with(s, seat, |s| {
            s.set_channels(channels.cast::<[u16; 16]>().as_ref())
        })
    }
}

unsafe extern "C" fn set_input_owner(s: *mut DsSession, owner: u32) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| s.set_input_owner(owner)) }
}

unsafe extern "C" fn get_radio_state(s: *mut DsSession, out: *mut DsRadioState) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.radio_state())) }
}

unsafe extern "C" fn load_weather(
    s: *mut DsSession,
    c: *const DsCatalog,
    id: *const c_char,
    seed: *const u64,
    shelter: f64,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let (c, id) = wanted(c, id)?;
            s.set_weather(Some(c.weather(id)?), seed.as_ref().copied(), shelter)?;
            s.weather_id = Some(catalog::resolve(id)?.to_string());
            Ok(())
        })
    }
}

unsafe extern "C" fn set_weather(
    s: *mut DsSession,
    toml: *const u8,
    len: usize,
    seed: *const u64,
    shelter: f64,
) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe {
        with(s, 0, |s| {
            let scenario = if toml.is_null() {
                None
            } else {
                Some(session::read_weather(bytes(toml, len))?)
            };
            s.set_weather(scenario, seed.as_ref().copied(), shelter)
        })
    }
}

unsafe extern "C" fn get_weather(s: *mut DsSession, out: *mut DsWeather) -> i32 {
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, |s| put(out, s.weather()?)) }
}

unsafe extern "C" fn sample_wind(
    s: *mut DsSession,
    points: *const f64,
    count: u32,
    delay_s: f64,
    winds: *mut f64,
) -> i32 {
    let run = |s: &mut DsSession| {
        if count > DS_MAX_WIND_POINTS {
            return Err(Failure::Argument("Trop de points : 256 au plus"));
        }
        if points.is_null() || winds.is_null() {
            return Err(Failure::Argument("Points ou destination manquants"));
        }
        let n = count as usize;
        // SAFETY: non nul ; `count` points de 3 nombres selon le contrat.
        let points = unsafe { std::slice::from_raw_parts(points.cast::<[f64; 3]>(), n) };
        // Copié avant d'écrire : `points` et `winds` peuvent désigner le même tableau.
        let found = s.wind(points, delay_s)?;
        // SAFETY: `count` points modifiables selon le contrat.
        unsafe { winds.copy_from(found.as_ptr().cast(), 3 * n) };
        Ok(())
    };
    // SAFETY: contrat de l'API.
    unsafe { with(s, 0, run) }
}
