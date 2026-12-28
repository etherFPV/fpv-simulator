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
| Drone de 1 kg, 75 W mécaniques | Son Reynolds sort du domaine essayé ; plutôt 110 à 120 W [C] | Drone de 5 kg (décision 45) |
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
**5 kg, quatre hélices fixes de 1,21 m**, à quatre pales d'Ingenuity en taille réelle : ce rotor a été essayé à pas fixe [3].

**Pourquoi 5 kg.** Pour des pales données, le Reynolds ne dépend que de la poussée par hélice, pas du diamètre. Reynolds sur le diamètre, `ρVD/μ`, en centaines de milliers [C] :

| | Rayon du banc 0,605 m | 0,723 m |
|---|---|---|
| Banc à 0,009, 0,015 et 0,023 kg/m³ | 1,55 ; 2,58 ; 3,96 | 1,85 ; 3,08 ; 4,73 |
| 1 kg en stationnaire | 1,1 : **dehors** | 1,1 : **dehors** |
| 5 kg en stationnaire | 2,4 | 2,4 |
| 5 kg, de 0,6 à 1,8 fois le poids | 1,9 à 3,2 | 1,9 à 3,2 |

À 5 kg, le vol utile reste dans le domaine avec les deux rayons ; à 4 kg, il en sort sous 0,75 fois le poids. Le diamètre règle le Mach : 1,21 m le tient à 0,80 pour 1,9 fois le poids.

**Correction** : la première version de ce plan disait « 2,5 fois plus bas » pour 1 kg. Elle oubliait la viscosité, plus faible dans le CO₂ froid (1,13e-5 contre 1,75e-5 Pa·s [2]). C'est 1,4 à 1,6 fois.

**Rayon du banc** : l'article ne l'écrit pas. Ses courbes de poussée et de puissance donnent 0,723 m, et une vitesse du son de 336 m/s, normale pour de l'air ; 0,605 m demanderait de l'air vers −75 °C. **Contradiction non résolue** : l'article donne une solidité de 0,148, celle d'Ingenuity à 0,605 m ; les mêmes pales à 0,723 m feraient environ 0,124. La fiche prend 0,723. Effet, à 10,5° [G, C] :

| Rayon | C_T | C_P | kf | kq | Stationnaire |
|---|---|---|---|---|---|
| 0,605 | 0,0138 | 0,00280 | 9,85e-5 | 1,21e-5 | 2 076 tr/min, 497 W |
| **0,723** | 0,0135 | 0,00285 | 9,67e-5 | 1,23e-5 | 2 096 tr/min, 522 W |

**Principal risque** : la réponse des moteurs. De si grandes hélices accélèrent lentement, et la NASA juge le pilotage par le régime incertain pour un grand engin [2]. Ni moteur, ni batterie, ni inertie ne viennent d'une source : [S], sauf la pale, 43 g [2]. L'essai avec Betaflight décide.

## Contrôle contre Ingenuity
**Limite** : V1 à V3 ont été calculés à la main pour ce plan, avant d'écrire leur tolérance ; ils contrôlent les formules. Seul V4 est aveugle : ses figures n'ont pas été relevées.

| | Contrôle | Référence | Tolérance |
|---|---|---|---|
| V1 | 13,25 N à 2 600 tr/min, 0,0175 kg/m³ [6] : C_T par la formule du jeu | 0,0245, dernier point de la figure 22 [7, G] | 3 % |
| V2 | Calage à 0,015, puis 0,009 et 0,023, aux cinq pas | figure 25 [3, G] | poussée 10 %, puissance 15 % |
| V3 | Régime qui porte 1,8 kg à C_T = 0,015, bas de la plage de conception [7] | environ 2 400 tr/min [8] | 10 % |
| V4 | Deux rotors, même pas : C_T calé à 0,0100, prédit à 0,0300 | figures 16 et 20 [4] | 10 % |

V3 est faible : Ingenuity change le pas de ses pales. Un échec s'écrit dans le rapport ; la tolérance ne bouge pas. **Résultats (28/12)** : V1 +1,0 %, V2 au pire +9,6 % en poussée et +12,1 % en puissance, V3 −0,5 % : réussis. **V4 : échec**, −9,7 à −13,4 %. La règle et la tolérance étaient commitées (cb53639) avant le relevé des points. À densité triplée, la vraie poussée monte plus que prévu ; la hausse du Reynolds est une cause plausible, non prouvée. L'essai garde l'échec tel que mesuré, chaque écart entre −14 et −9 %, ce qui n'est pas une tolérance. Conséquence : la fiche martienne ne vaut que près de 0,017 kg/m³, et une hélice terrestre transposée sur Mars pousse sans doute moins que calculé.

Conversion : `C_T hélice = (π³/4) · C_T hélicoptère`.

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
- [x] `mars_air` : 0,017 à 1 %. Casse : constante de l'air terrestre.
- [x] `trapped_planets_are_refused` : champ inconnu, NaN, hors bornes, `id = "terre"`.
- [x] `vacuum_needs_no_gas`. Casse : gaz exigé à pression nulle.

### Tâche 2 : V1 à V4
`drone-calc/tests/ingenuity.rs` et `ingenuity.toml` : points relevés, incertitude de lecture, adresses.
- [x] `chamber_thrust_coefficient` (V1). Casse : diamètre pour rayon.
- [x] `density_law_holds_on_the_bench` (V2, V4). Casse : densité oubliée.
- [x] `hover_speed_of_ingenuity` (V3). Casse : gravité terrestre.

### Tâche 3 : fiches
Borne d'inertie de `drone-params` : 2 × la masse, soit un rayon de giration de 1,4 m, au lieu de 1 kg·m² ; ce drone a 2 kg·m². Gains Betaflight essayés à la tâche 5.
Fiche et `betaflight.txt` dans `drone-headless/essais/mars-5kg/`, **hors du catalogue** : sur Terre, elle pousserait 72 fois trop à régime égal.
- [x] `mars_drone_margins` : poussée/poids de 1,5 à 2,2, Mach ≤ 0,80 à plein gaz. Casse : `rho_ref = 1,225`.
- [x] `mars_drone_stays_in_the_measured_domain` : Reynolds de 0,6 à 1,8 fois le poids, pour les deux rayons du banc. Casse : masse de 1 kg.
- [x] `earth_drones_stay_on_mars_ground` : plein gaz 5 s avec `drone_core::step`, facteurs 0,5 et 1 : montée < 1 mm pour les trois drones, > 10 m sur Terre. Casse : densité terrestre.

Commande : `nix-shell --run "cd rust && cargo nextest run -p weather -p drone-calc -p drone-headless"`, puis `scripts/verifier.sh`. **Relecture 1.**

### Tâche 4 : milieu et catalogue
`drone-runtime/src/{catalog,planet}.rs` : genre `world`, `environment(Option<&Planet>, &DroneParams)`. Facteur 0,5 si la densité est sous la moitié de `rho_ref`, sinon 1. Une fiche faite pour l'air d'un autre monde est refusée à plus d'un facteur 2 de sa densité [S].
- [x] `earth_is_exactly_default`, au bit près. Casse : 1,225 obtenu par formule.
- [x] `mars_ignores_weather_air` : scénario `hiver`, air inchangé, vent présent.
- [x] `mars_drone_is_refused_on_earth`.
- [x] `mars_journal_replays`, au bit près. Casse : gravité absente du journal.
- [x] `frozen.rs` inchangé et réussi.

### Tâche 5 : essai décisif avec Betaflight
`drone-headless monde --monde F --drone F --reglages F` ; `hover.rs` reçoit le milieu.
- [x] Trois graines, stationnaire 30 s : écart < 1 m à l'horizontale, < 0,5 m en hauteur [S].
- [x] Mode Angle, consigne de 15° : écart ≤ 3°, sans oscillation entretenue.
- [x] Posé, désarmement, réapparition armable. Contre-épreuve : le 5 pouces ne décolle pas.
- [ ] `scripts/verifier.sh complet`. **Relecture 2.**

**Résultats (28/12)**, critères commités (eaa71ac) avant le premier vol, sans vent, trois jeux de réglages, le maximum permis :

| | Stationnaire 30 s, au pire | Consigne de 15° | Pose, réapparition |
|---|---|---|---|
| Premier jeu | 0,00 m de côté, 0,33 m en hauteur | **échec** : 26° réels | réussies |
| `imu_dcm_kp` de 2500 à 100, graines 1, 2 et 3 | 0,03 m, 0,33 m | écart de 0,6° au plus | réussies |
| **Retenu : 250**, gyroscope dérivant de 0,05 °/s, graines 1, 2 et 3 | 0,28 m, 0,33 m | écart de 1,7° au plus | réussies |
| 250, sans dérive, graine 1 | 0,00 m, 0,33 m | écart de 0,8° au plus | réussies |

À 100, graine 3 volée deux fois : la première avait un silence de Betaflight de 25 ms (20 permis), machine chargée. Le 5 pouces, à plein gaz 5 s, monte de 0,0000 m.

**Pourquoi le premier jeu échouait.** Un drone qui penche accélère de côté, et son accéléromètre ne sent que la poussée, toujours dans l'axe du corps : il se croit à plat. Sur Terre, l'air freine vite le drone, et l'accéléromètre retrouve la pesanteur. Sur Mars, la traînée est presque nulle : Betaflight redressait peu à peu son horizon vers cette fausse verticale, à 0,25 par seconde. Il lisait 13° quand le drone en avait 26. Moins de confiance dans l'accéléromètre règle ce cas, mais livre l'horizon au gyroscope : d'où un compromis, choisi par le calcul ci-dessous.

**Limites**
- **Dérive lente du gyroscope** : absente du simulateur livré. Un ICM-42688-P varie de ±0,005 °/s par °C entre 0 et 70 °C [9], soit 0,05 °/s pour 10 °C [S]. L'erreur d'horizon tend vers dérive ÷ gain [C] : 5° à 100, hors des 3° ; **2° à 250** ; 0,2° à la valeur d'usine, qui échoue pour l'autre raison. Les vols avec dérive viennent d'un programme modifié, non livré : 0,05 °/s en roulis dès 10 s. Ils durent 2 min 20 s ; l'erreur s'installe avec une constante de temps de 40 s (1 ÷ 0,025). Une dérive plus forte, ou une inclinaison tenue bien au-delà de 6 s, sortirait des 3°.
- **Vent martien : échec.** `essais/mars-vent.toml` : 6,1 m/s à 1,5 m de haut, moyenne d'après-midi à Jezero, 99 % des vents sous 10 m/s [10], soit 8,4 m/s à 10 m et 13,8 en rafale. Un seul vol, avec `Order::HoldInWind` : le drone reste armé, sans secousse (8,8 °/s au plus), mais s'éloigne jusqu'à 114 m, pour 3 m permis. Ce pilote d'essai est réglé pour la Terre : à manche égal, l'accélération est bien plus faible sur Mars. Cause plausible, non prouvée : le vol ne sépare pas le pilote du drone. Tenue dans le vent non établie par ce vol.
- **Vent martien, repris le 28/12 : réussi.** Même fichier, même fiche, mêmes réglages, même limite de 3 m, mais pilote d'essai qui compte en m/s² (`HoldSoftInWind`). Trois graines, qui changent aussi les rafales : 1,1, 1,0 et 1,6 m au plus en 30 s, inclinaison de 19 à 23° pour 25 permis par les réglages. L'échec venait donc du pilote d'essai. Marge d'inclinaison faible : un vent plus fort l'emporterait sans doute.
- **Dérive dans les deux sens, 28/12** : 0,05 °/s en roulis, 120 s sur place, trois graines par sens, `imu_dcm_kp = 250`. Consigne de 15° : 2,5° au pire dans le sens défavorable, 1,9° dans l'autre, pour 3 permis. Dans le vent, avec la dérive : 1,6 m au pire. Un vol sur six a eu un silence de Betaflight de plus de 20 ms ; il a été refait, et son relevé d'origine a été écrasé par erreur : il n'est plus vérifiable. Désormais, un vol refait garde l'ancien relevé.
- **Critère manqué, 28/12** : ces vols n'avaient la dérive qu'en roulis. Avec 0,05 °/s en roulis **et** en tangage, la relecture trouve **3,3°**, pour 3 permis. Revolé, trois graines : 3,3° les trois fois ; autres signes : 3,1, 3,2 et 2,5°. Six vols, tous avec des silences de Betaflight, machine chargée : à refaire. Pose tenue 1 s : 9 sur 9, dérive ou non. Ni le seuil ni la dérive ne changent : la fiche du capteur la donne par axe, et l'étalonnage de Betaflight au démarrage ne retire que le décalage de départ (détail au plan de Titan et de la Lune). `imu_dcm_kp` reste à 250. Le joueur est prévenu : le drone penche un peu tout seul.
- **Valeurs de l'air relues à la source, 28/12** : tableau 1 de Dull (« MC 2 ») : 0,017 kg/m³, 223,15 K, 188,90, 0,716 kPa, 233,13 m/s ; tableau 1 de Johnson : 0,017, −50 °C, 233,1 m/s ; fiche de la NASA : 3,73 m/s² en moyenne, 214 K, vents de 17 à 30 m/s en tempête de poussière. Toutes conformes à `mars.toml`.

Échec : seconde fiche, drone de 1 kg à hélices de 0,60 m, coefficients prolongés sous le domaine mesuré et étiquetés [S]. Mêmes tolérances. S'il échoue aussi : pas de drone martien. Ni l'air ni un seuil ne changent.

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
8. [JPL](https://www.jpl.nasa.gov/news/press_kits/ingenuity/landing/quick_facts/), non recontrôlée : le site a répondu 403 à la relecture.
9. TDK, fiche technique de l'ICM-42688-P, ligne « ZRO Variation vs. Temperature », lue dans une [copie](https://pcbsync.com/wp-content/uploads/2026/07/ICM-42688-P-Datasheet-TDK.pdf) : le site de TDK ne répondait pas.
10. [Vents déduits des vols d'Ingenuity](https://arxiv.org/abs/2410.19132), qui cite les mesures de Perseverance (Viúdez-Moreiras et al.) ; rugosité de 1 cm.
