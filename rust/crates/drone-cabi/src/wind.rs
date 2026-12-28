//! Météo choisie et son vent autour des obstacles, calculé à part : jusqu'à 1 s pour une grande
//! carte.
use crate::session::{Failure, build};
use dscol::Scene;
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};
use weather::{CELL_M, Setup, Weather, WindMap};

#[derive(Default)]
pub struct Wind {
    /// Tel que choisi, abri compris.
    asked: Option<Setup>,
    /// Même météo, sans les obstacles : sert en attendant, ou si la carte n'en a pas.
    open: Option<Arc<Weather>>,
    /// Celle du vol. `None` : aucune météo, ou calcul en cours.
    made: Option<Arc<Weather>>,
    /// Calculs lancés ; seul le dernier peut encore servir.
    threads: Vec<JoinHandle<Option<Weather>>>,
}

impl Wind {
    /// Refusée : la précédente reste.
    pub fn ask(&mut self, setup: Option<Setup>, scene: Option<&Arc<Scene>>) -> Result<(), Failure> {
        let open = setup.clone().map(build).transpose()?;
        let blown = setup.as_ref().filter(|s| s.scenario.wind_mps > 0.0);
        self.threads.retain(|t| !t.is_finished());
        self.made = match (blown.cloned(), scene.cloned()) {
            (Some(setup), Some(scene)) => {
                let thread = Builder::new()
                    .name("vent".into())
                    .spawn(move || around(setup, &scene))
                    .map_err(|e| Failure::Failed(e.to_string()))?;
                self.threads.push(thread);
                None
            }
            _ => open.clone(),
        };
        (self.asked, self.open) = (setup, open);
        Ok(())
    }

    /// Une autre carte : même choix, autre vent.
    pub fn moved(&mut self, ground_z_m: f64, scene: Option<&Arc<Scene>>) -> Result<(), Failure> {
        let asked = self.asked.clone();
        self.ask(asked.map(|s| Setup { ground_z_m, ..s }), scene)
    }

    pub fn is_pending(&self) -> bool {
        self.asked.is_some() && self.made.is_none()
    }

    /// Celle du vol ou, en attendant, la même sans obstacles.
    pub fn shown(&self) -> Option<&Arc<Weather>> {
        self.made.as_ref().or(self.open.as_ref())
    }

    /// La météo dont le calcul vient de finir.
    pub fn poll(&mut self) -> Option<Arc<Weather>> {
        let last = self.threads.last().is_some_and(JoinHandle::is_finished);
        if last && self.is_pending() {
            return self.wait();
        }
        None
    }

    /// Attend la fin du calcul en cours.
    pub fn wait(&mut self) -> Option<Arc<Weather>> {
        if self.is_pending() {
            let blown = self.threads.pop().and_then(|t| t.join().ok()).flatten();
            self.made = blown.map(Arc::new).or(self.open.clone());
        }
        self.made.clone()
    }
}

impl Drop for Wind {
    fn drop(&mut self) {
        // La bibliothèque peut être déchargée ensuite : aucun thread ne doit rester.
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// `None` : rien ne gêne le vent, ou carte trop grande.
fn around(setup: Setup, scene: &Scene) -> Option<Weather> {
    let map = WindMap::new(scene, &setup.scenario, setup.ground_z_m, CELL_M);
    let map = map.ok().flatten()?;
    let made = Weather::new(sheltered_by_map(setup)).ok()?;
    Some(made.with_map(Arc::new(map)))
}

/// Les murs de la carte abritent déjà : un abri en plus compterait deux fois.
pub fn sheltered_by_map(setup: Setup) -> Setup {
    Setup {
        shelter: 0.0,
        ..setup
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Sender, channel};
    use weather::Scenario;

    fn setup(seed: u64) -> Setup {
        let text = include_str!("../../../../extensions/etherfpv.base/data/weather/venteux.toml");
        Setup {
            scenario: Scenario::from_toml(text).unwrap(),
            seed,
            shelter: 0.0,
            ground_z_m: 0.0,
        }
    }

    /// Calcul qui finit quand on le décide.
    fn slow(wind: &mut Wind, seed: u64) -> Sender<()> {
        let (end, ended) = channel();
        wind.threads.push(std::thread::spawn(move || {
            let _ = ended.recv();
            Weather::new(setup(seed)).ok()
        }));
        end
    }

    /// Deux demandes : dans quelque ordre que les calculs finissent, la dernière gagne.
    #[test]
    fn only_the_last_computation_is_used() {
        for old_first in [true, false] {
            let mut wind = Wind::default();
            wind.asked = Some(setup(2));
            let (old, last) = (slow(&mut wind, 1), slow(&mut wind, 2));
            if old_first {
                old.send(()).unwrap();
                while !wind.threads[0].is_finished() {
                    std::thread::yield_now();
                }
                assert!(wind.poll().is_none(), "l'ancien calcul ne sert plus");
            }
            drop(last);
            while !wind.threads.last().unwrap().is_finished() {
                std::thread::yield_now();
            }
            assert_eq!(wind.poll().unwrap().setup().seed, 2);
            // Le vent choisi ne change plus quand l'ancien calcul finit.
            drop(old);
            assert!(wind.poll().is_none());
            assert_eq!(wind.wait().unwrap().setup().seed, 2);
        }
    }

    /// Demandes en rafale, sans attendre : la dernière gagne, et aucun thread ne reste.
    #[test]
    fn a_burst_of_requests_keeps_the_last() {
        let scene = Arc::new(Scene::default());
        let mut wind = Wind::default();
        for seed in 0..30 {
            assert!(wind.ask(Some(setup(seed)), Some(&scene)).is_ok());
        }
        assert_eq!(wind.wait().unwrap().setup().seed, 29);
        // Un calcul encore long au moment de fermer.
        let held = scene.clone();
        wind.threads.push(std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            drop(held);
            None
        }));
        drop(wind);
        assert_eq!(
            Arc::strong_count(&scene),
            1,
            "un calcul tient encore le décor"
        );
    }
}
