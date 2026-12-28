# Mondes, suite : Titan et Lune

**But** : voler sur Titan avec le 5 pouces, sans qu'il refuse de redescendre ; montrer sur la Lune qu'une hélice sans air ne pousse rien.
**Document** : conception « Mondes », approuvée le 27/12/2026, sections 3 à 5, 8, 11 et 12 (étape 5).
**Départ** : `groupe-2` (273bc4e), **après fusion de `mondes-mars-vol`** : `drone-headless monde`, `drone-runtime/src/planet.rs` et `hover.rs` avec milieu n'existent que là.
Étiquettes : [C] calculé pour ce plan, à refaire par le code ; [S] supposé. Numéros : sources, à la fin.

## Ce qui sert tel quel
- `Planet::from_toml` : ses bornes admettent les deux mondes ; pression nulle déjà prévue.
- `environment` : le 5 pouces garde un facteur 1 sur Titan ; le drone martien y est refusé, et sur la Lune aussi.
- `monde --partie sol` : armé, plein gaz 5 s, rien ne monte. C'est l'essai de la Lune.
- L'accéléromètre est ramené à 1 g dans chaque monde.

## Contradictions
| Conception ou code | Constat | Correction |
|---|---|---|
| Titan : 1,35 m/s² | 1,35 [1, 2] ; 1,32 dans un article plus récent [3] | 1,35 gardé ; l'écart, 2 %, ne change aucun critère |
| `wind_max_mps` borne le vent du monde | Lu et contrôlé, mais **jamais appliqué** : un scénario terrestre soufflerait à pleine force sur Titan, et aussi sur la Lune | Tâche 2 |
| Préréglage : `motor_idle`, `throttle_limit_*` | `hover.rs` a le ralenti de 5,5 % écrit en dur et ignore la limite de gaz : le pilote d'essai partirait d'un mauvais stationnaire | Tâche 3 |
| Une fiche ne vaut qu'à un facteur 2 de sa densité (`REACH`) | Titan est à 4,4 fois, et le 5 pouces y est accepté : la conception le veut | Accepté, avec l'étiquette « calculé, hors du domaine essayé » |
| Aucun réglage d'attitude prévu pour Titan | À la valeur d'usine, écart calculé de 6,7° pour 3 permis | `imu_dcm_kp` ajouté au préréglage, avec l'accord du pilote |

## Titan

**Air** : 1,47 bar, 94 K, 5,4 kg/m³, 195 m/s, 1,35 m/s² [1, 2]. `gas_constant = 290`, valeur effective de la conception : 147 000 / (290 × 94) = 5,39 kg/m³.

**Le 5 pouces** (0,70 kg, 6S, batterie pleine) [C] :

| | Terre | Titan |
|---|---|---|
| Stationnaire | 10 150 tr/min, commande 25 % | 1 790 tr/min, commande **5,0 %** |
| Puissance mécanique | 84 W | 2,1 W |
| Poussée/poids au ralenti d'usine, 5,5 % | 0,05 | **1,2 : il monte** |
| Au ralenti de 3 % | 0,01 | 0,29 |
| À 25 % de commande | 1,0 | 19 |
| Chute à plat, hélices arrêtées | 21 m/s | 3,7 m/s |
| Vitesse atteinte à 15° d'inclinaison | 6,3 m/s | 1,1 m/s |

**Drone adapté** : celui de la conception, soit le 5 pouces avec un **préréglage** accepté par le pilote : `motor_idle = 300`, `throttle_limit_type = SCALE`, `throttle_limit_percent = 25` (le minimum de Betaflight), et `imu_dcm_kp = 350` (500 au départ, refusé en vol : tâche 4). Pas de nouvelle fiche.

**Principal risque : la marge basse des moteurs.** En stationnaire, Betaflight ne peut les baisser que de 5,0 à 3,0 %. Le stationnaire tombe à 13 % du manche des gaz.

### Ce qui change pour Betaflight
- **Gain de rotation** : près du stationnaire, la poussée répond 0,78 fois comme sur Terre [C] ; à régime égal, 4,4 fois plus. Gains d'usine d'abord ; risque d'oscillation à fort régime, pas en stationnaire.
- **Attitude, leçon de Mars.** L'air de Titan freine le drone, mais presque aussi lentement que sur Terre : 3,1 s contre 2,4 s [C]. L'accéléromètre trompe donc encore Betaflight pendant l'accélération.
- **Rejet de l'accéléromètre** : Betaflight l'ignore hors de 0,9 à 1,1 g. Ramené à Titan, cela fait ±0,135 m/s² : la moindre montée le coupe, et l'horizon suit alors le gyroscope seul.
- **Saturation** : la plage de 16 g vaut ici 2,2 g terrestres ; un choc ou un plein gaz la dépasse.

Écart d'horizon calculé pour une consigne de 15°, au pire entre 3 et 6 s, puis erreur durable avec un gyroscope dérivant de 0,05 °/s [C] :

| `imu_dcm_kp` | Sans dérive | Avec dérive | Durable |
|---|---|---|---|
| 2500 (usine) | **6,7°** | 6,8° | 0,2° |
| 1000 | 3,2° | 3,5° | 0,5° |
| 500, premier jeu, refusé en vol | 1,8° | 2,1° | 1,1° |
| 250 (Mars) | 0,9° | 1,2° | 1,9° |

Ce calcul simple, avec la coupure à 1,1 g, redonne à peu près Mars : 9,6° d'écart à la valeur d'usine pour 11 volés. Il ne remplace pas le vol. Il donne aussi 5,5° **sur Terre** à la valeur d'usine.

**Est-ce notre accéléromètre ?** Non, d'après 20 vols réels de calage (données TII, CC BY 4.0 [7]) relus le 28/12 par une copie du calcul de Betaflight, coupure comprise. Quatre vols de course, `13p`, `14p`, `17p` et `18p`, sont à part : 4 à 6 % de mesures gardées, l'horizon y suit le gyroscope. Un vol, `08a`, est douteux : le drone n'y est jamais immobile avant l'envol.
- Avec le **vrai** accéléromètre, l'horizon calculé s'écarte de la capture optique de 2,6 à 6,5° (moyenne quadratique ; 22° pour `08a`).
- En le remplaçant par celui de notre modèle, l'horizon ne change que de 0,1 à 1,3°.
- Même effet publié ailleurs : un quadrirotor réel dont l'accéléromètre suit la vitesse, pas l'inclinaison, avec un freinage de 0,25 par seconde [8]. Notre modèle donne 0,24 à 0,29 sur ces vols, le vrai drone 0,24 à 0,44.

Lecture exploratoire, sans critère écrit avant. Elle porte sur le calcul d'horizon, pas sur les 5,5° eux-mêmes, qu'aucune source ne donne.

### Vent
Publié : modèles globaux, 1 à 2 m/s au plus [1] ; modèle régional, le plus souvent sous 0,25 m/s, 1 m/s sur les pentes, rugosité de 0,5 cm au site de Huygens [4] ; environ 2 m/s par moments à 1 m du sol près du cratère Selk [5].

L'air dense rend ces petits vents forts pour le drone. Inclinaison pour tenir la place [C] : 13° à 1 m/s, 28° à 2, 42° à 3, 60° (limite d'usine) vers 5. `wind_max_mps = 3` [S], arrondi au-dessus du publié.

Scénario d'essai `titan-vent.toml` : 2,0 m/s à 10 m, rafales à 3,0, rugosité de 0,005 m. Forme et rythme des rafales, turbulence : [S], modèle terrestre.

### Restera « non calé »
Tout le vol. En particulier : poussée à cette densité (sur Mars, le contrôle V4 à densité triplée manquait 10 à 13 % de poussée), Reynolds 2,3 fois plus haut que sur Terre [C], traînée, rotations. **Non simulés, écrits à l'écran** : froid sur les moteurs et la batterie (supposée chauffée) ; anneau tourbillonnaire en descente, à craindre vers 1 à 2 m/s (vitesse induite de 1,3 m/s [C]), que l'équipe de Dragonfly prend en compte dans le dessin de ses pales [3].

## Lune
1,62 m/s² ; pression de 3 × 10⁻¹⁵ bar [6], prise égale à zéro comme le veut la conception. Poussée, couple d'air et traînée nuls. **Aucun drone lunaire, aucun moteur-fusée, aucun parcours.** Monde de démonstration : le drone tombe, ou reste au sol moteurs lancés. Message : « Pas d'air : aucune hélice ne peut pousser. »

## Lots
| Lot | `drone-cabi` ou `Plugins/` | Attend |
|---|---|---|
| **A. Données et calcul** (1 à 3) | non | fusion de `mondes-mars-vol` |
| **B. Vols sans image** (4 et 5) | non | A ; machine libre |
| **C. Jeu** (6) | **oui** | B réussi ; tâche 6 de Mars (`load_world`, choix du monde, étiquettes) ; place libre |

La Lune n'attend pas Titan : tâche 1, puis tâche 6.

**Terre identique au bit près** : `PHYSICS_VERSION` et `frozen.rs` inchangés ; `git diff --exit-code <départ> -- rust/crates/drone-core/src rust/crates/drone-power/src` ne montre rien.

Chaque essai est vu échouer en cassant la règle citée.

### Tâche 1 : les deux mondes
Créer `drone-headless/essais/{titan,lune}.toml` ; essais dans `weather/tests/planet.rs`, `drone-runtime/tests/planet.rs` et `drone-runtime/tests/titan_lune.rs` (nouveau).
- [x] `titan_air` : 5,4 kg/m³ à 1 %. Casse : constante de l'azote pur, 297.
- [x] `free_fall_on_each_world` : hélices arrêtées, densité mise à zéro, ½·g·t² à 10⁻⁹ m sur 1 s, pour Titan et la Lune. Casse : gravité terrestre.
- [x] `moon_gives_no_thrust` : plein gaz 5 s, tous les états finis, poussée exactement nulle, montée < 1 mm. Casse : densité de 0,017.
- [x] `moon_keeps_angular_momentum` : lâché en l'air, moteurs à des commandes différentes ; moment cinétique total constant à 10⁻⁹ près, en relatif au plus grand moment d'un rotor. Casse : densité de Titan.
- [x] `titan_five_inch_table` : le tableau du 5 pouces ci-dessus, à 3 %. Un écart corrige le plan, pas l'essai. Casse : densité oubliée. **Résultat** : 2,4 % d'écart au pire, sur la vitesse à 15°. Non essayés : la chute à plat, et le ralenti de 3 % sur Terre.
- [x] `mars_drone_is_refused_elsewhere` : Titan et Lune. Casse : `REACH` à 1000 (Titan).
- [x] `titan_journal_replays`, au bit près. Casse : densité absente du journal.

### Tâche 2 : le vent du monde
Le vent moyen et les rafales du scénario, hors turbulence, sont **refusés** au-dessus de `wind_max_mps`, avec un message, au chargement : `Planet::check_wind`, dans `weather/src/planet.rs`, appelé par `drone-headless/src/main.rs`. Dans l'API C, le choix de la météo ne connaît encore aucun monde : l'appel attend `load_world`, au lot jeu (tâche 6). Refuser plutôt que réduire en secret. La Terre n'a pas de borne nouvelle.
- [x] `titan_refuses_a_stronger_wind` : `titan-vent` accepté, rafale de 0,1 m/s de plus refusée. Casse : vent moyen seul comparé.
- [x] `moon_accepts_only_calm`. Casse : borne ignorée.
- [x] `mars_accepts_every_weather` : la plus forte du catalogue a 13 m/s de rafale. Casse : borne de Mars à 3 m/s.
- [x] Appel au chargement dans `main.rs`, essayé avec `venteux` sur Titan ; sur Terre, aucun appel.

Contrôle : `nix-shell --run "cd rust && cargo nextest run -p weather -p drone-calc -p drone-runtime -p drone-headless"`.

### Tâche 3 : préréglage et pilote d'essai
- `drone-headless/essais/titan-5inch/betaflight.txt` : réglages du 5 pouces plus les quatre lignes du préréglage.
- `hover.rs` : `command` et `hover` lisent `motor_idle`, `throttle_limit_type` et `throttle_limit_percent` dans les réglages ; absents, valeurs d'usine.
- `pilot.rs` : `Order::HoldSoftInWind`. Comme `HoldSoft`, qui connaît déjà la gravité, avec en plus une accélération apprise contre le vent, en m/s², bornée à `g·tan(0,8 × angle_limit)`. `HoldInWind`, réglé pour la Terre, ne change pas.
- [x] `idle_and_limit_are_read` : manche de stationnaire à 12,8 % ± 1 point avec le préréglage. Casse : ralenti de 5,5 % en dur.
- [x] `earth_hover_is_unchanged` : mêmes nombres qu'avant ce changement (27d2d5e), à 10⁻¹² près, pour les trois drones du catalogue. Pas au bit près : une autre machine peut arrondir autrement. Casse : ralenti d'usine à 3 %.
- [x] `factory_idle_climbs_on_titan` : gaz en bas, batterie pleine, 5,5 % : monte ; 3 % : descend entre 2 et 4 m/s après 10 s [S, calculé : 3,1]. Casse : les deux ralentis échangés.
- [x] `thrust_error_keeps_the_descent` : même résultat à 3 % avec kf à ±15 % [S]. **Résultat** : 3,15 et 2,91 m/s. Casse : ralenti de 5,5 %.
- [x] `soft_pilot_holds_in_wind` : noyau seul, attitude parfaite, vent régulier de 1,8 m/s sur Titan : moins de 0,5 m d'écart après 60 s. Casse : accélération apprise mise à zéro.

`scripts/verifier.sh`. **Relecture 1.**

### Tâche 4 : critères, puis vols sur Titan
**Critères, écrits ici avant tout vol.** Ils entrent dans `drone-headless/src/monde.rs`, dans un commit à part, avant le premier vol.

| Essai | Critère |
|---|---|
| Stationnaire de 30 s sans vent, graines 1, 2 et 3 | < 1 m de côté, < 0,5 m en hauteur [S] |
| Consigne de 15°, à droite puis en avant, de 3 à 6 s | écart ≤ 3°, oscillation ≤ 1° crête à crête [S] |
| **Même consigne, gyroscope dérivant de 0,05 °/s dès le décollage, après 2 min de vol**, graines 1, 2 et 3 | écart ≤ 3°. Condition de la décision 54 : sinon, `imu_dcm_kp = 500` n'est pas gardé |
| Descente gaz en bas, de 20 m à 5 m, mode Angle | entre 2 et 4 m/s à la fin, inclinaison ≤ 10° [S] |
| Pose, désarmement, réapparition | posé, incliné de moins de 5°, réarmable en 5 s |
| `titan-vent.toml`, 60 s à 5 m, graines 1, 2 et 3 | armé, ≤ 3 m d'écart, comme sur Mars |
| Contre-épreuve : ralenti d'usine, batterie pleine, gaz en bas à 5 m | ne redescend pas en 10 s |
| Contre-épreuve : `imu_dcm_kp` d'usine | écart à 15° au-delà de 3° ; sinon le calcul ci-dessus est faux, et la ligne sort du préréglage |

- [x] Commit des critères, puis vols : `drone-headless monde --monde titan.toml --drone 5inch-6s/physics.toml --reglages titan-5inch/betaflight.txt`, puis `--partie descente` et `--partie ralenti`, nouvelles ; le vent par `meteo --monde … --meteo titan-vent.toml --secondes 60`.
- [x] Dérive : programme modifié, non livré, comme pour Mars : 0,05 °/s en roulis, et 120 s sur place avant la consigne.
- [x] Vent essayé **dès le premier jeu de réglages**, pas à la fin.
- [x] Trois jeux de réglages au plus. Tous les vols sont rapportés, réussis ou non.
- [x] Un vol dont Betaflight reste muet plus de 20 ms se refait, cela s'écrit, et le relevé d'origine est gardé.

Si le vent échoue mais que `soft_pilot_holds_in_wind` réussit, la cause est du côté de Betaflight ou du drone, pas du pilote : c'est ce que l'essai de Mars n'avait pas pu séparer.

**Échec après trois jeux** : même drone avec une batterie 2S [S], seconde fiche hors du catalogue. Commande de stationnaire vers 15 %, poussée/poids d'environ 19 [C]. Mêmes critères. Second échec : Titan reste un monde sans drone conseillé. Ni l'air ni un seuil ne changent.

- [x] **Terre**, 5 pouces, réglages d'usine, même consigne de 15° sans vent. Prévu : 5,5° au pire entre 3 et 6 s, entre 4 et 7° accepté [S]. Contre-épreuve : même vol avec un accéléromètre qui donne la vraie verticale, écart ≤ 1°. Si la contre-épreuve garde l'écart, la cause n'est pas l'accélération du drone.

**Résultat Terre (28/12), trois graines par cas, vrai Betaflight** : écart de **5,9°** à droite comme en avant, prévu 5,5, dans les 4 à 7 permis, les trois fois. Betaflight croit tenir 15,2° ; le drone est encore à 20° entre 4 et 6 s. Avec la vraie verticale (programme modifié, non livré) : 0,1 et 0,2°, les trois fois. Cet essai change trois choses à la fois : il donne la vraie verticale, il enlève le bruit de l'accéléromètre, et la mesure valant toujours 1 g, Betaflight ne la rejette jamais (il le fait hors de 0,9 à 1,1 g). La part de chacune n'est pas séparée. **La cause probable est donc l'accélération du drone, que l'accéléromètre ne peut pas distinguer d'une inclinaison**, et non un défaut du simulateur. Rien à corriger dans le jeu. Reste non prouvé : la valeur de 5,9° sur un vrai 5 pouces.

En chemin, l'essai a montré un défaut du pilote d'essai : sa correction de hauteur, en gaz bruts, faisait osciller le 5 pouces à 10 m/s. Elle est maintenant en m/s², et ne s'accumule qu'à moins de 1 m du but.

**Résultats Titan (28/12)**, essais commités (ddf7c76) avant le premier vol, vrai Betaflight, graines 1, 2 et 3 sauf mention :

| | Premier jeu, 500 | Deuxième jeu, **350, retenu** |
|---|---|---|
| Stationnaire de 30 s (120 s à 350) | réussi : 0,00 m de côté, 0,35 m en hauteur | réussi |
| 15° sans dérive | réussi : 2,1° | réussi : 1,6° |
| 15° avec dérive de +0,05 °/s | réussi : 2,3° | réussi : 2,0° |
| 15° avec dérive de **−0,05 °/s** | **échec** : 3,0, 3,0 et 3,1° | réussi en roulis seul : 2,9° ; **manqué sur deux axes : 4,2°** |
| Descente gaz en bas | réussi : 3,0 m/s, droit | réussi : 3,0 m/s, droit |
| Pose, réapparition | ancien critère, trop faible | **manqué** : `t350-3`, puis 2 vols sur 4 à la relecture ; voir plus bas |
| Vent, 60 s, sans dérive | réussi : 1,2 m, 52° d'inclinaison | réussi : 1,2 m, 52° |
| Vent, 60 s, dérive dans chaque sens | non volé | réussi : 1,2 m, 52° |

Chaque nombre est le pire des trois graines et des deux directions.

- **500 n'est pas gardé** : la condition de la décision 54 n'est pas tenue. Le premier signe essayé aidait la consigne à droite (1,1°) et cachait l'échec ; la consigne est jugée dans le pire des deux signes.
- Contre-épreuves (un vol chacune) : ralenti d'usine, monté de 8,5 à 16,5 m gaz en bas ; `imu_dcm_kp` d'usine, 7,6° d'écart pour 6,7 calculés.
- Le premier essai de descente est parti de 7,2 m au lieu de 20 : l'attente était trop courte. Essai corrigé et revolé, critère inchangé.
- **Marge faible à 350** : 0,1°. Le calcul met le minimum du pire cas entre 350 et 400 : aucune autre valeur ne ferait nettement mieux [C]. Une dérive plus forte que 0,05 °/s sortirait des 3°.
- **Portée des trois graines** : par temps calme, la graine ne change que le bruit des capteurs, et les trois vols se ressemblent à 0,1° près. Ils prouvent que le résultat se répète, pas qu'il tient pour un autre drone ou une autre dérive. Dans le vent, elle change aussi les rafales.
- **Mars** à 250, dérive dans les deux sens : voir son plan.

**Suite de la relecture (28/12), écrite avant de revoler**

- **Pire cas non cherché** : la dérive n'était essayée qu'en roulis. En roulis **et** en tangage, la relecture trouve 4,2° sur Titan et 3,3° sur Mars, pour 3 permis.
- **0,05 °/s par axe reste la valeur retenue.** La fiche du capteur, relue, donne deux lignes : décalage au repos ±0,5 °/s à 25 °C, et variation de ±0,005 °/s par °C (de 0 à 70 °C, « validation ou caractérisation, non essayé en production »). Betaflight retire la première au démarrage : moyenne sur 1,25 s, refaite au premier armement seulement si `gyro_cal_on_first_arm` est actif, ce qui n'est pas le cas d'usine. Il reste la seconde, par axe, donc sur les deux axes à la fois au pire. Le bruit de cette moyenne est négligeable : 0,002 °/s [C]. Les 10 °C entre le démarrage et le vol restent [S] : aucune source trouvée ne donne l'échauffement. Les vols TII ne tranchent pas : un seul y laisse le drone immobile assez longtemps, 5 s.
- **Pose : la réussite était de la chance.** Au toucher, à 0,4 m/s, le choc secoue le gyroscope ; Betaflight répond en poussant deux moteurs à 577 rad/s, contre 188 en stationnaire, soit 9 fois la poussée. Le drone rebondit, jusqu'à 45 cm, pendant 17 s au moins. L'essai jugeait une seule lecture : lente et basse, elle tombe parfois en haut d'un petit rebond. `t350-3` avait échoué ainsi et n'avait pas été écrit.
- **Critère durci** : posé veut dire immobile au sol pendant 1 s [S], moteurs armés. Les poses « réussies » ci-dessus ne comptent plus.
- **Troisième et dernier jeu de réglages** : `mixer_type = EZLANDING`, fait par Betaflight pour ces rebonds : manches au centre et gaz bas, il borne la correction des moteurs à `ez_landing_limit`. Les 15 % d'usine sont trop pour Titan. Au-dessus du ralenti de 3 %, deux moteurs à 3 + 2L et deux à 3, pour 5,0 % en stationnaire : 1,2 fois le poids à L = 2 %, **0,7 à L = 1 %**, qui ne peut donc pas décoller [C]. Retenu : 1. Risque : moins de force pour rester droit en descente, gaz en bas. Tous les essais sont refaits ; aucun autre critère ne change.
- **Premiers vols courts, critère durci** (5 s sur place, sans dérive) : ancien jeu 0 pose sur 2, nouveau jeu 1 sur 2. Les rebonds passent de 45 à quelques centimètres, sans cesser : le pilote d'essai corrigeait encore aux manches et aux gaz une fois au sol, ce qui lève la borne. **Il fait maintenant le geste d'un pilote** : au toucher, gaz en bas et manches au centre. Vols courts : ancien jeu 2 sur 3 (rebonds de 2 cm au moins), nouveau jeu 3 sur 3, immobile en 0,3 s. Il faut donc les deux ; la phrase du joueur le dit.
- **Résultats du troisième jeu (28/12)**, 120 s sur place pour les vols avec dérive :

| Essai | Résultat | Vols sans silence |
|---|---|---|
| 15° sans dérive | réussi : 1,6° | 3 |
| 15°, dérive sur deux axes, les quatre signes | **critère manqué : 4,2°** (−,−) ; 3,2° (−,+) et (+,−) ; 1,4° (+,+) | 6 |
| Pose tenue 1 s, puis réapparition | réussi, 9 sur 9, en 14,1 à 14,5 s | 9 |
| Descente gaz en bas | réussi : 3,0 m/s, droit | 3 |
| Vent, 60 s | réussi : 1,2 m, 52° | 3 |
| Vent, 60 s, dérive (−,−) | réussi : 1,0 m | 1 |

- **Vols refaits** : 20 vols sur 27, Mars et Terre compris, avaient un silence de Betaflight de plus de 20 ms, machine très chargée. Tous refaits sans silence ; relevés d'origine gardés. Mêmes résultats à 0,1° près.
- **Terre, avant et après** : rien ne change. Un vol de 55 s enregistré par le programme de `main` (d255270) se rejoue à l'identique avec celui-ci ; un vol avec la pose, enregistré par celui-ci, se rejoue à l'identique avec celui de `main`. Le rejeu reprend les ordres des moteurs : il prouve la physique. Pour les réglages, la preuve est le fichier : `EZLANDING` n'est que dans celui de Titan, celui de la Terre n'a pas changé.
- `imu_dcm_kp` reste à 350 : sans dérive, 1000 donne déjà 3,2° [C] ; aucune valeur ne tiendrait 3° avec la dérive sur deux axes.

### Tâche 5 : vol sur la Lune et retour sur Mars
- [x] `monde --monde lune.toml --partie sol` : armé, plus de 1 000 rad/s, monté de moins de 1 cm (critère existant). Réussi : 4 908 rad/s, monté de 0,0000 m.
- [x] Mars, vent : `mars-vent.toml` revolé une fois par graine 1, 2 et 3 avec `HoldSoftInWind`, critère de 3 m inchangé. **Réussi (28/12)** : 1,1, 1,0 et 1,6 m au plus en 30 s, armé, 19 à 23° d'inclinaison. Résultat ajouté au plan de Mars, réussi ou non ; aucun réglage du drone martien ici.
- [ ] `scripts/verifier.sh complet`. **Relecture 2.**

### Tâche 6 : dans le jeu (`Plugins/`)
Après la tâche 6 de Mars. Titan et Lune entrent au catalogue (`extensions/etherfpv.base/data/worlds/`).
- [ ] Préréglage proposé avant le vol, jamais appliqué sans accord ; refusé, le jeu prévient que le drone ne redescendra pas batterie pleine. `drone-bf-link/src/tuning.rs` ne connaît ni `motor_idle` ni `imu_dcm_kp` : les y ajouter, et rendre les valeurs du pilote en quittant Titan. Essai : `titan_preset_is_undone`.
- [ ] Lune : départ à 10 m du sol, chute de 3,5 s, arrivée à 5,7 m/s [C], message, puis essai libre au sol. Aucun parcours proposé.
- [ ] `check_wind` appelé au choix de la météo **et** au choix du monde, dans `drone-cabi/src/session.rs` : l'ordre des deux choix est libre. Essai : `world_and_weather_must_agree`, dans les deux ordres.
- [ ] Étiquettes « calculé » et « non calé » ; vent « supposé » ; temps non classés tant que les records ne sont pas séparés par monde.
- [ ] Image : brume orange dense sur Titan, visibilité de 10 km au plus [1] ; ciel noir, ombres nettes et aucun son extérieur sur la Lune. Cartes par la session des cartes, relief inventé et dit comme tel.
- [ ] Essai Unreal sur les deux mondes. **Relecture 3.**

### Phrases montrées avant d'entrer dans un monde
À l'écran, d'abord une ligne courte, « Calculé, non calé » ; la phrase entière s'ouvre avec « En savoir plus ». Textes à écrire tels quels dans le jeu (tâche 6). Un changement de valeur change la phrase.

> **Mars.** Réaliste : la gravité et l'air, publiés par la NASA. Supposé : presque tout le drone de 5 kg, inventé pour ce monde ; seules ses hélices suivent un essai publié. Il réagit et freine lentement. Vent : 14 m/s au plus, rafales comprises, la force essayée dans le simulateur ; sur la vraie Mars, il peut souffler plus fort. D'après nos calculs, les drones terrestres n'y décollent pas. Après quelques minutes, le drone penche un peu tout seul : corrige aux manches.

> **Titan.** Réaliste : la gravité et l'air, publiés par l'équipe de la mission Dragonfly. Supposé : la façon dont ce drone terrestre vole dans un air 4,4 fois plus dense, et une batterie gardée au chaud par −179 °C. Vent : 3 m/s au plus, rafales comprises ; il y pousse fort. Sans le préréglage proposé, le drone monte même gaz en bas, batterie pleine. Après quelques minutes, le drone penche un peu tout seul : corrige aux manches. Pour te poser, au toucher, gaz en bas et manches au centre, sinon il rebondit.

> **Lune.** Réaliste : la gravité, publiée par la NASA, et l'absence d'air. Aucune hélice ne peut y pousser : le drone tombe, puis reste au sol. Aucun vent. C'est une démonstration, pas un terrain de vol.

Pour Mars, 14 m/s vient de `mars-vent.toml` (13,8 m/s à 10 m de haut) et borne aussi la météo : `wind_max_mps` de `mars.toml`.

## Fin de l'étape
Tâches 1 à 5 faites, chaque critère rapporté ; Terre au bit près ; valeurs étiquetées ; contrôle complet et GitHub réussis. Le monde personnalisé et le relief réel restent hors de ce plan.

## Sources
1. [Lorenz et al., 2018, Dragonfly](https://jhuapl.edu/sites/default/files/2024-09/34-03-Lorenz.pdf), tableau 1 et texte.
2. [Cornelius et al., 2021](https://rotorcraft.arc.nasa.gov/Publications/files/77-2021-0264_Cornelius.pdf), tableau 1 : 146 086 Pa, 6,7e-6 Pa·s (6e-6 dans [1]).
3. [Schmitz et al., 2026](https://ntrs.nasa.gov/api/citations/20260002148/downloads/f82_SchmitGruberEtA.pdf), tableau 1 et texte.
4. [Modèle régional, Shangri-La, 2026](https://arxiv.org/pdf/2610.35251), prépublication.
5. [TitanMPAS, 2026](https://arxiv.org/pdf/2611.08700), prépublication ; le détail régional y est annoncé, pas encore publié.
6. [NASA, Lune](https://nssdc.gsfc.nasa.gov/planetary/factsheet/moonfact.html).
7. [Bosello et al., 2024](https://doi.org/10.1109/LRA.2024.3371288), données v3.0.0 ; vols de contrôle non lus.
8. [Martin et Salaün, 2014](https://aerospacelab.onera.fr/sites/default/files/2024-01/AL08-06.pdf), figures 3 et 4.

Betaflight : lu dans la version 2026.12.2, `imu.c` et `mixer.c`.
