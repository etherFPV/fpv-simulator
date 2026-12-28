//! Thread qui interroge Betaflight par MSP : modes, blocages, attitude estimée, réglages.
use drone_bf_link::{ArmingBlocks, MspClient, Network, Required, SettingProblem, mode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::thread::{JoinHandle, sleep};
use std::time::Duration;
use triple_buffer::{Input, Output, triple_buffer};

/// Ce que Betaflight dit de lui-même.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FcReport {
    /// Augmente à chaque lecture ; 0 : aucune encore.
    pub seq: u64,
    pub armed: bool,
    pub angle_mode: bool,
    /// Un mode d'assistance est actif, Angle compris.
    pub assisted: bool,
    /// Ce qui empêche d'armer.
    pub blocks: ArmingBlocks,
    /// Écart à l'horizontale selon Betaflight, en radians.
    pub estimated_tilt: f64,
}

pub(crate) enum News {
    /// Réglages inadaptés, liste vide si tout est bon. Une fois par lancement de Betaflight.
    Settings(Vec<SettingProblem>),
    /// `throttle_limit_percent` et `angle_limit`, à afficher avec un record. `None` : pas lu.
    Limits([Option<String>; 2]),
    /// Betaflight calcule mais ne répond pas aux questions du jeu.
    Silent(String),
}

/// Essais de lecture des réglages, 300 ms chacun au plus, avant de prévenir.
const MAX_ATTEMPTS: u32 = 15;

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Betaflight figé ou absent : ne rien demander.
    suspended: AtomicBool,
    /// Change à chaque relance de Betaflight : ses réglages sont à recontrôler.
    launch: AtomicU32,
}

pub(crate) struct Watcher {
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn spawn(
        network: Network,
        port: u16,
        required: Required,
        on_news: impl FnMut(News) + Send + 'static,
    ) -> std::io::Result<(Self, Output<FcReport>)> {
        let (to, from) = triple_buffer(&FcReport::default());
        let control = Arc::new(Control::default());
        control.suspended.store(true, Relaxed);
        let shared = control.clone();
        let thread = std::thread::Builder::new()
            .name("drone-msp".into())
            .spawn(move || watch(&shared, &network, port, required, to, on_news))?;
        let watcher = Self {
            control,
            thread: Some(thread),
        };
        Ok((watcher, from))
    }

    pub fn suspend(&self, suspended: bool) {
        self.control.suspended.store(suspended, Relaxed);
    }

    pub fn relaunched(&self) {
        self.control.launch.fetch_add(1, Relaxed);
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.control.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn watch(
    control: &Control,
    network: &Network,
    port: u16,
    required: Required,
    mut to: Input<FcReport>,
    mut on_news: impl FnMut(News),
) {
    let mut client: Option<MspClient> = None;
    let mut report = FcReport::default();
    let mut checked = None;
    let (mut attempts, mut counted) = (0, 0);
    while !control.stop.load(Relaxed) {
        sleep(Duration::from_millis(20));
        if control.suspended.load(Relaxed) {
            continue;
        }
        let launch = control.launch.load(Relaxed);
        if launch != counted {
            (attempts, counted) = (0, launch);
        }
        let msp = match &mut client {
            Some(c) => c,
            None => match MspClient::connect_in(network, port, Duration::from_millis(300)) {
                Ok(c) => client.insert(c),
                Err(e) => {
                    count_failure(&mut attempts, &e.to_string(), &mut on_news);
                    continue;
                }
            },
        };
        if checked != Some(launch) {
            match required.problems(msp) {
                Ok(problems) => {
                    (checked, attempts) = (Some(launch), 0);
                    on_news(News::Settings(problems));
                    let limits = ["throttle_limit_percent", "angle_limit"];
                    on_news(News::Limits(limits.map(|name| msp.setting(name).ok())));
                }
                Err(e) => count_failure(&mut attempts, &e.to_string(), &mut on_news),
            }
            continue;
        }
        // Une erreur est normale autour d'une pause ou d'une relance : lecture suivante.
        let (Ok(status), Ok(attitude)) = (msp.status(), msp.attitude()) else {
            continue;
        };
        report = FcReport {
            seq: report.seq + 1,
            armed: status.armed(),
            angle_mode: status.active_modes.contains(&mode::ANGLE),
            assisted: status.assisted(),
            blocks: status.blocks,
            estimated_tilt: attitude.tilt_deg().to_radians(),
        };
        to.write(report);
    }
}

fn count_failure(attempts: &mut u32, why: &str, on_news: &mut impl FnMut(News)) {
    *attempts += 1;
    if *attempts == MAX_ATTEMPTS {
        on_news(News::Silent(why.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn a_silent_betaflight_is_told_once_and_never_while_suspended() {
        // Port libre, donc sans réponse.
        let free = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let (tell, told) = mpsc::channel();
        let required = Required {
            yaw_motors_reversed: false,
        };
        let (watcher, _) = Watcher::spawn(Network::Shared, port, required, move |n| {
            tell.send(n).unwrap()
        })
        .unwrap();
        let wait = Duration::from_millis(600);
        assert!(told.recv_timeout(wait).is_err());
        watcher.suspend(false);
        let news = told.recv_timeout(4 * wait);
        assert!(matches!(news, Ok(News::Silent(why)) if !why.is_empty()));
        assert!(told.recv_timeout(wait).is_err());
        // Relancé, il a droit au même nombre d'essais, puis au même avertissement.
        watcher.relaunched();
        let news = told.recv_timeout(4 * wait);
        assert!(matches!(news, Ok(News::Silent(_))));
    }
}
