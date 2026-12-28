# Mondes, première étape : Mars

**But** : voler sur Mars avec un drone fait pour elle, sans tricher sur l'air, et montrer pourquoi un 5 pouces n'y décolle pas.
**Document** : conception « Mondes », approuvée le 27/12/2026. **Départ** : `main` à e58d0b1.
Étiquettes : [G] relevé à l'œil sur une figure ; [C] calculé à la main, à refaire par le code ; [S] supposé. Numéros : sources, à la fin.

## Ce qui sert tel quel
- `Environment` et `set_environment` acceptent déjà Mars ; l'accéléromètre est ramené à 1 g ; le journal contient tout le milieu.
- `rho_ref_kg_m3` par fiche ; air d'une météo ignoré hors de la Terre.
- `drone_calc::full_throttle` et `steady` prennent un `Air`.

## Contradictions
| Conception | Constat | Correction |
|---|---|---|
| 3,71 m/s² ; 210 K ; 240 m/s | NASA : 3,73 et 214 K [1]. À 210 K, le CO₂ donne 226 m/s [C] | Jeu cohérent de la NASA : 716 Pa, 223,15 K, 0,017 kg/m³, 233,1 m/s [2], avec 3,73 |
| Poussée réduite au-delà de Mach 0,7 | Pales ROAMX : aucune perte de Mach 0,74 à 0,80 [3] | `mach_curve` absente ; avertissement « hors du domaine mesuré » au-delà de 0,80 |
| L'air fin réduit la poussée, pas le couple | À pas fixe, de 0,023 à 0,009 kg/m³ : poussée −8 à −16 %, puissance +3 à +16 % [3, G] | kf et kq du drone martien donnés pour Mars ; facteur 0,5 [S] gardé pour les drones terrestres |
| 75 W mécaniques en stationnaire | 90 à 120 W avec les rendements mesurés [C] | Fiche refaite |
| Fiche faite par l'atelier | `drone-calc` impose l'air et la gravité terrestres | Fiche écrite à la main |
| Terre décrite par un fichier | Un calcul changerait des bits | `terre` : nom réservé, égal à `Environment::default()` |

`drone-hangar` n'existe pas (c'est `hangar-cli`) ; `drone-rules` n'est que sur `modes-chronometre`.

## Ce qui change sur Mars
| Effet | Publié | Dans le jeu |
|---|---|---|
| Reynolds bas | Ingenuity : 11 412 à 75 % du rayon [2]. Rendement maximal de ses pales : 0,510 à 0,023 kg/m³, 0,445 à 0,015 [3] | Compris dans kf et kq, pour une seule densité |
| Mach en bout de pale | Ingenuity : 0,72 au plus en stationnaire [4] | Affiché, avertissement |
| Refroidissement | Supposé nul par le constructeur ; moteurs à plus de 100 °C en fin de vol, durée limitée par leur chaleur [5] | Non simulé, écrit à l'écran |
| Traînée | Proportionnelle à la densité : 72 fois moins qu'ici | Déjà calculée ; freinages très longs |

**Restera « non calé »** : rotations, traînée, réponse des moteurs, souplesse des pales, vent, chaleur.

## Le drone martien
1 kg, quatre hélices fixes de 0,60 m, à quatre pales de la forme d'Ingenuity : ce rotor a été essayé à pas fixe [3]. À 10,5° [G] :

| Densité du banc | C_T | Rendement | Stationnaire [C] | Puissance [C] |
|---|---|---|---|---|
| 0,015 | 0,0139 | 0,42 | 3 760 tr/min, Mach 0,51 | 88 W |
| 0,009 | 0,0131 | 0,36 | 3 870 tr/min, Mach 0,52 | 101 W |
| **prolongé vers notre Reynolds** | 0,0117 [S] | 0,31 [S] | 4 100 tr/min, Mach 0,55 | 119 W |

La fiche prend la dernière ligne : kf ≈ 5,06e-6, kq ≈ 3,75e-7, `rho_ref = 0,017`.

**Principal risque de réalisme** : le Reynolds est environ 2,5 fois plus bas que le plus bas essayé. Il faudrait 4 à 6 kg pour rester dans le domaine mesuré [C]. Le rayon du banc n'est pas écrit ; déduit des courbes, il vaut 0,72 m et non 0,605.

Moteur, batterie, masses, inerties : [S]. kV choisi pour les marges de la tâche 3. La NASA juge le pilotage par le régime possible, mais incertain pour un grand engin [2] : l'essai avec Betaflight décide.

## Contrôle contre Ingenuity
**Limite** : V1 à V3 ont été calculés à la main pour ce plan, avant d'écrire leur tolérance ; ils contrôlent les formules. Seul V4 est aveugle : ses figures n'ont pas été relevées.

| | Contrôle | Référence | Tolérance |
|---|---|---|---|
| V1 | 13,25 N à 2 600 tr/min, 0,0175 kg/m³ [6] : C_T par la formule du jeu | 0,0245, dernier point de la figure 22 [7, G] | 3 % |
| V2 | Calage à 0,015, puis 0,009 et 0,023, aux cinq pas | figure 25 [3, G] | poussée 10 %, puissance 15 % |
| V3 | Régime qui porte 1,8 kg à C_T = 0,015, bas de la plage de conception [7] | environ 2 400 tr/min [8] | 10 % |
| V4 | Deux rotors, même pas : C_T calé à 0,0100, prédit à 0,0300 | figures 16 et 20 [4] | 10 % |

V3 est faible : Ingenuity change le pas de ses pales. Un échec s'écrit dans le rapport ; la tolérance ne bouge pas. Conversion : `C_T hélice = (π³/4) · C_T hélicoptère`.

## Drones terrestres sur Mars
Poussée/poids, plein gaz, batterie pleine, **sans** perte supposée [C] : 5 pouces 0,77, référence 0,80, petit caréné 0,33 ; moitié moins avec le facteur 0,5. Aucun ne décolle. Bouts d'hélice des 5 pouces : Mach 1,3 à 1,4, hors de tout domaine mesuré. À 0,022 kg/m³, borne haute de la NASA, la référence sans perte atteint 1,02 : le message donne la valeur calculée, jamais « impossible ».

## Lots
| Lot | `drone-cabi` ou `Plugins/` | Attend |
|---|---|---|
| **A. Calcul et données** (1 à 3) | non | rien : démarre tout de suite |
| **B. Vol sans image** (4 et 5) | non | fusion de `modes-chronometre` (mêmes fichiers) |
| **C. Jeu** (6) | **oui** | B réussi, place libre |

**Terre identique au bit près** : `PHYSICS_VERSION` et `FROZEN` inchangés, et `git diff --exit-code origin/main -- rust/crates/drone-core/src rust/crates/drone-power/src` ne montre rien.

Chaque essai est vu échouer en cassant la règle citée.

### Tâche 1 : la planète
`weather/src/planet.rs` : `Planet::from_toml`, format de la conception, densité `p/(R·T)`.
- [ ] `mars_air` : 0,017 à 1 %. Casse : constante de l'air terrestre.
- [ ] `trapped_planets_are_refused` : champ inconnu, NaN, hors bornes, `id = "terre"`.
- [ ] `vacuum_needs_no_gas`. Casse : gaz exigé à pression nulle.

### Tâche 2 : V1 à V4
`drone-calc/tests/ingenuity.rs` et `ingenuity.toml` : points relevés, incertitude de lecture, adresses.
- [ ] `chamber_thrust_coefficient` (V1). Casse : diamètre pour rayon.
- [ ] `density_law_holds_on_the_bench` (V2, V4). Casse : densité oubliée.
- [ ] `hover_speed_of_ingenuity` (V3). Casse : gravité terrestre.

### Tâche 3 : fiches
Fiche et `betaflight.txt` dans `drone-headless/essais/mars-1kg/`, **hors du catalogue** : sur Terre, elle pousserait 72 fois trop à régime égal.
- [ ] `mars_drone_margins` : poussée/poids de 1,5 à 2,2, Mach ≤ 0,80 à plein gaz. Casse : `rho_ref = 1,225`.
- [ ] `earth_drones_stay_on_mars_ground` : plein gaz 5 s avec `drone_core::step`, facteurs 0,5 et 1 : montée < 1 mm pour les trois drones, > 10 m sur Terre. Casse : densité terrestre.

Commande : `nix-shell --run "cd rust && cargo nextest run -p weather -p drone-calc -p drone-headless"`, puis `scripts/verifier.sh`. **Relecture 1.**

### Tâche 4 : milieu et catalogue
`drone-runtime/src/{catalog,planet}.rs` : genre `world`, `environment(Option<&Planet>, &DroneParams)`. Facteur 0,5 si la densité est sous la moitié de `rho_ref`, sinon 1.
- [ ] `earth_is_exactly_default`, au bit près. Casse : 1,225 obtenu par formule.
- [ ] `mars_ignores_weather_air` : scénario `hiver`, air inchangé, vent présent.
- [ ] `mars_drone_is_refused_on_earth`.
- [ ] `mars_journal_replays`, au bit près. Casse : gravité absente du journal.
- [ ] `frozen.rs` inchangé et réussi.

### Tâche 5 : essai décisif avec Betaflight
`drone-headless monde --monde F --drone F --reglages F` ; `hover.rs` reçoit le milieu.
- [ ] Trois graines, stationnaire 30 s : écart < 1 m à l'horizontale, < 0,5 m en hauteur [S].
- [ ] Mode Angle, consigne de 15° : écart ≤ 3°, sans oscillation entretenue.
- [ ] Posé, désarmement, réapparition armable. Contre-épreuve : le 5 pouces ne décolle pas.
- [ ] `scripts/verifier.sh complet`. **Relecture 2.**

Échec : hélices plus petites, puis drone plus lourd, puis abandon. Ni l'air ni un seuil ne changent.

### Tâche 6 : dans le jeu
`load_world` dans l'API C, numéro libre suivant ; choix du monde ; étiquettes « calculé » et « non calé » ; message de poussée tiré de `full_throttle`. Mars et son drone entrent alors au catalogue.
- [ ] `load_world_unknown_is_refused`, `load_world_while_armed_is_refused`, `no_world_keeps_the_same_flight`.
- [ ] Temps non classé tant que les records ne sont pas séparés par monde.
- [ ] Essai Unreal avec les deux drones. **Relecture 3.**

**Carte**, par la session des cartes : terrain ouvert d'environ 500 m, dunes et rochers bas, sol ocre, départ plat de 10 m, aucun portique serré. Relief inventé, dit comme tel.

## Fin de l'étape
V1 à V4 rapportés, réussis ou non ; tâche 5 réussie ; Terre au bit près ; valeurs étiquetées ; contrôle complet et GitHub réussis.

**Ensuite.** Titan : mêmes outils ; le 5 pouces y a trop de puissance, donc préréglage accepté par le pilote et essai de descente. Lune : démonstration de chute, aucune poussée.

## Sources
1. [NASA, Mars](https://nssdc.gsfc.nasa.gov/planetary/factsheet/marsfact.html) : 0,016 ± 0,006 kg/m³.
2. [NASA/TM-2020-220485](https://rotorcraft.arc.nasa.gov/Publications/files/MSH_WJohnson_TM2020rev.pdf), tableaux 1 et 3 ; pression : [Dull, 2022](https://ntrs.nasa.gov/api/citations/20210026235/downloads/1529_Dull_123021.pdf).
3. [Perez Perez, 2026](https://rotorcraft.arc.nasa.gov/Publications/files/PerezPerez_SciTech_2026.pdf), figures 24 et 25.
4. [Koning, essais et calculs](https://rotorcraft.arc.nasa.gov/Publications/files/Comparing_3D_and_2D_CFD_for_Mars.pdf).
5. [Aerospace America](https://aerospaceamerica.aiaa.org/departments/martian-aviator/), entretien avec AeroVironment.
6. [Koning, 2019](https://rotorcraft.arc.nasa.gov/Publications/files/koning_AIAA_2019.pdf).
7. [Koning, 2018](https://rotorcraft.arc.nasa.gov/Publications/files/Koning_Johnson_Grip_Improved_Mars_Helicopter.pdf), figure 22.
8. [JPL](https://www.jpl.nasa.gov/news/press_kits/ingenuity/landing/quick_facts/).
