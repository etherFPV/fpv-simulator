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
- [ ] **5. Branchement** : écrit, liste ci-dessous. Restent la compilation et l'essai Unreal. **Relecture.**

## Phrases
Ligne courte, la même partout : « Calculé, non calé ». La phrase entière, `about`, la suit. Celle de Titan change d'une ligne : le préréglage n'est plus proposé mais appliqué, et les réglages de la Terre restent intacts. Aucune n'annonce de dérive : le jeu n'en simule pas, les 3,3 et 4,2° mesurés viennent d'un gyroscope faussé exprès. Titan dit comment se poser.

## Branchement (tâche 5)
Écrit, **jamais compilé** :
1. `World` dans `FDroneFlightChoice` et `FDroneUiChoice` : vide pour la Terre, compris dans l'égalité. Préférences : clé `world`, absente sur Terre.
2. Ligne « Monde » d'« Avant le vol », à sa place d'origine, la première : Terre, puis les mondes du catalogue, « non calé ». Choisie, elle montre gravité, vent permis et la phrase entière : ni écran ni bouton « En savoir plus ».
3. Changer de monde ne change ni le drone, ni la météo, ni le mode. Ce qui ne convient pas est refusé avant le vol, avec le drone conseillé, la limite de vent ou le mode à prendre. Sur Terre, chaque drone du catalogue est essayé par `choose_vehicle`, comme au départ : un drone fait pour un autre air est refusé avec cette raison, même si aucun monde ne le nomme.
4. `StartFlight` : `load_world`, puis `choose_vehicle` avec le drone du menu ; la bibliothèque refuse un autre drone. Records : `Query.world`.
5. Image : `ShowWorld` après le décor, `GroundColor` pour le sol, ni ambiance ni style manga hors de la Terre. Son : `SoundLevel`.
6. En vol, « Mars : calculé, non calé » reste affiché. À l'accueil et en pause, le monde passe devant. « Pas d'air » vient de l'événement.
7. « Reprendre le préréglage » dans la pause, à tenir une seconde, après `DS_WORLD_SETTINGS_KEPT` ; le vol suivant appelle `reset_world_settings`.

Essais : `DroneUi.Mondes`, `DroneUi.Place` (textes longs), `DroneSim.Mondes`.

8. Écran Betaflight : `open_tuner` reçoit le monde, lit et écrit son dossier, et l'écran le dit. Essai en C `reglages_vrais` : après un réglage sur Titan, aucun fichier de la Terre n'a changé.

**Reste** : compiler, lancer ces essais.

**Réglages gardés.** `prereglage.txt`, à côté de `eeprom.bin`, garde l'empreinte du préréglage et celle du fichier qu'il a créé. Préréglage changé et fichier intact : il est refait. Fichier modifié, ou dossier d'avant ces empreintes : il est gardé et le jeu le dit. Les anciens réglages restent parmi les versions.

Décor réel de chaque monde : session des cartes, plus tard. Teintes et ciels d'ici : supposés.
