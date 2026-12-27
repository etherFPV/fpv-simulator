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
| Une hélice perdue, gaz tenus (les quatre hélices, même résultat à 0,1 près) | Bascule vers l'hélice perdue à 1,4 rad/s en roulis et en tangage, jusqu'à 54° en 0,4 s. Betaflight met le moteur opposé au ralenti et baisse les deux autres : le drone se remet presque à plat, tourne en lacet à 0,5 rad/s en moyenne (1,6 au plus) du côté où tournait l'hélice perdue, et tombe de 19 m en 2,5 s. Le moteur sans hélice monte à 4 900 rad/s |
| Une hélice perdue, puis plein gaz | Culbute : 40 rad/s au plus, 91° d'inclinaison, lacet 4,3 rad/s au plus ; au sol en 3 s |
| 8 % d'un bout de pale | Le stationnaire tient : inclinaison 0,1°, rotation moyenne 0,11 rad/s, 0,6 m perdus en 4 s |
| Réglage Simplifié, hélice « perdue » | Reste à plat (1,4°) et pilotable, perd 6 m en 3 s à gaz fixes |
| Après la chute | Désarmé : régimes nuls, déplacement nul au bit près sur 1,5 s. Avant cela, le drone finit de se poser (2,5 mm en 1,5 s sous le seuil « immobile ») |

**Dans le jeu** (`scripts/unreal.sh essai-chute`, courbe `travail/unreal-chute/chute.csv`, vol automatique contre le mur d'essai) [Mesuré] :

| Vitesse au mur | Dégâts | Ce que fait le drone |
|---|---|---|
| 4,8 m/s (vol d'essai ordinaire) | Une pale sur trois perdue à chaque hélice avant, 11 % d'une autre | Tient en l'air contre le mur : Betaflight fait tourner plus vite les deux hélices abîmées (1 300 contre 1 100 rad/s). Il ne tombe pas |
| 14,6 m/s (`-DroneDemoTangage=0.8`) | Les deux hélices avant perdues, deux arbres faussés, sangle entamée à 9 % | Bascule nez contre le mur en 0,3 s (90°), puis glisse jusqu'au sol en 3 s, poussé contre le mur par les deux moteurs arrière |

**Écart avec la valeur publiée** (plus de 20 rad/s en lacet, conception section 9) : cette valeur vient d'un contrôleur spécial qui abandonne le cap pour tenir l'altitude sur trois hélices. Betaflight fait le choix inverse : il garde le cap en baissant les deux moteurs de même sens, donc le lacet reste lent et le drone tombe. À plein gaz il n'a plus de marge et le drone culbute. Ce n'est pas un calage : les rotations du 5 pouces restent « non calées ».

## Ordre de travail : ce qui a été fait autrement

Le code du premier lot a été écrit avant ses essais. Pour compenser, chaque règle a été cassée exprès et l'essai a échoué : plancher remis en Réaliste, coup de pale sans impulsion, chaîne coupée, rotor non freiné, éjection sans décalage de vitesse. Un essai (éjection) ne pouvait pas échouer : il a été réécrit.

Étape 4 (moteur bloqué, bras, châssis, éléments, éjection) : codée et couverte par des essais du calcul seulement. Elle n'a pas été volée avec le vrai Betaflight, sauf l'arbre faussé vu dans le jeu.

## Contrôles du 27/12/2026 (après fusion de `main` 25e5456)

- `verifier.sh complet` : format, clippy, essais, API C, licences, vols rejoués, 23 essais avec le vrai Betaflight : réussis. Coût par pas : budget tenu. **Cadence : NON MESURABLE** (machine occupée par d'autres travaux, trois essais) : le contrôle reste INCOMPLET, à finir par `scripts/verifier.sh mesures`.
- Jeu : `unreal.sh compiler`, `essai`, `essai-chute`, `essai-menus`, `ui.sh essai` : réussis. Un passage de `essai` avait échoué (« le mur n'a rien abîmé ») pendant que d'autres jeux tournaient ; trois passages seuls ont réussi. Cause non établie.

## Reporté

| Sujet | Pourquoi |
|---|---|
| Caméra, antenne vidéo, antenne radio (image, neige, paquets perdus, failsafe) | Demandé « après » ; un choc sur ces zones n'a pas d'effet aujourd'hui |
| Usure par frottement d'une hélice en marche | Demande le travail de frottement dans `Touch` |
| `get_damage` complet, `repair` d'une seule pièce, écran de réparation | Nouvelle version de l'API C, étape 5 |
| Pale cachée dans Unreal | Pas encore de modèle 3D du drone |
| Dureté du décor | Change le `.dscol` : complément à approuver |
| Accéléromètre pendant un coup de pale | L'impulsion est donnée entre deux pas : le gyro la voit, l'accéléromètre non |
| Records par réglage, leçon avec hélice abîmée | Étape 5 |
