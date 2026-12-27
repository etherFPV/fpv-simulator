# Dégâts du drone, étapes 3 et 4 « Réaliste » : plan

**Demande** (27/12/2026) : « En cas de crash, les lois de la gravité doivent s'appliquer et le drone doit réagir en fonction de la panne. Ainsi une hélice cassée va entraîner un mouvement incontrôlé de par le fonctionnement des 3 autres moteurs. »

**Document** : conception « Dégâts du drone », sections 4 à 9 et 11. Règles de test : `docs/tests.md`.

## Audit du 27/12/2026

Essais faits sur `main` (53e8599), sans changer le code.

| Question | Réponse | Preuve |
|---|---|---|
| La gravité agit-elle après un choc ? | Oui, toujours, dans les trois réglages. Chute moteurs coupés : 45,096675 m après 1 s depuis 50 m, soit `g` exact | `crash.rs`, `a_free_fall_follows_gravity_exactly` |
| La physique est-elle figée ? | Seulement si Betaflight ne répond plus pendant 20 ms (`Frozen`), ou en pause. Jamais à cause d'un choc | `sim.rs`, `holds_the_command_20_ms_then_freezes_and_recovers` |
| Le drone est-il redressé, ralenti ou réapparu seul ? | Non. Il ne réapparaît seul que si le calcul donne un nombre impossible (`unstable`). Unreal ne décide de rien : touche Retour arrière seulement | Lecture de `sim.rs`, `DronePawn.cpp` |
| Arrêt au sol | Par les contacts ; repos forcé seulement sous 0,02 mm/s | `contact.rs` |
| Que casse un choc ? | Réglage Simplifié seul codé. Six chocs à 10 m/s sur la tranche : deux hélices « perdues » (3 pales sur 3), mais elles poussent encore à 45 % | Essai d'audit, repris par `the_simplified_level_keeps_a_lost_propeller_pushing` |
| Avec le vrai Betaflight | Une hélice « perdue » en Simplifié : le drone tient en l'air | `session.rs`, `the_simplified_level_keeps_the_drone_level` |

**Cause du défaut** : ce n'est pas la gravité. Le seul réglage codé garde 45 % de poussée **et de couple** à une hélice sans pales, sans vibration : Betaflight compense, le drone reste pilotable. Le réglage Réaliste (étapes 3 et 4) n'existait pas, et l'API le refusait.

**Écarts avec la conception dans le code des étapes 1 et 2**

| Écart | Suite |
|---|---|
| Sans angle d'hélice, un choc allait à « la première pale présente » | Réaliste : pale qui passe devant l'obstacle. Simplifié inchangé, pour garder ses vols au bit près |
| `repair` sans paramètre « pièce », travail de frottement absent de `Touch` | Toujours reportés (voir plus bas) |
| `get_damage` ne donne que les pales | Les autres pièces passent par `DS_EVENT_DAMAGE` ; la structure complète attend une nouvelle version de l'API |
| Le capteur lisait l'inertie du drone neuf | Il lit celle du drone actuel (identique tant que la batterie est là) |

## Décisions

| Décision | Raison | Si c'est faux |
|---|---|---|
| **Vol libre : Réaliste par défaut.** Remplace le choix « Simplifié » de la conception, sections 7 et 13, à la demande de l'utilisateur. Course et leçons restent Désactivé ; Simplifié reste disponible | Demande du 27/12/2026 | `FDroneUiModel::Follow` et `UDroneSimSubsystem::Launch` |
| Défauts des rotors dans `drone_core::Faults`, donnés à un nouveau `step_faulty` ; `step` et `step_touching` ne changent pas | Désactivé et Simplifié identiques au bit près | Une fonction |
| L'angle des hélices vit dans `Faults`, pas dans `State` | `State` et ses 130 mots ne bougent pas : aucun journal existant ne change | Déplacer quatre nombres |
| Le balourd est l'opposé de la variation de quantité de mouvement de la masse décalée, pas une force `m·r·Ω²` posée dans le corps | [Mesuré] La force simple faisait dériver un drone libre de 0,5 m/s en 10 s et créait de l'énergie ; la nouvelle forme ne dérive pas | `Faults::shake` |
| Coup de pale appliqué par `Sim` à la fin du pas, par `brake_rotor` | Aucun état en attente à garder | Une ligne |
| Bras rompu : ni poussée ni couple transmis [Supposé] | Le moteur pend à ses fils | Garder kq |
| Moteur ou batterie hors service : l'ESC ne reçoit plus de courant (`cut`), le rotor ralentit seul | Ce n'est pas une commande de Betaflight modifiée : il continue de commander, sans effet | — |
| API C : `DS_DAMAGE_REALISTIC = 2` et `DS_PART_*` dans `DS_EVENT_DAMAGE`. Pas de nouvelle version | Deux valeurs d'énumération suffisent | Version 10 |
| `PHYSICS_VERSION` laissée à 1.0.0 | Ajout neutre : Désactivé et Simplifié inchangés. La règle demande un numéro mineur : à réunir avec le 1.1.0 de la météo | Une constante |
| Journal : point de reprise toujours de 256 mots ; les mots ajoutés suivent les anciens. Nouvelle demande `WearBlade` (code 24), réglage 2 | Les anciens journaux se relisent ; un nouveau journal Réaliste est refusé par un ancien jeu (« illisible ») | — |

## Valeurs

Toutes étiquetées « estimées, non calées ». Aucun seuil n'a été réglé pour un essai.

| Valeur | Origine |
|---|---|
| Seuils E0, E1, parts 0,3, fenêtre 20 ms, sangle 10 à 15 m/s | Conception, section 6 [Estimé] |
| Balourd `m·x·R·(1 − x/2)` | [Calculé] redonne 5,5 N, 10 N et 36 N du tableau de la conception à 1 % près |
| Centre de portance d'une pale à 0,7 R | [Supposé] |
| Arbre faussé : I0 × 4 au plus (conception) ; balourd de 16 g décalés de 0,1 mm | Balourd [Supposé] |
| Bras fendu : 3° au plus, du côté d'où vient le choc | Angle : conception ; côté [Supposé] |
| Éléments abîmés : R0 et R1 × 3 au plus | Conception |

## Tâches

### Tâche 1 : hélices réalistes, premier résultat jouable
- [x] `Level::Realistic` : pas de plancher ; trois pales parties, kf, kq, λ, kh, kM nuls ; disque réduit au moteur.
- [x] Pale touchée selon l'angle du rotor.
- [x] `WearBlade` : panne imposée en vol, pour les essais et plus tard les leçons ; écrite au journal.
- [x] Essais : `a_lost_propeller_pushes_nothing_at_the_realistic_level`, `a_lost_propeller_tips_and_drops_the_drone`, `two_lost_propellers_leave_a_pure_spin`, `a_free_fall_follows_gravity_exactly`, `a_hard_landing_breaks_nothing`, `the_drone_stays_where_it_fell_until_the_respawn`.
- [x] Vrai Betaflight : une hélice perdue, pour chacune des quatre ; drone au sol immobile après désarmement ; réapparition à neuf.

### Tâche 2 : balourd, coup de pale, rotor freiné
- [x] `Faults` : balourd, portance décalée ; `brake_rotor`.
- [x] Essais : force et fréquence à 1 % ; trois coupes égales sans vibration ; drone qui vibre sans dérive ni énergie créée ; coup de pale qui conserve le moment cinétique ; choc hélices en marche sans énergie créée, rotors compris.
- [x] Vrai Betaflight : 8 % de bout manquant.

### Tâche 3 : reste du drone
- [x] Chaîne pale → moteur → bras → châssis ; éléments de batterie ; sangle et éjection (masse, centre de gravité, inertie).
- [x] Essais : mur à 1, 5, 10 et 20 m/s ; un essai par effet ; éjection sans saut, comparée au même choc sans éjection.

### Tâche 4 : rejeu, coût, jeu
- [x] Reprise à chaque pas d'un choc réaliste ; aucune allocation.
- [ ] Coût par pas : mesuré une seule fois, sur une machine occupée (charge 13), donc indicatif. `cout_degats`, médiane par `Sim::advance` : vol sans contact 1,67 µs (Désactivé), 1,73 (Simplifié), 2,19 (Réaliste), 2,44 (Réaliste, hélices abîmées) ; pas avec contact 4,90 / 5,60 / 6,44 µs. À refaire sur une machine calme.
- [x] Unreal : Réaliste en vol libre et dans les menus (Désactivés, Simplifiés, Réalistes), messages par pièce, vol d'essai avec courbe de chute.

## Mesures avec le vrai Betaflight (27/12/2026)

Drone 5 pouces du jeu (« non calé »), mode Angle, stationnaire à 25 m, gaz réglés comme un pilote (1 249 µs). Essais de `session.rs`, lignes `DEGATS`. Courbe complète : `chute.csv` dans le dossier de l'essai.

| Panne | Ce que fait le drone [Mesuré] |
|---|---|
| Une hélice perdue, gaz tenus (les quatre hélices, même résultat à 0,1 près) | Bascule vers l'hélice perdue à 1,5 rad/s en roulis et 1,3 en tangage, jusqu'à 78°. Lacet 1,9 rad/s en moyenne (3,2 au plus) du côté où tournait l'hélice perdue ; chute de 21 m en 2,5 s. Lacet à 0,125 s : 0,73 rad/s mesuré, 0,87 calculé depuis les régimes (couple des hélices et inertie des rotors) |
| Une hélice perdue, puis plein gaz (les quatre hélices) | Culbute en l'air : 33,2 à 33,7 rad/s au plus, 156 à 158° d'inclinaison, lacet moyen nul ; 24 m perdus en 2,6 s. Les rebonds au sol ne sont plus comptés (ils donnaient 40 à 120 rad/s) |
| 8 % d'un bout de pale | Le stationnaire tient : inclinaison 0,1°, rotation moyenne 0,11 rad/s, 0,6 m perdus en 4 s |
| Réglage Simplifié, hélice « perdue » | Reste à plat (1,4°) et pilotable, perd 6 m en 3 s à gaz fixes |
| Après la chute | Désarmé : régimes nuls, déplacement nul au bit près sur 1,5 s. Avant cela, le drone finit de se poser (2,5 mm en 1,5 s sous le seuil « immobile ») |

**Mur, hélices en marche, vrai Betaflight** (`session.rs`, `a_wall_at_*`, lignes `DEGATS mur`). Le pilote avance en mode Angle à 5 m de haut ; au choc il lâche le manche et garde les gaz du stationnaire. Un vol par case : la pale touchée dépend de l'angle de l'hélice à l'instant du choc, deux vols diffèrent donc. Pales perdues : arrière droite, avant droite, arrière gauche, avant gauche. [Mesuré]

| Vitesse visée | De face | En biais, 45° |
|---|---|---|
| 2 m/s | Choc à 1,5 m/s. Aucune pale perdue, 10 % d'une pale. Inclinaison 4°. Tient en l'air, pilotable | Choc à 1,5 m/s. Rien. Tient en l'air, pilotable |
| 5 m/s | 4,7 m/s, incliné de 25°. Pales perdues 0, 3, 3, 3. Culbute (166°), au sol en moins de 3 s | 4,6 m/s. Aucune pale perdue, 2,1 pales en moins en tout. Bascule à 98° et reste plaqué contre le mur à 5,6 m, tenu par le frottement et la poussée arrière. Pas pilotable |
| 7 m/s | 7,6 m/s. Pales 0, 2, 0, 3. Culbute (141°), glisse le long du mur : 1,5 m après 3 s, en chute à 4,3 m/s | 7,6 m/s. Pales 1, 0, 2, 3. Culbute (180°), au sol |
| 10 m/s | 10,6 m/s. Pales 0, 2, 0, 2 ; moteurs avant abîmés à 0,3, sangle à 0,13. Culbute (165°), au sol | 10,6 m/s. Pales 0, 0, 0, 2 ; moteur à 0,4. Inclinaison 50° au plus, puis **le drone se remet à plat et repart, pilotable**, avec deux pales en moins sur une hélice (il monte : gaz fixes) |
| 15 m/s | 14,8 m/s, incliné de 38°. Pales 0, 1, 0, 1 ; moteurs et bras avant à 0,5. Bascule à 111°, reste plaqué contre le mur à 4,3 m. Pas pilotable | 14,8 m/s. Pales 1, 3, 3, 3. Culbute (173°), projeté à 20 m, en chute |
| 20 m/s | 19,9 m/s, incliné de 54°. Pales 0, 1, 0, 2 ; batterie éjectée. Au sol en 1 s | 19,9 m/s. Pales 3, 2, 0, 3 ; un bras rompu. Au sol |

Lecture : dès 5 m/s de face le drone tombe ou reste collé au mur. Au-delà de 10 m/s le moyeu atteint le mur avant la pale suivante : moins de pales partent, mais moteurs et bras cassent. Le drone « plaqué contre le mur » vient du frottement du calcul des contacts (0,5) : non calé. Avant correction (675fad0) : une pale par hélice avant de 4,8 à 20 m/s, drone presque à plat.

**Dans le jeu** (`unreal.sh essai-chute`, vol automatique contre le mur, après correction) : une pale perdue par hélice avant, les autres entamées (41 % et 75 %), deux bras avant fendus, deux arbres faussés ; le drone se retourne (axe vertical à −0,11) et finit au sol. Avant correction, à 14,6 m/s : une seule pale perdue par hélice avant, les autres seulement écornées (et non « deux hélices avant perdues », écrit par erreur).

**Sans Betaflight** (`crash.rs`, `a_wall_takes_the_blades_one_after_the_other`, drone à plat, commandes fixes) : 2 m/s, aucune pale perdue ; 5 m/s, 2 sur 6 et deux autres à 96 % ; 7 et 10 m/s, 4 sur 6 ; 15 et 20 m/s, 2 sur 6 et les deux moteurs avant bloqués.

**Écart avec la valeur publiée** (plus de 20 rad/s en lacet, conception section 9) : cette valeur vient d'un contrôleur spécial qui abandonne le cap pour tenir l'altitude sur trois hélices. Betaflight fait le choix inverse : il garde le cap en baissant les deux moteurs de même sens, donc le lacet reste lent (1,9 rad/s) et le drone tombe. À plein gaz il n'a plus de marge et le drone culbute. Ce n'est pas un calage : les rotations du 5 pouces restent « non calées ».

## Relecture de 675fad0 : corrections

| Point | Correction | Essai vu échouer d'abord |
|---|---|---|
| Inertie du rotor | Une pale partie emporte `m·R²/3` (un bout : `1 − (1 − x)³`) et son moment cinétique ; il reste au moins un dixième [Supposé]. Lacet moyen 0,5 → 1,9 rad/s, inclinaison 54 → 78° | `a_lost_blade_takes_its_inertia_away`, `losing_a_blade_does_not_kick_the_frame`, `a_bare_motor_spins_up_smoothly` |
| Choc ordinaire | **Cause** : le calcul des contacts arrête le drone au bord du disque en 1 ms ; une seule pale était donc devant le mur, et les contacts suivants, sous 0,3 m/s, ne comptaient plus. Or la pale qui casse n'arrête pas le drone. Désormais l'obstacle continue vers le moyeu à la vitesse d'approche et rencontre une pale à chaque passage, jusqu'à ce qu'une pale tienne [Supposé]. Aucun seuil changé | `a_turning_propeller_meets_the_obstacle_blade_after_blade`, `a_wall_takes_the_blades_one_after_the_other` |
| Énergie par pale | Chaque pale garde son choc 20 ms (conception, section 4) | `each_blade_keeps_its_own_shock` |
| Choc vertical | Le moteur d'un bras fendu penche vers le centre (choc par-dessous) ou l'extérieur [Supposé] | `a_vertical_shock_tilts_a_cracked_arm` |
| `PHYSICS_VERSION` | 1.1.0 | — |
| Lacet | Comparé à une valeur calculée depuis les régimes mesurés ; plein gaz mesuré en l'air, sur les quatre hélices | `losing_the_*`, `full_throttle_without_*` |
| `essai` | Le choc doit se faire en vol (`DRONESIM_MUR`), pas au sol après un gel du jeu | voir Contrôles |
| Vol automatique | Le jeu ne demande plus aucune radio (`-DroneDemo`, `-DroneRendu`, `-DroneLatence`) | voir Contrôles |

Point de reprise : 250 mots sur 256 (34 de plus). **Il ne reste que 6 mots** : la météo devra agrandir le point de reprise, donc changer la version du journal.

Sources cherchées (27/12/2026) sur la casse des pales de petits drones : aucun seuil publié trouvé. Lus en contexte : hélice déformable Tombo (arXiv 2202.07177), quadrimoteur souple et choc d'une barre sur une pale (arXiv 2511.05426), dégâts d'hélice définis comme perte de poussée (arXiv 2310.13091). Tous les seuils restent « estimés, non calés ».

Deux résultats du tableau à ne pas prendre pour réalistes :
- **10 m/s à 45° : le drone repart pilotable** (4 vols sur 4 à la relecture) alors qu'une hélice ne garde qu'une pale. Le balourd est alors d'environ 87 N pour un drone de 7 N : un vrai drone serait très probablement impilotable. Cause supposée : le châssis du calcul est rigide, la vibration ne trouble donc ni les capteurs ni la tenue des bras. Peu plausible, non calé.
- **« Plaqué contre le mur »** (8 vols sur 8 avec un frottement de 0,5 ; le drone tombe 4 fois sur 4 avec 0,1) : le résultat dépend d'un frottement non calé.

Limites connues : un coup de pale au plus par milliseconde (au-delà de 2 000 rad/s environ, des passages sont perdus) ; pendant la traversée, le drone calculé est déjà arrêté au bord du disque ; le frottement d'une hélice qui tourne contre un mur n'use ni ne freine l'hélice (conception, « usure lente », reporté).

## Ordre de travail : ce qui a été fait autrement

Le code du premier lot a été écrit avant ses essais. Pour compenser, chaque règle a été cassée exprès et l'essai a échoué : plancher remis en Réaliste, coup de pale sans impulsion, chaîne coupée, rotor non freiné, éjection sans décalage de vitesse. Un essai (éjection) ne pouvait pas échouer : il a été réécrit.

Étape 4 (moteur bloqué, bras, châssis, éléments, éjection) : codée et couverte par des essais du calcul seulement. Elle n'a pas été volée avec le vrai Betaflight, sauf l'arbre faussé vu dans le jeu.

## Contrôles du 27/12/2026 (après relecture)

- `verifier.sh` rapide : réussi (459 essais). `verifier.sh complet` : voir le rapport de fin d'étape ; coût et cadence se mesurent sur une machine calme.
- Jeu : `unreal.sh compiler`, `essai` (trois passages), `essai-chute` : réussis, avec le choc exigé en vol (`DRONESIM_MUR`).
- Ancien échec de `essai` (« le mur n'a rien abîmé ») : le jeu gelait 0,7 s pendant la capture, le drone tombait, et le choc au sol passait pour celui du mur. Le choc doit désormais avoir lieu en vol.
- Vol automatique sans radio. Avant : avec une manette virtuelle présente, le jeu la prenait, le drone restait désarmé et `essai` échouait. Après : même manette créée pendant le vol, le drone s'arme, passe le portique et touche le mur ; le fil de recherche de radio n'est jamais lancé. `fuser` montre encore le programme d'Unreal sur l'appareil (un seul descripteur) alors que notre bibliothèque n'a lancé aucun fil de radio [Mesuré] : c'est donc le moteur lui-même qui lit les manettes, sans les réserver [Supposé : sa couche d'entrées SDL].
