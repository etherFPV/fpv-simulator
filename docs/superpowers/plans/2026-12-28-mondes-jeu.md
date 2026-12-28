# Mondes dans le jeu : Mars, Titan et la Lune

**But** : choisir un monde dans le menu. Ce choix impose le drone, son préréglage et ses limites.
**Document** : conception « Mondes », approuvée le 27/12/2026, étapes 2 à 5. Remplace la tâche 6 des plans « Mars » et « Titan et Lune ».
**Départ** : `mondes-titan-lune` (demande 99) et `groupe-3`. API C : numéro **23** ; 21 et 22 vont aux menus et à la course.
**Ordre** : la partie `Plugins/` se branche après l'aspect des cartes, les menus et la course.

## Choix
| Question | Choix | Raison |
|---|---|---|
| Où est écrit ce qu'un monde impose ? | Dans son fichier du catalogue : `drone`, `preset`, `start_height_m`, `wind_max_mps`, `about` | La phrase montrée est à côté des valeurs qu'elle cite |
| « Aucun réglage du pilote n'est modifié sans son accord » (conception), mais préréglage imposé | Un dossier Betaflight par monde : `<dossier du drone>/<monde>`, choisi par la bibliothèque, pas par l'appelant | Les réglages du pilote sur Terre ne sont ni lus ni écrits. Rien à rendre en quittant Titan : `tuning.rs` ne change pas, et `titan_preset_is_undone` devient `each_world_has_its_own_settings` |
| Drone d'un autre choix | Refusé tant qu'un monde est choisi. Le drone martien est refusé sur Terre | Essayé avec ce drone seulement |
| Records | Clé : empreinte du milieu, déjà en place. Classés sur un monde livré avec son drone ; jamais sur un monde personnalisé | Conception, section Records |
| Lune | Départ à 10 m, vol libre seulement | Démonstration de chute |

**Écart avec la conception** : elle laisse essayer un drone terrestre sur Mars, avec un message de poussée. Un monde qui impose son drone rend ce message inutile. À reprendre avec l'atelier.

## Tâches
- [x] **1. Données.** Champs ajoutés à `Planet`, mondes et drone martien au catalogue, version 1.6.0. Essais : `trapped_planets_are_refused`, `the_sentence_gives_the_wind_limit`, `the_titan_preset_is_the_one_that_flew`, `each_shipped_world_flies_its_own_drone`.
- [x] **2. Records par monde.** `Choice.env`. Essais : `a_shipped_world_is_ranked_with_its_own_drone`, `records_of_two_worlds_never_meet`.
- [x] **3. API C 23.** `load_world`, `get_world`, `DsRecordQuery.world`. Essais en C : `mondes` (contrat) et `mondes_voles` (vrai Betaflight : chute sur la Lune, Titan gaz en bas).
- [x] **4. `Plugins/`, fichiers neufs, écrits sans compiler.** `DroneWorld.h/.cpp` : lecture des mondes, ciel, sol, son.
- [ ] **5. Branchement**, quand `Plugins/` est libre : liste ci-dessous, compilation, essai Unreal. **Relecture.**

## Phrases
Ligne courte, la même partout : « Calculé, non calé ». La phrase entière, `about`, s'ouvre avec « En savoir plus ». Celle de Titan change d'une ligne : le préréglage n'est plus proposé mais appliqué, et les réglages de la Terre restent intacts. Aucune n'annonce de dérive : le jeu n'en simule pas, les 3,3 et 4,2° mesurés viennent d'un gyroscope faussé exprès. Titan dit comment se poser.

Textes à ajouter à `fr.json` et `en.json` : `monde.court` « Calculé, non calé » / “Calculated, not calibrated” ; `monde.plus` « En savoir plus » / “Learn more” ; `monde.impose` « Drone et réglages choisis par le monde » / “Drone and settings set by the world” ; `monde.sans_air` « Pas d'air : aucune hélice ne peut pousser. » / “No air: no propeller can push.” ; `effet.monde.autre` « {gravite} m/s², vent {vent} m/s au plus » / “{gravite} m/s², wind {vent} m/s at most”.

## Branchement (tâche 5)
Rien de ceci n'est fait : aucun fichier existant de `Plugins/` n'est modifié, et les fichiers neufs n'ont jamais été compilés.
1. `FDroneFlightChoice` et `FDroneUiChoice` : un champ `World`, vide pour la Terre, compris dans l'égalité et les préférences.
2. `DroneUiModel` : ligne « Monde » à valeurs ; drones, météos et modes filtrés par `DroneUiWorlds::Allows` ; drone affiché mais non modifiable hors de la Terre ; ligne courte, puis la phrase entière.
3. `UDroneSimSubsystem::StartFlight` : hors de la Terre, `load_world` à la place de `choose_vehicle`. Le dossier Betaflight ne change pas : la bibliothèque ajoute celui du monde.
4. `ReadBest` : `Query.world`, et `load_world` pour `can_be_damaged`.
5. `ADroneGameMode::StartPlay` : `ShowWorld` après le décor ; `ADroneGeneratedMap` : `GroundColor` à la place de la teinte « Sol ».
6. `UDroneSoundComponent` : `SetVolumeMultiplier(SoundLevel(...))`.
7. Étiquette permanente « Calculé, non calé » hors de la Terre dans `GetNotice` ; `monde.sans_air` sur la Lune.
8. `DroneSim.Contenus` compte les contenus : 26 désormais.
9. Fait, jamais compilé : « Reprendre le préréglage » dans le menu de pause, à tenir une seconde, après `DS_WORLD_SETTINGS_KEPT`. Il quitte le vol ; le suivant appelle `reset_world_settings`. Le texte de l'événement et « Pas d'air » s'affichent déjà : `HandleEvent` montre tout texte reçu.

**Réglages gardés.** `prereglage.txt`, à côté de `eeprom.bin`, garde l'empreinte du préréglage et celle du fichier qu'il a créé. Préréglage changé et fichier intact : il est refait. Fichier modifié, ou dossier d'avant ces empreintes : il est gardé et le jeu le dit. Les anciens réglages restent parmi les versions.

**Avant ce branchement**, le menu montre le drone martien parmi ceux de la Terre. Le choisir est refusé avec sa raison ; le masquer demande le point 2.

Décor réel de chaque monde : session des cartes, plus tard. Teintes et ciels d'ici : supposés.
