/* API C du simulateur. Fichier généré par scripts/essai-c.sh : ne pas le modifier. */

#ifndef DRONE_SIM_H
#define DRONE_SIM_H

#include <stddef.h>
#include <stdint.h>

#define DS_API_VERSION 40

#define DS_OK 0

/*
 Pointeur nul, place inconnue ou valeur hors limites.
 */
#define DS_ERROR_ARGUMENT 1

/*
 Appel fait trop tôt ou trop tard.
 */
#define DS_ERROR_STATE 2

/*
 Contenu refusé ou système en échec.
 */
#define DS_ERROR_FAILED 3

/*
 Erreur interne : détruire la session.
 */
#define DS_ERROR_INTERNAL 4

/*
 Course refusée, une raison par code : le jeu la dit dans la langue du pilote.
 Trop de vent pour un adversaire.
 */
#define DS_ERROR_RACE_WIND 5

/*
 Carte ou drone que l'ordinateur ne sait pas voler.
 */
#define DS_ERROR_RACE_CONTENT 6

/*
 Météo ou monde que les adversaires ne connaissent pas.
 */
#define DS_ERROR_RACE_WEATHER 7

/*
 Programme des adversaires absent ou non lancé.
 */
#define DS_ERROR_RACE_PROGRAM 8

/*
 Autres refus que le jeu dit dans la langue du pilote ; `last_error` garde le détail.
 Drone fait pour un autre air.
 */
#define DS_ERROR_AIR 9

/*
 Trop de vent pour ce monde.
 */
#define DS_ERROR_WIND 10

/*
 Leçon demandée sur une autre carte, avec un autre drone ou hors de la Terre.
 */
#define DS_ERROR_LESSON 11

/*
 Betaflight n'a pas pu être isolé du réseau : obligatoire dans une partie contre l'ordinateur, ou
 avec `DRONE_RESEAU=isole`.
 */
#define DS_ERROR_NETWORK 12

#define DS_PHASE_STARTING 0

#define DS_PHASE_FLYING 1

#define DS_PHASE_PAUSED 2

/*
 Betaflight muet : tout est figé jusqu'à sa réponse.
 */
#define DS_PHASE_FROZEN 3

#define DS_PHASE_RESPAWNING 4

/*
 `data` de `DS_EVENT_PHASE` : pourquoi le jeu a remis le drone au départ ; 0 : demandé.
 */
#define DS_RETURN_UNSTABLE 1

#define DS_RETURN_FELL 2

/*
 `object` : phase ; `text` : cause, si le simulateur a remis le drone au départ :
 calcul impossible, ou chute hors de la carte.
 */
#define DS_EVENT_PHASE 0

/*
 `object` : objet touché ; `data` : point, normale, vitesse, impulsion.
 */
#define DS_EVENT_IMPACT 1

/*
 `object` : alerte de batterie.
 */
#define DS_EVENT_BATTERY 2

/*
 `object` : rang du portique ; `data` : fraction du pas, 1 dans le sens de l'azimut.
 */
#define DS_EVENT_GATE 3

/*
 Betaflight s'est arrêté, et redémarre seul s'il n'a pas planté. `object` : `DS_SAVED_*`. À
 l'établi, aussi pour un enregistrement sans arrêt.
 */
#define DS_EVENT_FC_SAVED 4

/*
 Rien d'enregistré.
 */
#define DS_SAVED_UNCHANGED 0

/*
 Enregistré ; une version de plus, si le contenu change.
 */
#define DS_SAVED_KEPT 1

/*
 Coupé pendant l'écriture : la dernière version est remise.
 */
#define DS_SAVED_RESTORED 2

/*
 Betaflight a planté : `relaunch` pour continuer.
 */
#define DS_EVENT_FC_CRASHED 5

#define DS_EVENT_FC_SILENT 6

/*
 Réglages Betaflight inadaptés : armement bloqué.
 */
#define DS_EVENT_SETTINGS 7

/*
 Journal arrêté par une erreur du disque.
 */
#define DS_EVENT_RECORDING_STOPPED 8

/*
 Vol terminé par une erreur.
 */
#define DS_EVENT_FAILED 9

/*
 `object` : numéro de la demande.
 */
#define DS_EVENT_REQUEST_DONE 10

#define DS_EVENT_REQUEST_FAILED 11

/*
 Radio trouvée, ou problème de radio.
 */
#define DS_EVENT_RADIO 12

/*
 `object` de `DS_EVENT_RADIO`. Étalonnage du pilote chargé.
 */
#define DS_RADIO_CALIBRATED 0

/*
 Trouvée, mais avec le réglage par défaut.
 */
#define DS_RADIO_DEFAULT 1

/*
 Appareil illisible, ou plusieurs branchés sans choix.
 */
#define DS_RADIO_PROBLEM 2

/*
 Pièce abîmée. `object` : `DS_PART_*` plus le rang du rotor ; `data` : dégât avant et après
 (pour une pale, fraction manquante), énergie du choc en joules (sangle : variation de
 vitesse en m/s), point dans le corps, vitesse d'approche, rang de la pale.
 */
#define DS_EVENT_DAMAGE 13

/*
 Pièces de `DS_EVENT_DAMAGE`. Pale, moteur et bras : ajouter le rang du rotor, de 0 à 3.
 */
#define DS_PART_BLADE 0

#define DS_PART_MOTOR 16

#define DS_PART_ARM 32

#define DS_PART_FRAME 48

/*
 Éléments de la batterie.
 */
#define DS_PART_CELLS 49

/*
 Sangle rompue : batterie éjectée.
 */
#define DS_PART_STRAP 50

/*
 Le drone a armé ou bougé juste après `set_damage`, `repair` ou une demande de météo : demande
 ignorée.
 */
#define DS_EVENT_REFUSED 14

/*
 Règles du mode. `object` : `DS_GAME_*`, qui dit aussi le contenu de `data`. Temps en secondes.
 */
#define DS_EVENT_GAME 15

/*
 `object` : `DS_RECORD_*`. Record battu : `data` = temps en s, puis 1 s'il est classé.
 */
#define DS_EVENT_RECORD 16

/*
 La météo demandée en vol souffle : son vent autour des obstacles est prêt. Lire `get_weather`.
 Avec un texte, en vol ou au départ : ce vent est simplifié, à montrer au joueur.
 */
#define DS_EVENT_WEATHER 17

/*
 Monde choisi. `object` : `DS_WORLD_*` ; `text` : à montrer.
 */
#define DS_EVENT_WORLD 19

/*
 Au départ et à chaque retour au départ, sans air : aucune hélice ne peut pousser.
 */
#define DS_WORLD_NO_AIR 0

/*
 Le préréglage du monde a changé, mais les réglages du joueur sont gardés. Pour les remplacer :
 `reset_world_settings`, avant un autre `start`.
 */
#define DS_WORLD_SETTINGS_KEPT 1

/*
 Ports de Betaflight. `object` : `DS_NETWORK_*` ; `text` : le détail. Le vol continue.
 */
#define DS_EVENT_NETWORK 21

/*
 Betaflight n'a pas pu être isolé : tout le réseau local peut le joindre pendant ce vol. À
 dire au joueur. Envoyé au lancement, puis une fois en vol.
 */
#define DS_NETWORK_OPEN 0

/*
 Betaflight est isolé, mais Configurator ne peut pas s'y brancher : port 5761 déjà pris.
 */
#define DS_NETWORK_NO_CONFIGURATOR 1

/*
 Obstacles de la carte dans le vent. Ignorés : sol plat, rien de haut, aucun vent, ou carte trop
 grande.
 */
#define DS_OBSTACLES_IGNORED 0

/*
 Calcul en cours, moins de 1 s en général. En vol, l'ancienne météo souffle encore.
 */
#define DS_OBSTACLES_PENDING 1

/*
 Les murs abritent : `shelter` vaut 0, même si un autre a été demandé.
 */
#define DS_OBSTACLES_FELT 2

/*
 Temps sec, ou autre monde que la Terre.
 */
#define DS_PRECIPITATION_NONE 0

#define DS_PRECIPITATION_RAIN 1

#define DS_PRECIPITATION_SNOW 2

#define DS_GAME_ARMED 0

/*
 Interrupteur levé, mais Betaflight refuse. `data` : raisons, pour `arming_reasons`.
 */
#define DS_GAME_ARM_BLOCKED 1

#define DS_GAME_DISARMED 2

#define DS_GAME_TAKEOFF 3

/*
 `data` : vitesse perdue dans le choc, m/s.
 */
#define DS_GAME_CRASH 4

/*
 Drone remis au départ : tour et série annulés.
 */
#define DS_GAME_RESPAWN 5

#define DS_GAME_LAP_START 6

/*
 Passage attendu franchi. `data` : rang du passage, temps depuis la ligne, 1 si l'écart est
 connu, écart au meilleur tour, 1 si la marge est connue, marge entre drone et bord en m.
 */
#define DS_GAME_GATE 7

/*
 Passé à côté, le passage reste attendu. `data` : rang du passage, écart au centre vers la
 gauche puis vers le haut, en m.
 */
#define DS_GAME_GATE_MISSED 8

/*
 `data` : numéro du tour depuis la réapparition ; temps, `DS_UNRANKED_*`, 1 si assisté ; puis
 les mêmes pour les trois derniers tours ensemble, temps 0 s'il en manque.
 */
#define DS_GAME_LAP 9

/*
 Sorti de la carte : tour et série annulés.
 */
#define DS_GAME_LEFT_MAP 10

/*
 Une étape de leçon commence. `data` : son rang ; la première commence au décollage.
 */
#define DS_GAME_LESSON_STEP 11

/*
 Essai d'une leçon fini. `data` : `DS_OUTCOME_*`, puis 1 si un conseil est donné, vu dans tant
 de tant de derniers essais. `DS_TEXT_ADVICE` a le texte.
 */
#define DS_GAME_LESSON_END 12

/*
 Drone remis à l'endroit, désarmé : le pilote est allé le retourner à la main. Un petit drone
 l'est sans demande, les autres par `upright`. `data` : secondes ajoutées au tour en cours, 0
 s'il n'y en a pas. Sans texte : à l'écran de le dire dans la langue du joueur, comme les deux
 suivants.
 */
#define DS_GAME_UPRIGHT 13

/*
 Pas la place de le remettre à l'endroit. `data[0]` = 1 : revenu au départ, et ceci suit
 `DS_GAME_RESPAWN`. 0, en vol libre : il reste où il est, au pilote de demander le retour.
 */
#define DS_GAME_NO_ROOM 14

/*
 Petit drone posé sur le dos et encore armé : désarmer pour que le jeu le remette à l'endroit.
 Dit une fois par chute.
 */
#define DS_GAME_ON_BACK 15

/*
 Personne de la leçon touchée hors d'un essai, souvent juste après sa fin. Dit une fois par
 essai ; pendant un essai, c'est `DS_OUTCOME_PERSON`. `DS_TEXT_ADVICE` a le texte.
 */
#define DS_GAME_LESSON_PERSON 16

#define DS_OUTCOME_SUCCESS 0

#define DS_OUTCOME_CRASH 1

#define DS_OUTCOME_TIME_UP 2

/*
 Consigne manquée.
 */
#define DS_OUTCOME_FAILED 3

#define DS_OUTCOME_LEFT_MAP 4

#define DS_OUTCOME_RESPAWNED 5

#define DS_OUTCOME_MODE_CHANGED 6

#define DS_OUTCOME_DISARMED 7

/*
 Météo ou dégâts changés : cet essai ne compte pas.
 */
#define DS_OUTCOME_REFUSED 8

/*
 Betaflight arrêté ou muet : cet essai ne compte pas.
 */
#define DS_OUTCOME_BETAFLIGHT 9

/*
 Calcul du vol impossible : cet essai ne compte pas.
 */
#define DS_OUTCOME_UNSTABLE 10

/*
 Le drone a touché la personne de la leçon.
 */
#define DS_OUTCOME_PERSON 11

#define DS_MODE_FREE 0

#define DS_MODE_RACE 1

#define DS_MODE_LESSON 3

/*
 Mode de vol qu'une leçon attend. Le jeu ne le change jamais : l'essai attend le pilote.
 */
#define DS_WANTED_ANY 0

#define DS_WANTED_ANGLE 1

#define DS_WANTED_ACRO 2

#define DS_SHAPE_NONE 0

#define DS_SHAPE_SPHERE 1

/*
 Boîte posée le long des axes du monde.
 */
#define DS_SHAPE_BOX 2

/*
 Consigne de l'étape en cours, ou de la première avant le décollage.
 */
#define DS_TEXT_STEP 0

/*
 Conseil du dernier essai, ou ce qui l'a arrêté ; vide après une réussite.
 */
#define DS_TEXT_ADVICE 1

/*
 Course contre l'ordinateur : voir `add_opponent` et `get_race`. Aucun record.
 */
#define DS_MODE_VERSUS 2

/*
 Course contre l'ordinateur. `seat` : la place concernée, 0 pour le joueur ; `object` :
 `DS_RACE_*` ci-dessous ; `text` : à montrer.
 */
#define DS_EVENT_RACE 18

#define DS_RACE_SIGNAL 0

/*
 Le joueur est remis au départ, et le décompte refait.
 */
#define DS_RACE_FALSE_START 1

/*
 Second faux départ : le joueur continue et sera dernier.
 */
#define DS_RACE_PENALTY 2

/*
 Adversaire absent, en panne ou tombé : la course continue sans lui.
 */
#define DS_RACE_OUT 3

/*
 `data[0]` de `DS_RACE_OUT`, pour dire la raison dans une autre langue que `text`.
 */
#define DS_OUT_OTHER 0

/*
 Tombé après un choc.
 */
#define DS_OUT_CRASHED 1

/*
 Absent au départ : pas prêt à temps, en panne ou refusé par la machine.
 */
#define DS_OUT_NOT_READY 2

/*
 Machine trop lente : plus d'une seconde perdue par cette place.
 */
#define DS_RACE_LATE 4

#define DS_RACE_FINISHED 5

#define DS_RACE_OVER_NEWS 6

/*
 Décollage avant le décompte : le joueur est remis au départ, sans faute.
 */
#define DS_RACE_TOO_EARLY 7

/*
 `DsRace.phase`. Le joueur ou un adversaire n'est pas prêt.
 */
#define DS_RACE_WAITING 0

#define DS_RACE_COUNTDOWN 1

#define DS_RACE_RUNNING 2

#define DS_RACE_OVER 3

#define DS_SEAT_RACING 0

#define DS_SEAT_FINISHED 1

#define DS_SEAT_OUT 2

#define DS_LEVEL_BEGINNER 0

#define DS_LEVEL_MEDIUM 1

#define DS_LEVEL_GOOD 2

/*
 Duel laser contre l'ordinateur : voir `add_opponent` et `get_duel`. Aucun record.
 */
#define DS_MODE_DUEL 4

/*
 Duel. `seat` : la place concernée, 0 pour le joueur ; `object` : `DS_DUEL_*` ci-dessous ;
 `text` : à montrer, parfois vide.
 */
#define DS_EVENT_DUEL 20

/*
 Cette place vient d'être touchée.
 */
#define DS_DUEL_HIT 0

/*
 Cette place repart d'un départ. Le joueur doit armer de nouveau.
 */
#define DS_DUEL_RESPAWN 1

/*
 Cette place a ses quatre hélices comme neuves.
 */
#define DS_DUEL_REPAIRED 2

/*
 `DsDuel.result` est connu.
 */
#define DS_DUEL_OVER 3

/*
 Le duel ne peut pas se jouer ici : `text` dit pourquoi, `data[0]` aussi (`DS_REFUSED_*`). Le vol
 continue, sans duel.
 */
#define DS_DUEL_REFUSED 4

/*
 Cette place est restée posée trop longtemps : l'autre marque un point, sans touche.
 */
#define DS_DUEL_IDLE 5

/*
 `data[0]` de `DS_DUEL_REFUSED`, pour dire la raison dans une autre langue que `text`.
 L'adversaire n'a pas démarré, ou n'est pas prêt après une minute.
 */
#define DS_REFUSED_RIVAL 0

/*
 Le système ne donne pas la priorité temps réel.
 */
#define DS_REFUSED_PRIORITY 1

/*
 Machine trop lente pour deux drones.
 */
#define DS_REFUSED_BUSY 2

/*
 Le drone du joueur n'est pas prêt après une minute.
 */
#define DS_REFUSED_PLAYER 3

/*
 `DsDuel.result`
 */
#define DS_RESULT_NONE 0

#define DS_RESULT_WON 1

#define DS_RESULT_LOST 2

#define DS_RESULT_DRAW 3

/*
 Adversaire perdu : ni victoire, ni défaite.
 */
#define DS_RESULT_NO_RESULT 4

/*
 Voir `DS_DUEL_REFUSED`.
 */
#define DS_RESULT_REFUSED 5

/*
 Largeur du tir, la même pour les deux places.
 */
#define DS_CONE_BEGINNER 0

#define DS_CONE_NORMAL 1

#define DS_CONE_EXPERT 2

/*
 Joueur compris.
 */
#define DS_MAX_RACE_SEATS 4

/*
 Profil, record ou fantôme illisible ou impossible à écrire. `data` : `DS_NOTE_*`.
 */
#define DS_RECORD_NOTE 0

#define DS_RECORD_LAP 1

#define DS_RECORD_THREE_LAPS 2

/*
 Essai d'une leçon enregistré. `data` : réussites parmi les derniers essais, nombre de ces
 essais, essais en tout, 1 si la leçon est terminée.
 */
#define DS_RECORD_TRY 3

/*
 Fichier du profil illisible, remplacé ou mis de côté.
 */
#define DS_NOTE_FILE 0

/*
 Record ou essai impossible à écrire.
 */
#define DS_NOTE_UNSAVED 1

/*
 Temps écarté : disque trop lent.
 */
#define DS_NOTE_SLOW_DISK 2

/*
 Trois tours écartés : simulation ralentie dans l'un d'eux.
 */
#define DS_NOTE_SLOWED 3

/*
 Record gardé, mais sans fantôme.
 */
#define DS_NOTE_NO_GHOST 4

/*
 Radio ou manette changée pendant l'essai d'une leçon.
 */
#define DS_NOTE_DEVICE 5

/*
 Aucun profil, aucun tour, ou record non battu.
 */
#define DS_SAVED_NOTHING 0

#define DS_SAVED_PENDING 1

#define DS_SAVED_WRITTEN 2

#define DS_SAVED_FAILED 3

#define DS_FLIGHT_ACRO 0

#define DS_FLIGHT_ASSISTED 1

#define DS_DEVICE_RADIO 0

#define DS_DEVICE_GAMEPAD 1

/*
 Remet au départ, comme `reset`. Pour quitter un mode : une autre session.
 */
#define DS_COMMAND_RESTART 0

#define DS_PLACE_INSIDE 0

/*
 À avertir : le sol finit bientôt.
 */
#define DS_PLACE_NEAR_EDGE 1

/*
 Tour annulé. Proposer la réapparition : baisser l'interrupteur, ou `DS_COMMAND_RESTART`.
 */
#define DS_PLACE_OUTSIDE 2

/*
 Pourquoi un temps n'est pas classé, en bits. 0 : classé.
 */
#define DS_UNRANKED_SLOWED 1

#define DS_UNRANKED_FROZEN 2

#define DS_UNRANKED_DAMAGE 4

#define DS_UNRANKED_WEATHER 8

#define DS_UNRANKED_WORLD 16

/*
 Ni radio ni manette, ou appareil changé.
 */
#define DS_UNRANKED_DEVICE 32

#define DS_UNRANKED_MODE 64

/*
 Drone modifié, ou non livré avec le jeu.
 */
#define DS_UNRANKED_PHYSICS 128

/*
 Intact ou diminué : le drone peut repartir tel quel.
 */
#define DS_VERDICT_FIT 0

/*
 Hélice sans pale ou batterie éjectée : `mend` suffit.
 */
#define DS_VERDICT_FIELD 1

/*
 Bras rompu, moteur bloqué, châssis cassé ou batterie détruite : il ne revolera pas.
 */
#define DS_VERDICT_GROUNDED 2

/*
 Les chocs n'abîment rien.
 */
#define DS_DAMAGE_OFF 0

/*
 Hélices seulement, et toujours de quoi rentrer.
 */
#define DS_DAMAGE_SIMPLIFIED 1

/*
 Tout casse selon l'énergie du choc, et le drone vole ensuite avec ce qui lui reste : une
 hélice perdue le fait tomber. Seuils estimés, non calés.
 */
#define DS_DAMAGE_REALISTIC 2

#define DS_BATTERY_OK 0

#define DS_BATTERY_LOW 1

#define DS_BATTERY_LAND 2

#define DS_BATTERY_EMPTY 3

#define DS_PRIORITY_NORMAL 0

#define DS_PRIORITY_NICE 1

#define DS_PRIORITY_REALTIME 2

/*
 Au départ : comme une radio débranchée.
 */
#define DS_INPUT_NONE 0

/*
 Radio ou manette choisie par `choose_device`, sinon la seule branchée. Une radio est réservée au jeu dès ce moment ; une
 manette reste lisible, car elle sert aussi aux menus.
 */
#define DS_INPUT_RADIO 1

/*
 Voies données par `set_channels` : clavier ou essai.
 */
#define DS_INPUT_CALLER 2

/*
 Comme `DS_INPUT_CALLER`, mais compté comme une radio : un tour peut être classé. Pour les
 vols d'essai ; le jeu livré ne doit jamais la choisir.
 */
#define DS_INPUT_TEST_RADIO 3

#define DS_OWNER_MENU 0

#define DS_OWNER_DRONE 1

#define DS_REFUSAL_NONE 0

#define DS_REFUSAL_NO_DEVICE 1

#define DS_REFUSAL_ARM_SWITCH 2

/*
 Remettre les gaz où ils étaient avant la pause.
 */
#define DS_REFUSAL_THROTTLE 3

#define DS_ARM_FREE 0

#define DS_ARM_FORCED_OFF 1

/*
 L'interrupteur doit repasser en bas.
 */
#define DS_ARM_SWITCH_LOW_FIRST 2

#define DS_ARM_THROTTLE_NOT_LOW 3

#define DS_RESUME_NONE 0

#define DS_RESUME_NO_DEVICE 1

/*
 Remettre les gaz où ils étaient avant la pause.
 */
#define DS_RESUME_THROTTLE 2

/*
 Drone désarmé par le jeu ou un débranchement : baisser l'interrupteur d'armement.
 */
#define DS_RESUME_ARM_SWITCH 3

/*
 Remettre roulis, tangage et lacet au centre.
 */
#define DS_RESUME_STICKS 4

/*
 Branché, mais le système refuse son ouverture.
 */
#define DS_DEVICE_UNREADABLE 0

/*
 Lu avec un réglage par défaut : à étalonner si c'est une radio.
 */
#define DS_DEVICE_DEFAULT 1

#define DS_DEVICE_CALIBRATED 2

/*
 Commence l'étalonnage de l'appareil lu.
 */
#define DS_CONTROL_START 0

#define DS_CONTROL_CONFIRM 1

/*
 Étape facultative seulement.
 */
#define DS_CONTROL_SKIP 2

/*
 À `DS_STEP_DONE` : rien n'est écrit avant.
 */
#define DS_CONTROL_SAVE 3

#define DS_CONTROL_CANCEL 4

/*
 `value` : 0 roulis, 1 tangage, 2 gaz, 3 lacet. Enregistré aussitôt.
 */
#define DS_CONTROL_INVERT 5

/*
 `value` : zone morte d'une manette, en %. Enregistrée aussitôt.
 */
#define DS_CONTROL_DEADZONE 6

/*
 `value` : mode de manches d'une manette, de 1 à 4. Enregistré aussitôt.
 */
#define DS_CONTROL_MODE 7

#define DS_STEP_REST 0

#define DS_STEP_EXTREMES 1

#define DS_STEP_THROTTLE 2

#define DS_STEP_YAW 3

#define DS_STEP_PITCH 4

#define DS_STEP_ROLL 5

#define DS_STEP_ARM 6

#define DS_STEP_ANGLE 7

#define DS_STEP_PAUSE 8

#define DS_STEP_RESPAWN 9

#define DS_STEP_DONE 10

/*
 Dernier geste refusé.
 */
#define DS_GESTURE_OK 0

#define DS_GESTURE_NOTHING 1

#define DS_GESTURE_TRAVEL 2

#define DS_GESTURE_NONE 3

#define DS_GESTURE_SEVERAL 4

#define DS_GESTURE_NOT_BACK 5

#define DS_GESTURE_OFF_CENTER 6

#define DS_GESTURE_ARM_HIGH 7

/*
 Appareil débranché : tout a repris au début.
 */
#define DS_GESTURE_UNPLUGGED 8

#define DS_NOTE_NONE 0

/*
 L'appareil choisi n'est pas branché.
 */
#define DS_NOTE_ABSENT 1

/*
 Plusieurs appareils branchés, aucun choisi.
 */
#define DS_NOTE_SEVERAL 2

/*
 Deux appareils du même modèle.
 */
#define DS_NOTE_TWINS 3

/*
 Le système refuse la lecture de l'appareil.
 */
#define DS_NOTE_UNREADABLE 4

/*
 Étalonnage enregistré abîmé, ou d'un autre appareil.
 */
#define DS_NOTE_BAD_CALIBRATION 5

/*
 Moins de quatre axes de manches.
 */
#define DS_NOTE_NO_STICKS 6

/*
 Étalonnage non enregistré.
 */
#define DS_NOTE_NOT_SAVED 7

/*
 Radio jamais étalonnée : ses axes ne sont pas connus.
 */
#define DS_NOTE_CALIBRATE_FIRST 8

/*
 La liste des appareils ne se lit pas.
 */
#define DS_NOTE_SEARCH 9

/*
 Nœuds rendus en un appel de `package_roofs`.
 */
#define DS_MAX_ROOFS 4000000

/*
 Points lus en un appel de `sample_wind`.
 */
#define DS_MAX_WIND_POINTS 256

/*
 Rien ne dit si un logiciel est relié à Betaflight.
 */
#define DS_APP_UNKNOWN 0

#define DS_APP_FREE 1

#define DS_APP_CONNECTED 2

#define DS_GATE 0

/*
 Drapeau : `side` dit de quel côté passer.
 */
#define DS_GATE_FLAG 1

/*
 Haie : passer au-dessus.
 */
#define DS_GATE_HURDLE 2

#define DS_SIDE_NONE 0

#define DS_SIDE_LEFT 1

#define DS_SIDE_RIGHT 2

/*
 Fichiers présents, de la bonne taille. Les empreintes ne sont pas encore contrôlées : elles
 le sont par `choose_vehicle` et `open_map`, qui peuvent donc refuser ce contenu.
 */
#define DS_CONTENT_AVAILABLE 0

/*
 Il manque un fichier.
 */
#define DS_CONTENT_MISSING 1

/*
 Mal écrit, mal signé, ou que ce jeu n'accepte pas. Réinstaller n'y change rien.
 */
#define DS_CONTENT_REFUSED 2

/*
 Un fichier a changé ou est en trop : à réinstaller.
 */
#define DS_CONTENT_DAMAGED 3

/*
 Signée par une clé du jeu.
 */
#define DS_EXTENSION_OFFICIAL 0

/*
 Personne ne l'a vérifiée.
 */
#define DS_EXTENSION_COMMUNITY 1

/*
 Refusée : rien ne dit qui l'a faite.
 */
#define DS_EXTENSION_UNKNOWN 2

/*
 Relit les réglages.
 */
#define DS_TUNER_READ 0

/*
 Réglages d'origine du drone. Marche aussi quand rien n'a pu être lu.
 */
#define DS_TUNER_RESET 1

/*
 `value` : numéro d'une version gardée.
 */
#define DS_TUNER_RESTORE 2

/*
 Remet les seuls réglages sans lesquels le drone ne vole pas juste.
 */
#define DS_TUNER_REPAIR 3

/*
 `drone_prepared` : aucun réglage Betaflight pour ce drone.
 */
#define DS_PREPARED_NEVER 0

#define DS_PREPARED_READY 1

/*
 Montage du joueur : des pièces ont changé depuis la dernière lecture par `open_tuner`.
 */
#define DS_PREPARED_CHANGED 2

/*
 Fichier abîmé ou d'une autre version de Betaflight : `start` le refusera.
 */
#define DS_PREPARED_DAMAGED 3

/*
 Montage du joueur : rien ne dit avec quelles pièces ces réglages ont été faits.
 */
#define DS_PREPARED_UNKNOWN 4

/*
 Dernière demande refusée : le fichier du pilote n'a pas changé.
 */
#define DS_TUNING_OK 0

/*
 `name` : `value`, au lieu de `min` à `max`.
 */
#define DS_TUNING_OUT_OF_RANGE 1

/*
 Le type de rates change, mais pas ses nombres.
 */
#define DS_TUNING_OTHER_TYPE 2

#define DS_TUNING_ANGLE_SWITCH 3

/*
 Interrupteur Angle sur la voie qui arme.
 */
#define DS_TUNING_ANGLE_ON_ARM 4

/*
 Plus de place dans Betaflight pour l'interrupteur Angle.
 */
#define DS_TUNING_NO_FREE_RANGE 5

/*
 Fichier de réglages abîmé, ou d'une autre version de Betaflight.
 */
#define DS_TUNING_DAMAGED 6

/*
 Réglage requis à réparer : `DS_TUNER_REPAIR`.
 */
#define DS_TUNING_REQUIRED 7

/*
 L'armement n'est pas sur AUX1 en position haute : `DS_TUNER_RESET`.
 */
#define DS_TUNING_ARM 8

/*
 Réglages changés hors du jeu entre-temps, ou version disparue ; ils viennent d'être relus.
 */
#define DS_TUNING_CHANGED 9

/*
 Un autre jeu ou Betaflight est ouvert.
 */
#define DS_TUNING_IN_USE 10

/*
 Betaflight n'a pas gardé `name`.
 */
#define DS_TUNING_NOT_KEPT 11

/*
 Betaflight ne démarre pas, ne répond pas ou refuse la configuration.
 */
#define DS_TUNING_BETAFLIGHT 12

/*
 Fichier ou dossier illisible.
 */
#define DS_TUNING_FILES 13

/*
 Le programme Betaflight est absent.
 */
#define DS_TUNING_MISSING 14

/*
 Il manque à la version choisie un réglage nécessaire au vol ; les réglages en place sont bons.
 */
#define DS_TUNING_UNFIT_VERSION 15

/*
 Betaflight n'a pas pu être isolé, et `DRONE_RESEAU=isole` interdit d'ouvrir ses ports.
 */
#define DS_TUNING_NETWORK 16

/*
 Montage jamais vérifié en vol automatique.
 */
#define DS_CHECK_NEVER 0

/*
 Il vole avec Betaflight, en simulation. Ne dit rien d'un vrai drone.
 */
#define DS_CHECK_FLOWN 1

/*
 Dernière vérification ratée : il peut mal voler.
 */
#define DS_CHECK_FAILED 2

/*
 Garde le brouillon, puis fabrique ses fichiers. Refusé si le montage est impossible.
 */
#define DS_WORKSHOP_KEEP 0

/*
 Fait voler le montage gardé par Betaflight, une à deux minutes.
 */
#define DS_WORKSHOP_VALIDATE 1

/*
 Arrête ce vol. Accepté pendant une demande ; sans vol, sans effet.
 */
#define DS_WORKSHOP_STOP 2

#define DS_WORKSHOP_OK 0

/*
 Montage impossible : voir `findings`. Rien n'est écrit.
 */
#define DS_WORKSHOP_IMPOSSIBLE 1

/*
 Fiche changée hors du jeu : la voici, le brouillon est perdu.
 */
#define DS_WORKSHOP_CONFLICT 2

/*
 À garder d'abord.
 */
#define DS_WORKSHOP_NOT_KEPT 3

/*
 Vol automatique raté : voir `failed`.
 */
#define DS_WORKSHOP_FAILED 4

/*
 Le système ne permet pas d'isoler le vol automatique.
 */
#define DS_WORKSHOP_NO_ISOLATION 5

/*
 Betaflight ou le programme de vol est absent, ou ne démarre pas.
 */
#define DS_WORKSHOP_NO_PROGRAM 6

/*
 Arrêté sur demande ; le résultat d'avant reste.
 */
#define DS_WORKSHOP_STOPPED 7

/*
 Trop long, arrêté ; le résultat d'avant reste.
 */
#define DS_WORKSHOP_TIMEOUT 8

/*
 Un autre programme se sert de l'atelier.
 */
#define DS_WORKSHOP_BUSY 9

/*
 Trop de drones, ou trop de révisions de celui-ci.
 */
#define DS_WORKSHOP_LIMIT 10

/*
 Pièce ou fiche absente, abîmée ou incomplète.
 */
#define DS_WORKSHOP_PART 11

/*
 Fichier ou dossier que le système refuse.
 */
#define DS_WORKSHOP_FILES 12

/*
 Erreur interne ; la demande suivante repart.
 */
#define DS_WORKSHOP_INTERNAL 13

/*
 Hélices, moteurs, batterie : ordre de `parts` et de `part_counts`.
 */
#define DS_WORKSHOP_PROP 0

#define DS_WORKSHOP_MOTOR 1

#define DS_WORKSHOP_BATTERY 2

/*
 Pièce laissée comme elle est, ou inconnue : mélange, ou fiche absente.
 */
#define DS_WORKSHOP_SAME UINT32_MAX

/*
 Hélices qui se touchent, en mm. `value` puis `limit` sont dans l'unité dite ici.
 */
#define DS_FINDING_PROPS_TOUCH 1

/*
 Hélice qui touche une pièce, en mm.
 */
#define DS_FINDING_PROP_HITS 2

/*
 Fixation différente de celle du châssis, en mm.
 */
#define DS_FINDING_MOUNT 3

/*
 Trop d'éléments de batterie.
 */
#define DS_FINDING_VOLTAGE 4

/*
 Moteur incliné, en degrés.
 */
#define DS_FINDING_TILTED 5

/*
 Poussée trop faible, en fois le poids.
 */
#define DS_FINDING_THRUST 6

/*
 Trop de gaz pour tenir en l'air, en %.
 */
#define DS_FINDING_HOVER 7

/*
 Masse de batterie douteuse, en g par élément et par Ah.
 */
#define DS_FINDING_BATTERY_MASS 8

/*
 Trop de courant, en A.
 */
#define DS_FINDING_MOTOR_CURRENT 9

#define DS_FINDING_ESC_CURRENT 10

#define DS_FINDING_BATTERY_CURRENT 11

/*
 Équilibre décalé, en mm.
 */
#define DS_FINDING_BALANCE 12

/*
 Bout de pale trop rapide, en Mach.
 */
#define DS_FINDING_MACH 13

/*
 Hélice sans essai, déduite d'une voisine. Sans valeur.
 */
#define DS_FINDING_PROP_UNTESTED 14

/*
 Drone caréné, effet de l'anneau non calculé. Sans valeur.
 */
#define DS_FINDING_DUCTED 15

/*
 Deux pièces qui se traversent, en mm.
 */
#define DS_FINDING_PARTS_CROSS 16

/*
 Hélice sans essai, ni voisine assez proche : rien n'est calculé. Sans valeur.
 */
#define DS_FINDING_NO_BENCH 17

/*
 Provenance la plus faible des valeurs employées.
 */
#define DS_SOURCE_SUPPOSED 0

#define DS_SOURCE_TO_CALIBRATE 1

#define DS_SOURCE_COMPUTED 2

/*
 Les quatre moteurs en carré.
 */
#define DS_LAYOUT_X 0

/*
 Plus long que large.
 */
#define DS_LAYOUT_STRETCHED_X 1

/*
 Bras avant écartés, hors de la vue de la caméra.
 */
#define DS_LAYOUT_DEAD_CAT 2

/*
 Moteurs posés autrement : seule une autre disposition les déplace. Ne se demande pas.
 */
#define DS_LAYOUT_OTHER 3

/*
 Châssis sans mesures de bras : ses moteurs ne bougent pas. Ne se demande pas.
 */
#define DS_LAYOUT_FIXED 4

/*
 Matière d'un triangle : le thème choisit la couleur.
 */
#define DS_ROLE_CARBON 0

#define DS_ROLE_METAL 1

#define DS_ROLE_COPPER 2

#define DS_ROLE_PLASTIC 3

#define DS_ROLE_BOARD 4

#define DS_ROLE_CHIP 5

#define DS_ROLE_WRAP 6

#define DS_ROLE_LENS 7

/*
 Base et extensions ouvertes. Ne change plus ensuite.
 */
typedef struct DsCatalog DsCatalog;

typedef struct DsControls DsControls;

/*
 Archives trouvées dans un dossier. Ne change plus ensuite.
 */
typedef struct DsOffers DsOffers;

/*
 Les tableaux montrés pointent dans `package`, qui ne change plus.
 */
typedef struct DsPackage DsPackage;

/*
 Une session de jeu, avec un seul drone dans cette version.
 */
typedef struct DsSession DsSession;

typedef struct DsTuner DsTuner;

typedef struct DsWorkshop DsWorkshop;

typedef struct DsEnvironment {
  double gravity;
  /*
   Densité de l'air, kg/m³ ; 0 dans le vide.
   */
  double rho;
  double sound_speed;
  double battery_r_factor;
  double thin_air_factor;
  double wind_mps[3];
} DsEnvironment;

typedef struct DsSeatState {
  /*
   Numéro du pas de 1 ms.
   */
  uint64_t step;
  double time_s;
  uint32_t phase;
  /*
   0 : Betaflight n'a encore rien dit, `armed` et la suite ne valent rien.
   */
  uint32_t has_report;
  double position_m[3];
  /*
   Du corps (x avant, y gauche, z haut) vers le monde.
   */
  double attitude_wxyz[4];
  double velocity_mps[3];
  /*
   Ordre Betaflight : arrière droit, avant droit, arrière gauche, avant gauche.
   */
  double rotor_rad_s[4];
  double battery_v;
  double current_a;
  double used_mah;
  uint32_t battery_alert;
  uint32_t armed;
  uint32_t angle_mode;
  /*
   Bits de Betaflight ; 0 : rien n'empêche d'armer.
   */
  uint32_t arming_blocks;
  /*
   0 : radio débranchée.
   */
  uint32_t has_channels;
  uint32_t sim_priority;
  uint32_t fc_priority;
  /*
   µs, ordre AETR puis auxiliaires.
   */
  uint16_t channels[16];
  /*
   0 : la simulation s'est arrêtée.
   */
  uint32_t running;
  /*
   Temps vécu par la météo : il ne passe qu'en vol. 0 sans météo.
   */
  double weather_time_s;
} DsSeatState;

typedef struct DsEvent {
  uint64_t step;
  uint32_t kind;
  uint32_t seat;
  uint64_t object;
  double data[8];
  /*
   Message à montrer, en français, UTF-8.
   */
  uint8_t text[256];
} DsEvent;

/*
 Depuis le départ, pauses exclues.
 */
typedef struct DsStats {
  uint64_t steps;
  uint64_t replies;
  uint64_t worst_second_replies;
  uint64_t late_steps;
  uint64_t slowdowns;
  double wake_p50_us;
  double wake_p99_us;
  double wake_max_us;
  double compute_p50_us;
  double compute_p99_us;
  uint64_t max_gap_steps;
  uint64_t long_gaps;
  uint64_t events_lost;
} DsStats;

typedef struct DsRadioState {
  uint32_t connected;
  uint32_t access_denied;
  /*
   0 : le moteur du jeu lit aussi cet appareil. Normal pour une manette.
   */
  uint32_t grabbed;
  /*
   Manette de jeu : moins précise qu'une radio.
   */
  uint32_t gamepad;
  uint32_t owner;
  uint32_t owner_pending;
  uint32_t owner_refusal;
  uint32_t arm_block;
  uint32_t has_channels;
  uint16_t channels[16];
  /*
   Gaz du pilote, en µs, même au menu ; 0 : inconnus.
   */
  uint32_t throttle_us;
  /*
   Pause en vol : où remettre les gaz avant de reprendre ; 0 : rien à réaligner.
   */
  uint32_t held_throttle_us;
  uint8_t name[128];
  /*
   Valeurs brutes, par code d'axe Linux.
   */
  int32_t raw_axes[64];
  /*
   `DS_RESUME_*` : ce qui manque pour reprendre un vol en pause. `set_input_owner` ne
   contrôle que les gaz et l'interrupteur.
   */
  uint32_t resume_block;
  /*
   1 : reprendre maintenant couperait les moteurs en l'air.
   */
  uint32_t resume_disarms;
  /*
   Appuis comptés sur les interrupteurs Pause et Réapparition de l'étalonnage. Repartent de
   zéro au branchement.
   */
  uint32_t pause_presses;
  uint32_t respawn_presses;
  /*
   Mode de manches d'une manette, de 1 à 4 ; 0 pour une radio, ou une autre disposition.
   */
  uint32_t stick_mode;
} DsRadioState;

typedef struct DsMaterial {
  double restitution;
  double friction;
} DsMaterial;

/*
 Maillage dans son repère local, en mètres ; triangles antihoraires vus de l'extérieur.
 */
typedef struct DsMesh {
  /*
   Nom montré en cas de refus.
   */
  const char *name;
  /*
   x, y, z de chaque sommet.
   */
  const float *vertices;
  /*
   Trois rangs de sommets par triangle.
   */
  const uint32_t *triangles;
  uint32_t vertex_count;
  uint32_t triangle_count;
  /*
   Rang du matériau.
   */
  uint32_t material;
  uint32_t reserved;
} DsMesh;

typedef struct DsInstance {
  uint64_t object_id;
  double position_m[3];
  double rotation_wxyz[4];
  double scale;
  /*
   Rang du maillage.
   */
  uint32_t mesh;
  uint32_t reserved;
} DsInstance;

/*
 Câble ou poteau.
 */
typedef struct DsCapsule {
  double ends_m[2][3];
  double radius_m;
  uint64_t object_id;
  uint32_t material;
  uint32_t reserved;
} DsCapsule;

typedef struct DsGate {
  /*
   Unique dans le parcours.
   */
  const char *id;
  double center_m[3];
  /*
   Depuis l'est, sens antihoraire.
   */
  double azimuth_deg;
  double tilt_deg;
  double width_m;
  double height_m;
  uint32_t kind;
  uint32_t side;
} DsGate;

typedef struct DsPass {
  /*
   Rang du portique.
   */
  uint32_t gate;
  /*
   1 dans le sens de l'azimut, 0 dans l'autre.
   */
  uint32_t forward;
} DsPass;

/*
 Décor et parcours à écrire.
 */
typedef struct DsMap {
  const struct DsMaterial *materials;
  const struct DsMesh *meshes;
  const struct DsInstance *instances;
  const struct DsCapsule *capsules;
  const struct DsGate *gates;
  const struct DsPass *passes;
  double start_m[3];
  double start_azimuth_deg;
  uint32_t material_count;
  uint32_t mesh_count;
  uint32_t instance_count;
  uint32_t capsule_count;
  uint32_t gate_count;
  uint32_t pass_count;
  /*
   Rang du passage qui sert de ligne de chronométrage.
   */
  uint32_t finish;
  /*
   0 : carte de vol libre, sans passage. Ni course ni contre-la-montre.
   */
  uint32_t laps;
} DsMap;

/*
 Contenu d'un paquet, valable jusqu'à `close_package`.
 */
typedef struct DsPackageView {
  struct DsMap map;
  /*
   À donner tels quels à `load_map`, avec `map_hash`.
   */
  const uint8_t *dscol;
  uintptr_t dscol_len;
  const uint8_t *course;
  uintptr_t course_len;
  uint8_t map_hash[32];
  const char *content_id;
  /*
   Vide si la carte n'est pas publiée.
   */
  const char *version;
  /*
   Toujours 0 : le contrôle d'une carte vaut pour un seul drone, et le drone choisi n'est pas
   connu ici.
   */
  uint32_t validated;
  uint32_t reserved;
} DsPackageView;

typedef struct DsDamage {
  /*
   Réglage du vol en cours.
   */
  uint32_t level;
  /*
   Pales par hélice.
   */
  uint32_t blade_count;
  /*
   Fraction manquante par rotor, puis par pale. 1 : pale perdue.
   */
  double blade_missing[4][4];
  /*
   Usure par rotor, de 0 à 1. 1 : moteur bloqué.
   */
  double motor[4];
  /*
   1 : bras rompu.
   */
  double arm[4];
  /*
   1 : châssis cassé.
   */
  double frame;
  /*
   Éléments de la batterie. 1 : batterie détruite.
   */
  double cells;
  /*
   1 : batterie éjectée.
   */
  double strap;
  /*
   `DS_VERDICT_*`.
   */
  uint32_t verdict;
  /*
   Posé, arrêté et penché de plus de 25°, où Betaflight refuse d'armer avec son réglage par
   défaut : 1 s'il est désarmé, `upright` peut le retourner ; 2 s'il est encore armé, il faut
   d'abord désarmer. 0 sinon, et toujours en vol.
   */
  uint32_t overturned;
} DsDamage;

/*
 Un texte entier, en UTF-8, terminé par un zéro.
 */
typedef struct DsText {
  uint8_t fr[256];
  uint8_t en[256];
} DsText;

/*
 Drone choisi, lu dans sa fiche. Repère du corps : x devant, y à gauche, z en haut.
 */
typedef struct DsVehicle {
  double camera_pos_m[3];
  /*
   Vers le haut, en radians. En duel, celle du mode : l'axe du tir est le centre de l'image.
   */
  double camera_tilt_rad;
  /*
   Champ horizontal, en radians.
   */
  double camera_fov_rad;
  /*
   Plus petite sphère centrée sur le drone qui le contient, hélices comprises.
   */
  double diameter_m;
  /*
   Régime des moteurs en stationnaire, sur Terre, au niveau de la mer.
   */
  double hover_rad_s;
  /*
   0 : la fiche ne décrit pas la solidité, `set_damage` reste à `DS_DAMAGE_OFF`.
   */
  uint32_t can_be_damaged;
  uint32_t cells;
  /*
   Batterie comprise.
   */
  double mass_kg;
} DsVehicle;

/*
 Un contenu d'une extension.
 */
typedef struct DsContent {
  /*
   Identifiant complet : « extension/nom ».
   */
  const char *id;
  /*
   « drone », « map », « weather », « mode » ou « lesson ». Ignorer un genre inconnu.
   */
  const char *kind;
  const char *title_fr;
  const char *title_en;
  /*
   Version de l'extension.
   */
  const char *version;
  /*
   Explication de `state`, vide pour un contenu disponible.
   */
  const char *problem;
  /*
   `DS_CONTENT_*`, vu à l'ouverture du catalogue.
   */
  uint32_t state;
  /*
   1 si l'extension déclare le drone comparé à de vrais vols. 0 : « non calé ».
   */
  uint32_t calibrated;
  /*
   Ambiances d'une carte : « clear », « overcast », « evening » ou « night », la première par défaut.
   Nul si `look_count` vaut 0 : temps clair. Ignorer un nom inconnu.
   */
  const char *const *looks;
  uint32_t look_count;
  /*
   1 si personne n'a vérifié son extension : à dire partout où le contenu se choisit.
   */
  uint32_t community;
  /*
   `DS_CHECK_*` d'un drone « local/ », vu à l'ouverture. `DS_CHECK_FAILED` : à rappeler avant
   le vol.
   */
  uint32_t check;
  uint32_t reserved;
  /*
   Carte : identifiant complet du drone conseillé, vide sinon. Il peut manquer au catalogue.
   */
  const char *drone;
} DsContent;

/*
 Contenus de la base, puis de chaque extension du joueur, dans leur ordre, puis les drones de
 l'atelier, « local/nom » : même titre dans les deux langues, version vide. Valables jusqu'à `close_catalog`.
 */
typedef struct DsCatalogView {
  const struct DsContent *contents;
  uint32_t count;
  uint32_t reserved;
} DsCatalogView;

/*
 Météo du vol en cours, ou choisie avant `start`.
 */
typedef struct DsWeather {
  uint64_t seed;
  /*
   À 10 m de haut, hors rafale, abri compris.
   */
  double wind_mps;
  /*
   D'où vient le vent, depuis le nord, sens horaire.
   */
  double wind_from_deg;
  /*
   Vent et rafale ensemble, abri compris.
   */
  double gust_mps;
  /*
   Air du vol : celui de la météo, ou celui du milieu.
   */
  double rho;
  double sound_speed;
  /*
   Soleil : à lire seulement si `has_sun` vaut 1.
   */
  double sun_elevation_deg;
  /*
   Depuis le nord, sens horaire.
   */
  double sun_azimuth_deg;
  double visibility_m;
  /*
   De 0 à 1 ; à lire seulement si `has_cloud_cover` vaut 1.
   */
  double cloud_cover;
  /*
   Facteur sur la turbulence théorique : constantes publiées, non calée.
   */
  double turbulence;
  /*
   0 : à l'air libre ; 1 : aucun vent.
   */
  double shelter;
  /*
   Équivalent en eau, en mm/h. Image seulement : la pluie ne change pas le vol.
   */
  double precipitation_mm_h;
  /*
   1 si la météo écrit son soleil. 0 : garder celui de la carte.
   */
  uint32_t has_sun;
  /*
   1 si la météo écrit ses nuages. 0 : garder le ciel de la carte.
   */
  uint32_t has_cloud_cover;
  /*
   `DS_OBSTACLES_*`
   */
  uint32_t obstacles;
  /*
   `DS_PRECIPITATION_*`
   */
  uint32_t precipitation;
  /*
   1 : le drone part d'une maison fermée. Aucun vent n'y entre : ne parler ni de lui, ni du
   dehors.
   */
  uint32_t closed;
  uint32_t reserved;
} DsWeather;

/*
 Mode de jeu en cours. Meilleurs temps, écart et dernier tour suivent `poll_events`.
 */
typedef struct DsGameState {
  /*
   `DS_MODE_*`
   */
  uint32_t kind;
  /*
   1 : lever l'interrupteur armera.
   */
  uint32_t ready;
  uint32_t lap_running;
  /*
   Tours finis depuis la dernière réapparition.
   */
  uint32_t laps;
  /*
   Temps du tour en cours, au même instant que `sample` avec ce retard.
   */
  uint64_t lap_ns;
  /*
   0 : aucun. Meilleurs temps de cette session, sans ceux d'une simulation ralentie ; oubliés
   si la météo, le milieu ou les dégâts changent.
   */
  uint64_t last_lap_ns;
  uint64_t best_lap_ns;
  /*
   Trois tours qui se suivent.
   */
  uint64_t best_three_ns;
  /*
   Au dernier portique, contre le meilleur tour ; à lire seulement si `has_delta` vaut 1.
   */
  int64_t delta_ns;
  uint32_t has_delta;
  /*
   Rang du portique attendu ; `UINT32_MAX` : aucun.
   */
  uint32_t next_gate;
  /*
   1 dans le sens de son azimut.
   */
  uint32_t next_forward;
  /*
   `DS_UNRANKED_*` du tour en cours, ou du prochain.
   */
  uint32_t unranked;
  uint32_t crashes;
  /*
   Rang du passage qui a le plus coûté au dernier tour ; `UINT32_MAX` : aucun.
   */
  uint32_t worst_pass;
  /*
   `DS_PLACE_*`
   */
  uint32_t place;
  /*
   Une aide au pilotage est active.
   */
  uint32_t assisted;
  /*
   Depuis le premier décollage, drone armé.
   */
  double flight_s;
  double max_speed_mps;
  /*
   0 : aucun. Records du profil pour les conditions du tour en cours ou du dernier.
   */
  uint64_t record_lap_ns;
  uint64_t record_three_ns;
  /*
   À lire seulement si `has_ghost` vaut 1, au même instant que `sample` avec ce retard.
   */
  double ghost_position_m[3];
  double ghost_attitude_wxyz[4];
  uint32_t has_ghost;
  /*
   `DS_SAVED_*` : écriture du dernier tour.
   */
  uint32_t saved;
  /*
   Rang de l'étape de l'essai en cours ; `UINT32_MAX` : pas décollé, essai fini, ou pas une
   leçon.
   */
  uint32_t lesson_step;
  /*
   Étapes de la leçon ; 0 : ce n'en est pas une.
   */
  uint32_t lesson_steps;
  /*
   1 : aucun essai ne partira avant que le pilote change de mode de vol.
   */
  uint32_t wrong_flight;
  /*
   `DS_UNRANKED_*` refusées en leçon : aucun essai ne partira.
   */
  uint32_t lesson_refused;
  /*
   1 : décollé avant que tout soit prêt ; l'essai ne partira qu'après s'être posé et désarmé.
   */
  uint32_t lesson_land;
  uint32_t reserved;
} DsGameState;

/*
 Choix du joueur, comme pour `load_mode`, `open_map`, `choose_vehicle`, `load_weather` et
 `set_damage`.
 */
typedef struct DsRecordQuery {
  const char *mode;
  const char *map;
  const char *drone;
  /*
   NULL : aucune.
   */
  const char *weather;
  /*
   NULL : graine de la météo.
   */
  const uint64_t *seed;
  double shelter;
  /*
   `DS_DAMAGE_*`
   */
  uint32_t damage;
  uint32_t reserved;
  /*
   NULL : la Terre. Sinon, `drone` est celui que ce monde impose.
   */
  const char *world;
} DsRecordQuery;

/*
 Records d'un pilotage. Temps à 0 : aucun.
 */
typedef struct DsRecord {
  uint64_t lap_ns;
  uint64_t three_ns;
  /*
   Date du plus récent des deux, en secondes depuis 1970.
   */
  int64_t unix_s;
  /*
   `DS_FLIGHT_*`
   */
  uint32_t flight;
  /*
   `DS_DEVICE_*`
   */
  uint32_t device;
  uint32_t ranked;
  /*
   Le meilleur tour a un fantôme.
   */
  uint32_t has_ghost;
} DsRecord;

typedef struct DsDevice {
  /*
   À garder dans les réglages du joueur, et à rendre à `choose_device`.
   */
  uint8_t key[176];
  uint8_t name[128];
  uint32_t gamepad;
  /*
   `DS_DEVICE_UNREADABLE`, `_DEFAULT` ou `_CALIBRATED`.
   */
  uint32_t state;
} DsDevice;

typedef struct DsControlsView {
  /*
   Les huit premiers.
   */
  struct DsDevice devices[8];
  uint32_t device_count;
  /*
   Rang de l'appareil lu ; `UINT32_MAX` : aucun, `note` dit pourquoi si un appareil est là.
   */
  uint32_t used;
  uint32_t has_sticks;
  /*
   Roulis, tangage, gaz, lacet, étalonnés, en millièmes : -1000 à 1000, gaz de 0 à 1000.
   */
  int32_t sticks[4];
  uint32_t inverted[4];
  uint32_t deadzone_percent;
  /*
   Mode de manches d'une manette, de 1 à 4 ; 0 pour une radio, ou une autre disposition.
   */
  uint32_t stick_mode;
  /*
   Manette : manche gauche (droite, haut) puis manche droit, là où sont les doigts, en millièmes.
   */
  int32_t hands[4];
  /*
   Armement, puis mode Angle : bouton du noyau Linux, ou `UINT32_MAX` (interrupteur, ou rien).
   */
  uint32_t buttons[2];
  /*
   Les mêmes, tenus ou levés en ce moment.
   */
  uint32_t held[2];
  uint32_t wizard_active;
  /*
   `DS_STEP_*`
   */
  uint32_t wizard_step;
  uint32_t wizard_optional;
  /*
   `DS_GESTURE_*`
   */
  uint32_t wizard_error;
  /*
   Enregistrements réussis depuis l'ouverture.
   */
  uint32_t saves;
  /*
   `DS_NOTE_*` : problème à dire au joueur, dans sa langue.
   */
  uint32_t note;
  /*
   Le même en détail, pour le journal seulement : il peut porter un chemin de la machine.
   */
  uint8_t detail[256];
} DsControlsView;

typedef struct DsTuningVersion {
  /*
   Date Unix en secondes, 0 si elle n'est pas connue.
   */
  uint64_t unix_s;
  uint32_t number;
  /*
   0 inconnue, 1 changée hors du jeu, 2 réglage, 3 réparation, 4 reprise, 5 origine,
   6 copie, 7 logiciel Betaflight.
   */
  uint32_t reason;
} DsTuningVersion;

/*
 Réglages du pilote, dans les unités de Betaflight.
 */
typedef struct DsTuning {
  /*
   0 Betaflight, 1 Raceflight, 2 Kiss, 3 Actual, 4 Quick.
   */
  uint32_t rates_type;
  /*
   Roulis, tangage, lacet : RC rate, super rate, expo, et la limite en °/s, rarement
   atteinte. Le sens des trois premiers dépend du type.
   */
  uint32_t axes[3][4];
  /*
   Inclinaison maximale en mode Angle, °.
   */
  uint32_t angle_limit;
  uint32_t angle_gain;
  /*
   0 aucune limite de gaz, 1 course réduite, 2 coupée au-dessus.
   */
  uint32_t throttle_type;
  uint32_t throttle_percent;
  /*
   2 pour AUX2 ; 0 : jamais en mode Angle.
   */
  uint32_t angle_aux;
  uint32_t angle_min_us;
  uint32_t angle_max_us;
} DsTuning;

typedef struct DsTunerView {
  /*
   Les plus récentes d'abord.
   */
  struct DsTuningVersion versions[8];
  uint32_t version_count;
  /*
   Une demande est en cours : la suivante est refusée.
   */
  uint32_t busy;
  uint32_t has_tuning;
  struct DsTuning tuning;
  /*
   `DS_TUNING_*`, jamais de phrase : elle pourrait porter un chemin de la machine.
   */
  uint32_t problem;
  uint32_t value;
  uint32_t min;
  uint32_t max;
  /*
   Changements réussis depuis l'ouverture.
   */
  uint32_t done;
  /*
   Nom d'un réglage dans Betaflight, ou vide.
   */
  uint8_t name[32];
  /*
   1 : Betaflight n'a pas pu être isolé. Tout le réseau local peut le joindre pendant une
   demande : à dire au joueur.
   */
  uint32_t open_network;
} DsTunerView;

/*
 Une extension du joueur, ou celle d'une archive trouvée. Refusée, elle n'a ni titre, ni auteur,
 ni contenu. Titres et auteur viennent d'un inconnu : 80 caractères au plus, sans caractère
 caché, à afficher sans mise en forme.
 */
typedef struct DsExtension {
  /*
   Vide pour une archive refusée.
   */
  const char *id;
  const char *title_fr;
  const char *title_en;
  const char *author;
  const char *version;
  /*
   Version où `restore_extension` peut revenir, ou vide.
   */
  const char *backup;
  /*
   Explication de `state`, ou vide.
   */
  const char *problem;
  /*
   Version plus récente déjà installée ici, ou vide. À dire nettement avant de confirmer, puis
   `older` vaut 1.
   */
  const char *newer;
  /*
   Archive, à redonner à `install_extension`. Vide pour une extension installée.
   */
  const char *archive;
  /*
   Place prise, sans le manifeste.
   */
  uint64_t bytes;
  /*
   Ce qu'elle ajoute.
   */
  const struct DsContent *contents;
  uint32_t content_count;
  /*
   `DS_CONTENT_*`.
   */
  uint32_t state;
  /*
   `DS_EXTENSION_*`.
   */
  uint32_t status;
  uint32_t reserved;
  /*
   Empreinte de ce qui est montré, à redonner à `install_extension`.
   */
  uint8_t shown[32];
} DsExtension;

/*
 Extensions dans l'ordre des noms, valables tant que l'objet est ouvert.
 */
typedef struct DsExtensionsView {
  const struct DsExtension *extensions;
  uint32_t count;
  uint32_t reserved;
} DsExtensionsView;

/*
 Mode de jeu ou leçon, lu dans le catalogue. Un identifiant vide : au choix du joueur.
 */
typedef struct DsModeInfo {
  /*
   `DS_MODE_*`
   */
  uint32_t kind;
  /*
   `DS_WANTED_*`
   */
  uint32_t flight_mode;
  /*
   Leçon terminée : `needed` réussites sur les `last` derniers essais. 0 pour un mode.
   */
  uint32_t needed;
  uint32_t last;
  /*
   But de la leçon ; vide pour un mode.
   */
  struct DsText text;
  uint8_t map[136];
  uint8_t drone[136];
  uint8_t weather[136];
  /*
   Première leçon conseillée avant celle-ci, jamais imposée ; vide : aucune.
   */
  uint8_t prerequisite[136];
} DsModeInfo;

/*
 Essais d'une leçon avec un appareil, pour ses règles d'aujourd'hui.
 */
typedef struct DsProgress {
  /*
   Réussites parmi les `last` derniers essais, et nombre de ces essais.
   */
  uint32_t successes;
  uint32_t tries;
  uint32_t total;
  /*
   1 : terminée. Le reste, même après des échecs.
   */
  uint32_t done;
  /*
   Date de fin, en secondes depuis 1970 ; 0 : pas terminée.
   */
  int64_t done_unix_s;
} DsProgress;

/*
 Où l'étape demande d'aller, à montrer dans le décor.
 */
typedef struct DsLessonZone {
  double center_m[3];
  /*
   Demi-côtés, ou trois fois le rayon.
   */
  double half_m[3];
  /*
   `DS_SHAPE_*`
   */
  uint32_t shape;
} DsLessonZone;

/*
 Un adversaire, avec le drone du joueur. Textes copiés par `add_opponent`.
 */
typedef struct DsOpponent {
  /*
   Programme `drone-pilot`, livré à côté de cette bibliothèque.
   */
  const char *program;
  /*
   Dossier de l'extension ouverte par `open_catalog`.
   */
  const char *extension;
  /*
   La carte donnée à `load_map`.
   */
  const char *map;
  /*
   Un dossier par adversaire, créé au besoin.
   */
  const char *workdir;
  /*
   Ses défauts en sont tirés.
   */
  uint64_t seed;
  /*
   `DS_LEVEL_*`
   */
  uint32_t level;
  /*
   En duel, `DS_CONE_*` ; en course, 0.
   */
  uint32_t cone;
} DsOpponent;

typedef struct DsRaceSeat {
  /*
   `DS_SEAT_*`
   */
  uint32_t state;
  /*
   Depuis 1 ; même rang pour deux arrivées à la même date.
   */
  uint32_t rank;
  /*
   Tours finis. Une réapparition en garde le compte et refait le tour en cours.
   */
  uint32_t laps;
  /*
   `DS_LEVEL_*`, sauf pour le joueur.
   */
  uint32_t level;
  /*
   Temps d'arrivée depuis le signal ; 0 : pas arrivé.
   */
  uint64_t time_ns;
  /*
   Sur le joueur, au dernier passage franchi par les deux ; négatif : devant lui. À lire
   seulement si `has_gap` vaut 1.
   */
  int64_t gap_ns;
  uint32_t has_gap;
  /*
   1 : la machine n'a pas suivi, son temps est faussé.
   */
  uint32_t late;
  /*
   0 : rien à dessiner, avant sa première pose, après son arrivée ou son abandon. Toujours 0
   pour le joueur, que `sample` donne.
   */
  uint32_t shown;
  uint32_t reserved;
  /*
   Comme dans `DsSeatState`, au même instant que `sample` avec ce retard.
   */
  double position_m[3];
  double attitude_wxyz[4];
  double velocity_mps[3];
} DsRaceSeat;

/*
 Course contre l'ordinateur en cours.
 */
typedef struct DsRace {
  /*
   `DS_RACE_WAITING` à `DS_RACE_OVER`.
   */
  uint32_t phase;
  /*
   Pendant le décompte : 3, 2, 1, puis 0 pendant une attente tirée au sort.
   */
  uint32_t countdown_s;
  /*
   Tours à finir.
   */
  uint32_t laps;
  uint32_t seat_count;
  /*
   Depuis le signal, pauses exclues.
   */
  uint64_t time_ns;
  /*
   Place 0 : le joueur.
   */
  struct DsRaceSeat seats[DS_MAX_RACE_SEATS];
} DsRace;

/*
 Ce que donneront des choix de vol, dit avant de voler.
 */
typedef struct DsOutlook {
  /*
   `DS_OBSTACLES_FELT` ou `DS_OBSTACLES_IGNORED` : le vent suivra-t-il les murs et les arbres ?
   */
  uint32_t obstacles;
  /*
   1 : un record des mêmes choix existe, mais sur une autre version de cette carte.
   */
  uint32_t other_map;
  /*
   1 : drone trop grand pour courir sur une carte faite pour un plus petit. Le vol libre reste
   permis.
   */
  uint32_t too_big;
} DsOutlook;

/*
 Monde choisi par `load_world`. Textes terminés par un zéro.
 */
typedef struct DsWorld {
  double gravity;
  /*
   kg/m³ ; 0 sans air : aucune hélice ne pousse, et aucun son ne porte.
   */
  double rho;
  double sound_speed;
  /*
   Une météo plus forte est refusée, rafales comprises.
   */
  double wind_max_mps;
  /*
   Hauteur du départ au-dessus de celui de la carte.
   */
  double start_height_m;
  /*
   Identifiant complet du drone imposé.
   */
  uint8_t drone[208];
  /*
   Nom du ciel à montrer.
   */
  uint8_t sky[72];
  /*
   Ce qui est réaliste, supposé et limité : à montrer avant le vol.
   */
  uint8_t about_fr[1200];
  uint8_t about_en[1200];
} DsWorld;

/*
 Ce qu'un montage sait faire, sur Terre. Jamais comparé à un vrai vol.
 */
typedef struct DsWorkshopReport {
  double mass_kg;
  /*
   Fois le poids.
   */
  double thrust;
  double max_current_a;
  /*
   Gaz en stationnaire, 0 à 1 : bas et haut de la fourchette. 0 : ne tient pas en l'air.
   */
  double hover[2];
  /*
   Stationnaire, promenade, freestyle, course : fourchette en secondes. 0 : trop lourd.
   */
  double endurance_s[4][2];
  uint32_t cells;
  /*
   `DS_SOURCE_*`, pour toutes ces valeurs.
   */
  uint32_t source;
  /*
   Part du poids que portent les moteurs avant, en stationnaire.
   */
  double front_share;
  /*
   Accélération en roulis puis en tangage, en rad/s² : moteurs d'un côté à fond, de l'autre
   arrêtés. À comparer entre deux montages.
   */
  double agility[2];
} DsWorkshopReport;

/*
 Une raison par genre. Les refus d'abord, puis les avertissements.
 */
typedef struct DsWorkshopFinding {
  double value;
  double limit;
  /*
   `DS_FINDING_*`
   */
  uint32_t code;
  /*
   1 : le montage est impossible. 0 : simple avertissement.
   */
  uint32_t refusal;
  /*
   Genre et rang de la pièce à essayer, ou `DS_WORKSHOP_SAME`.
   */
  uint32_t try_slot;
  uint32_t try_part;
} DsWorkshopFinding;

/*
 Forme d'un drone. Longueurs en m, du centre du châssis à l'axe du moteur ; batterie vers l'avant
 depuis ce centre ; caméra en degrés vers le haut.
 */
typedef struct DsWorkshopShape {
  /*
   `DS_LAYOUT_*`
   */
  uint32_t layout;
  uint32_t reserved;
  double front_m;
  double rear_m;
  double battery_m;
  double camera_deg;
} DsWorkshopShape;

/*
 Le brouillon et la dernière demande.
 */
typedef struct DsWorkshopView {
  /*
   Une demande est en cours : la suivante est refusée, sauf `DS_WORKSHOP_STOP`.
   */
  uint32_t busy;
  /*
   Demandes finies, réussies ou non.
   */
  uint32_t done;
  /*
   `DS_WORKSHOP_*`, jamais de phrase : elle pourrait porter un chemin de la machine.
   */
  uint32_t problem;
  /*
   Après `DS_WORKSHOP_FAILED` : 1 batterie pleine, 2 faible, 3 les deux.
   */
  uint32_t failed;
  /*
   Vol automatique en cours, depuis `elapsed_s`.
   */
  uint32_t flying;
  uint32_t drone_count;
  uint32_t part_counts[3];
  /*
   Rang du drone choisi, et pièces demandées.
   */
  uint32_t drone;
  uint32_t parts[3];
  /*
   1 : rien à garder, le drone est prêt à voler.
   */
  uint32_t kept;
  /*
   0 : `before` ou `after` n'a pas pu être calculé.
   */
  uint32_t has_before;
  uint32_t has_after;
  uint32_t finding_count;
  uint32_t reserved;
  double elapsed_s;
  /*
   Le drone tel qu'il est gardé, et le brouillon.
   */
  struct DsWorkshopReport before;
  struct DsWorkshopReport after;
  struct DsWorkshopFinding findings[16];
  /*
   Forme demandée, puis bornes de chaque mesure.
   */
  struct DsWorkshopShape shape;
  struct DsWorkshopShape shape_low;
  struct DsWorkshopShape shape_high;
  /*
   Point de départ de chaque disposition, `DS_LAYOUT_X` d'abord ; la caméra ne change pas.
   */
  struct DsWorkshopShape shape_starts[3];
  /*
   Vivacité (`agility`) du drone livré dont celui-ci vient ; 0 : inconnue.
   */
  double origin_agility[2];
} DsWorkshopView;

/*
 Une ligne de la liste des drones : les modèles d'abord.
 */
typedef struct DsWorkshopDrone {
  /*
   « local/nom », à donner à `choose_vehicle` ; vide pour un modèle.
   */
  uint8_t id[80];
  /*
   Coupé au besoin.
   */
  uint8_t name[128];
  /*
   Rang de ses pièces, ou `DS_WORKSHOP_SAME`.
   */
  uint32_t parts[3];
  /*
   1 : le garder en fait une copie.
   */
  uint32_t model;
  /*
   1 : gardé, prêt à voler.
   */
  uint32_t ready;
  /*
   `DS_CHECK_*`
   */
  uint32_t check;
  struct DsWorkshopShape shape;
} DsWorkshopDrone;

typedef struct DsWorkshopPart {
  uint8_t id[80];
  /*
   1 : fiche de cette machine, dont le nom peut aider.
   */
  uint32_t local;
  uint32_t reserved;
  double mass_kg;
  /*
   Hélice : diamètre et pas en m, pales. Moteur : KV. Batterie : éléments, Ah. 0 : inconnu.
   */
  double values[3];
} DsWorkshopPart;

/*
 Morceau du dessin, déjà posé et tourné, en repère FLU du drone.
 */
typedef struct DsWorkshopPiece {
  /*
   `name` : emplacement de la fiche, comme `motor.front_left`, ou `arm.front_left`. Un
   emplacement a parfois plusieurs morceaux. `material` ne sert pas.
   */
  struct DsMesh mesh;
  /*
   Un `DS_ROLE_*` par triangle.
   */
  const uint32_t *roles;
  /*
   Déplacement en vue éclatée.
   */
  float apart_m[3];
  /*
   Hélice : un point de l'axe, et sa direction vers le haut.
   */
  float center_m[3];
  float axis[3];
  /*
   1 : sens direct autour de `axis` ; -1 : sens inverse ; 0 : ne tourne pas.
   */
  int32_t spin;
  /*
   1 : dessiné, mais absent des fiches.
   */
  uint32_t uncounted;
} DsWorkshopPiece;

typedef struct DsWorkshopModel {
  const struct DsWorkshopPiece *pieces;
  /*
   0 : montage illisible, rien à dessiner.
   */
  uint32_t count;
  uint32_t reserved;
  double cg_m[3];
} DsWorkshopModel;

typedef struct DsDuelSeat {
  /*
   Touches réussies.
   */
  uint32_t score;
  /*
   Points dus à l'inactivité de l'autre. Ils comptent avec `score` pour gagner, sans être des
   touches.
   */
  uint32_t idle_points;
  /*
   Les deux réunis : ce qui fait gagner.
   */
  uint32_t points;
  uint32_t respawns;
  /*
   Touches reçues par chaque hélice, de 0 à 3 : elle pousse moins à chacune.
   */
  uint32_t rotor_hits[4];
  /*
   De 0 à 1 : touche.
   */
  double gauge;
  /*
   Avant de pouvoir tirer de nouveau, de 1 à 0.
   */
  double reload;
  /*
   Temps passé posé au stand, de 0 à 1 : réparé.
   */
  double repair;
  /*
   Avant la réapparition demandée ; 0 : aucune.
   */
  uint64_t respawn_ns;
  /*
   Posée trop longtemps : avant de donner un point à l'autre ; 0 : rien à dire. Redécoller, et
   rester en vol une seconde, efface ce compte.
   */
  uint64_t idle_ns;
  /*
   1 : l'autre drone n'est caché par rien. Seulement alors, montrer son contour.
   */
  uint32_t sees;
  /*
   1 : ne peut ni tirer, ni être touchée.
   */
  uint32_t is_protected;
  /*
   1 : tombée. Le joueur demande à repartir en baissant l'interrupteur, ou par `game_command`.
   */
  uint32_t fallen;
  /*
   1 : touchée depuis moins d'une seconde.
   */
  uint32_t shot;
  /*
   D'où venait ce tir, vu de dessus et du nez du drone : 0 devant, positif à droite, en radians.
   */
  double shot_bearing_rad;
  /*
   Le joueur : toujours 0, `sample` le donne. 0 aussi avant la première pose de l'adversaire et
   après la fin.
   */
  uint32_t shown;
  uint32_t reserved;
  /*
   Comme dans `DsSeatState`, au même instant que `sample` avec ce retard.
   */
  double position_m[3];
  double attitude_wxyz[4];
  double velocity_mps[3];
} DsDuelSeat;

/*
 Où un drone posé retrouve ses hélices.
 */
typedef struct DsStand {
  double center_m[3];
  double radius_m;
  /*
   Avant de servir de nouveau ; 0 : libre.
   */
  uint64_t rest_ns;
} DsStand;

/*
 Duel en cours ou fini.
 */
typedef struct DsDuel {
  /*
   `DS_RESULT_*`
   */
  uint32_t result;
  /*
   `DS_LEVEL_*` de l'adversaire.
   */
  uint32_t level;
  /*
   `DS_CONE_*`
   */
  uint32_t cone;
  /*
   `points` pour gagner avant la fin du temps.
   */
  uint32_t touches;
  /*
   Temps de jeu restant. Il s'arrête pendant une protection.
   */
  uint64_t left_ns;
  /*
   Rayon du cercle de visée, en part de la demi-largeur de l'image du drone.
   */
  double cone_in_image;
  /*
   Place 0 : le joueur.
   */
  struct DsDuelSeat seats[2];
  struct DsStand stands[2];
} DsDuel;

/*
 Établi : USB branché, batterie débranchée.
 */
typedef struct DsBench {
  /*
   Ce que Betaflight demande à chaque moteur, de 0 à 1. Aucun ne tourne.
   */
  float asked[4];
  /*
   `DS_APP_*` : le logiciel Betaflight.
   */
  uint32_t app;
} DsBench;

/*
 Table des fonctions. `seat` vaut toujours 0 : les adversaires se lisent par `get_race`.

 Threads : une `DsSession` s'utilise depuis un seul, celui du jeu, y compris pour
 `choose_vehicle` ; seul `destroy` peut venir d'un autre, une fois tous les autres appels finis.
 Un `DsCatalog` ouvert ne change plus : `catalog_view`, `catalog_extensions` et `open_map` peuvent
 s'appeler depuis un autre thread, même en même temps. L'appelant n'appelle `close_catalog` et
 `close_package` qu'une fois finis tous les appels et toutes les lectures de l'objet.
 */
typedef struct DsApi {
  uint32_t version;
  uint32_t size;
  /*
   `calibrations` : dossier des étalonnages de radio, ou NULL.
   */
  int32_t (*create)(const char *calibrations, struct DsSession **out);
  /*
   Arrête tout et attend la fin : moins de 3 s. NULL accepté.
   */
  int32_t (*destroy)(struct DsSession *s);
  /*
   Copie le message, terminé par un zéro. Rend sa longueur complète.
   */
  uintptr_t (*last_error)(const struct DsSession *s, char *buf, uintptr_t len);
  /*
   Fichier `physics.toml`. Avant `start`.
   */
  int32_t (*set_vehicle)(struct DsSession *s, uint32_t seat, const uint8_t *toml, uintptr_t len);
  /*
   Fichiers `.dscol` et `course.json`. Sans décor : sol plan à l'altitude 0. Sans parcours :
   départ à l'origine. `expected_hash` : 32 octets, ou NULL ; une autre carte est refusée.
   Avant `start` ; la fin arrive par un événement.
   */
  int32_t (*load_map)(struct DsSession *s,
                      const uint8_t *dscol,
                      uintptr_t dscol_len,
                      const uint8_t *course,
                      uintptr_t course_len,
                      const uint8_t *expected_hash,
                      uint32_t *request);
  /*
   Retire la météo : la donner ensuite. En vol, ignoré si le drone est armé. Refusé si un
   monde est choisi.
   */
  int32_t (*set_environment)(struct DsSession *s, const struct DsEnvironment *e);
  /*
   Lance Betaflight et le vol. Un fichier `settings` absent ou illisible est refusé ici ;
   un échec du lancement arrive par `DS_EVENT_FAILED`. NULL : réglages du drone choisi par
   `choose_vehicle`. Un `workdir` par drone : les réglages ne servent qu'à le créer, et un
   `workdir` existant garde les siens. Hors de la Terre, le sous-dossier du monde sert à la
   place : les réglages du pilote sur Terre ne changent jamais. `settings` y est refusé.
   */
  int32_t (*start)(struct DsSession *s,
                   const char *betaflight,
                   const char *settings,
                   const char *workdir,
                   uint64_t seed);
  int32_t (*set_paused)(struct DsSession *s, uint32_t paused);
  /*
   En duel, `DS_ERROR_STATE` si le joueur n'est pas tombé.
   */
  int32_t (*reset)(struct DsSession *s, uint32_t seat);
  /*
   Relance Betaflight après un plantage.
   */
  int32_t (*relaunch)(struct DsSession *s, uint32_t seat);
  /*
   État il y a `delay_s` secondes ; 0,016 donne un mouvement fluide.
   */
  int32_t (*sample)(struct DsSession *s, uint32_t seat, double delay_s, struct DsSeatState *out);
  /*
   `count == capacity` : il en reste peut-être.
   */
  int32_t (*poll_events)(struct DsSession *s,
                         struct DsEvent *events,
                         uint32_t capacity,
                         uint32_t *count);
  int32_t (*get_stats)(struct DsSession *s, struct DsStats *out);
  /*
   N'écrase jamais un fichier.
   */
  int32_t (*start_recording)(struct DsSession *s, const char *path);
  int32_t (*stop_recording)(struct DsSession *s);
  int32_t (*set_input_source)(struct DsSession *s, uint32_t seat, uint32_t source);
  /*
   16 voies de 800 à 2200 µs, ou NULL pour simuler une radio débranchée.
   */
  int32_t (*set_channels)(struct DsSession *s, uint32_t seat, const uint16_t *channels);
  /*
   Donne les manches au menu ou au drone. La réponse se lit dans `DsRadioState`.
   */
  int32_t (*set_input_owner)(struct DsSession *s, uint32_t owner);
  int32_t (*get_radio_state)(struct DsSession *s, struct DsRadioState *out);
  /*
   Contrôle un décor et son parcours, puis écrit `.dscol` et `course.json`. Rien n'est écrit
   en cas de refus ; `error` reçoit alors l'explication. Attend le disque.
   */
  int32_t (*write_map)(const struct DsMap *map,
                       const char *dscol,
                       const char *course,
                       char *error,
                       uintptr_t error_len);
  /*
   Explique `arming_blocks` au pilote. Rend la longueur du texte complet, sans le zéro final.
   */
  uintptr_t (*arming_reasons)(uint32_t blocks, char *buf, uintptr_t len);
  /*
   Lit et contrôle un paquet `.dsmap`. En cas de refus, `error` reçoit l'explication et
   `out` vaut NULL. Attend le disque.
   */
  int32_t (*open_package)(const char *dir, struct DsPackage **out, char *error, uintptr_t error_len);
  int32_t (*package_view)(const struct DsPackage *p, struct DsPackageView *out);
  /*
   NULL accepté.
   */
  int32_t (*close_package)(struct DsPackage *p);
  /*
   `DS_DAMAGE_OFF` au départ. En vol : refusé si l'interrupteur est levé, puis suivi à la
   prochaine réapparition, qui rend toujours un drone neuf.
   */
  int32_t (*set_damage)(struct DsSession *s, uint32_t level);
  /*
   Remet le drone à neuf sur place. Refusé si l'interrupteur est levé ou si le drone bouge.
   */
  int32_t (*repair)(struct DsSession *s, uint32_t seat);
  int32_t (*get_damage)(struct DsSession *s, uint32_t seat, struct DsDamage *out);
  /*
   Réparation de terrain, sur place : hélices changées, batterie remise si elle n'est pas
   détruite. Le reste garde ses dégâts, la charge ne change pas. Mêmes refus que `repair`,
   et en pause. Vol libre seulement : `DS_ERROR_STATE` en course, en leçon et en duel.
   */
  int32_t (*mend)(struct DsSession *s, uint32_t seat);
  /*
   Le pilote va retourner son drone à la main : remis à plat sur place, mêmes dégâts, même
   batterie. Une aide du jeu, pas le mode tortue de Betaflight. Vol libre seulement ; refusé
   en pause, si l'interrupteur est levé, si le drone bouge ou s'il n'est pas penché. Posé à
   côté, à un mètre au plus, s'il n'a pas la place là où il est ; sinon rien ne bouge et
   un événement de refus le dit : revenir au départ reste le choix du joueur.
   */
  int32_t (*upright)(struct DsSession *s, uint32_t seat);
  /*
   État du drone à montrer tant qu'il dure : le geste utile, puis toutes les causes. Vide
   si le drone est intact et à l'endroit.
   */
  int32_t (*get_damage_text)(struct DsSession *s, uint32_t seat, struct DsText *out);
  /*
   Dès que `set_vehicle` ou `choose_vehicle` a réussi.
   */
  int32_t (*get_vehicle)(struct DsSession *s, uint32_t seat, struct DsVehicle *out);
  /*
   Ouvre le dossier d'une extension : noms et tailles contrôlés ici, empreintes au
   chargement. Un contenu incomplet reste dans la liste, avec son état ; les autres servent.
   Extension refusée : `error` reçoit l'explication et `out` vaut NULL. Attend le disque.
   */
  int32_t (*open_catalog)(const char *dir, struct DsCatalog **out, char *error, uintptr_t error_len);
  int32_t (*catalog_view)(const struct DsCatalog *c, struct DsCatalogView *out);
  /*
   Les cartes ouvertes et les drones choisis restent valables. NULL accepté.
   */
  int32_t (*close_catalog)(struct DsCatalog *c);
  /*
   Drone et réglages Betaflight du catalogue. Un `id` sans « / » vise `etherfpv.base`. En cas
   de refus, le drone précédent reste choisi. Sur un monde, seul le sien est accepté. Avant
   `start`. Attend le disque.
   */
  int32_t (*choose_vehicle)(struct DsSession *s,
                            uint32_t seat,
                            const struct DsCatalog *c,
                            const char *id);
  /*
   Comme `open_package`, pour une carte du catalogue. À rendre par `close_package`.
   */
  int32_t (*open_map)(const struct DsCatalog *c,
                      const char *id,
                      struct DsPackage **out,
                      char *error,
                      uintptr_t error_len);
  /*
   Météo du catalogue, avant `start` ou en vol. `seed` NULL : graine de la météo. `shelter` :
   0 à l'air libre, 1 sans aucun vent ; compté 0 si les murs de la carte abritent déjà. En cas
   de refus, la météo précédente reste ; refusé si l'interrupteur est levé. Attend le disque.
   Le vent autour des obstacles se calcule à part : `start` l'attend ; en vol, il souffle dès
   qu'il est prêt et le drone désarmé (`DS_EVENT_WEATHER`), si `poll_events` est appelé.
   */
  int32_t (*load_weather)(struct DsSession *s,
                          const struct DsCatalog *c,
                          const char *id,
                          const uint64_t *seed,
                          double shelter);
  /*
   Comme `load_weather`, depuis un texte TOML. `toml` NULL : plus de météo, retour au vent de
   `set_environment`.
   */
  int32_t (*set_weather)(struct DsSession *s,
                         const uint8_t *toml,
                         uintptr_t len,
                         const uint64_t *seed,
                         double shelter);
  /*
   `DS_ERROR_STATE` sans météo. En vol : celle que le drone subit vraiment.
   */
  int32_t (*get_weather)(struct DsSession *s, struct DsWeather *out);
  /*
   Vent en `count` points (au plus `DS_MAX_WIND_POINTS`), au même instant que `sample` avec ce
   retard. `points` et `winds` : x, y, z de chaque point, ENU, en m puis en m/s.
   */
  int32_t (*sample_wind)(struct DsSession *s,
                         const double *points,
                         uint32_t count,
                         double delay_s,
                         double *winds);
  /*
   Mode de jeu du catalogue, après la fin de `load_map` et avant `start` ; un nouveau
   `load_map` le retire. Une course sur une carte sans parcours est refusée, un duel hors de sa
   carte aussi. Sans mode : ni règles, ni chronomètre. Attend le disque.
   */
  int32_t (*load_mode)(struct DsSession *s, const struct DsCatalog *c, const char *id);
  /*
   `DS_COMMAND_*`. `DS_ERROR_STATE` sans mode, ou en duel si le joueur n'est pas tombé.
   */
  int32_t (*game_command)(struct DsSession *s, uint32_t command);
  /*
   `DS_ERROR_STATE` sans mode, ou avant `start`.
   */
  int32_t (*get_game_state)(struct DsSession *s, double delay_s, struct DsGameState *out);
  /*
   Explique `DS_UNRANKED_*` au pilote. Rend la longueur du texte complet, sans le zéro final.
   */
  uintptr_t (*unranked_reasons)(uint32_t bits, char *buf, uintptr_t len);
  /*
   Garde les tours du mode de jeu dans `<root>/profiles/<id>/`, créé au besoin. Avant `start` ;
   facultatif. Un profil illisible n'empêche pas de voler : `DS_EVENT_RECORD` dit pourquoi.
   `destroy` attend la dernière écriture.
   */
  int32_t (*open_profile)(struct DsSession *s, const char *root, const char *id);
  /*
   Records à battre pour ces choix : quatre au plus, un par pilotage qui en a. Sans session,
   depuis tout thread, même pendant un vol. Ne crée aucun dossier. Relit la carte et tout le profil : attend le
   disque. Avec `DS_OK`, `error` reçoit les notes du profil, comme une fiche illisible.
   */
  int32_t (*records_get)(const struct DsCatalog *c,
                         const char *root,
                         const char *id,
                         const struct DsRecordQuery *query,
                         struct DsRecord *out,
                         uint32_t *count,
                         char *error,
                         uintptr_t error_len);
  /*
   Clé de `DsDevice`, avant le premier `set_input_source`. NULL : le seul appareil branché.
   Absent, il n'est jamais remplacé par un autre : `DS_EVENT_RADIO` le dit.
   */
  int32_t (*choose_device)(struct DsSession *s, const char *key);
  /*
   Lit les appareils pour les menus, sans session. `calibrations` : même dossier que `create`.
   `key` : comme `choose_device`. Une radio est alors réservée : fermer avant un vol.
   */
  int32_t (*open_controls)(const char *calibrations,
                           const char *key,
                           struct DsControls **out,
                           char *error,
                           uintptr_t error_len);
  int32_t (*controls_view)(const struct DsControls *c, struct DsControlsView *out);
  /*
   Change d'appareil. Abandonne l'étalonnage en cours.
   */
  int32_t (*controls_choose)(struct DsControls *c, const char *key);
  /*
   `DS_CONTROL_*`. La suite se lit dans `controls_view`.
   */
  int32_t (*controls_do)(struct DsControls *c, uint32_t action, uint32_t value);
  /*
   Rend l'appareil. NULL accepté.
   */
  int32_t (*close_controls)(struct DsControls *c);
  /*
   Lit et change les réglages Betaflight d'un drone, sans session. `workdir` : celui de
   `start`, le même pour tous les mondes. `world` : NULL pour la Terre ; sinon, seuls les
   réglages de ce monde sont lus et écrits, et `drone` est celui qu'il impose. Betaflight tourne le temps de chaque demande : fermer avant un vol.
   */
  int32_t (*open_tuner)(const struct DsCatalog *c,
                        const char *drone,
                        const char *world,
                        const char *betaflight,
                        const char *workdir,
                        struct DsTuner **out,
                        char *error,
                        uintptr_t error_len);
  int32_t (*tuner_view)(const struct DsTuner *t, struct DsTunerView *out);
  /*
   Refusé en entier, ou appliqué en entier. La suite se lit dans `tuner_view`.
   */
  int32_t (*tuner_apply)(struct DsTuner *t, const struct DsTuning *wanted);
  /*
   `DS_TUNER_*`
   */
  int32_t (*tuner_do)(struct DsTuner *t, uint32_t action, uint32_t value);
  /*
   Annule la demande en cours. NULL accepté.
   */
  int32_t (*close_tuner)(struct DsTuner *t);
  /*
   Met dans `out` un type de rates et son préréglage : 0 doux, 1 normal, 2 vif. Le reste de
   `out` ne change pas.
   */
  int32_t (*tuning_preset)(uint32_t rates_type, uint32_t preset, struct DsTuning *out);
  /*
   Plus petites et plus grandes valeurs permises pour ce type de rates.
   */
  int32_t (*tuning_bounds)(uint32_t rates_type, struct DsTuning *low, struct DsTuning *high);
  /*
   Style de l'image et ambiance montrés, comme `realistic` et `evening` : notés avec un record,
   sans rien changer au vol ni au record à battre. Facultatif, avant `start`.
   */
  int32_t (*note_view)(struct DsSession *s, const char *style, const char *look);
  /*
   `open_catalog`, plus les extensions du joueur rangées dans `extensions`, qui peut manquer.
   Une extension refusée ne touche qu'elle-même : `catalog_extensions` dit pourquoi, ses
   contenus n'existent pas. NULL : la base seule.
   */
  int32_t (*open_library)(const char *base,
                          const char *extensions,
                          struct DsCatalog **out,
                          char *error,
                          uintptr_t error_len);
  /*
   Extensions du joueur, bonnes ou refusées, sans la base.
   */
  int32_t (*catalog_extensions)(const struct DsCatalog *c, struct DsExtensionsView *out);
  /*
   Efface ce qu'une coupure a laissé. Au lancement, avant `open_library`. Avec `DS_OK`,
   `error` reçoit ce qui ne s'efface pas, une ligne chacun : à dire au joueur, puis continuer.
   */
  int32_t (*clean_extensions)(const char *extensions, char *error, uintptr_t error_len);
  /*
   Lit les archives `.dext` posées dans `folder`, sans rien écrire. Dossier absent : aucune.
   `extensions` dit seulement quelles versions ont déjà été installées.
   Comme les trois suivantes : attend le disque, depuis tout thread, sans session ; ne change
   pas un catalogue ouvert, à fermer puis à rouvrir ensuite.
   */
  int32_t (*list_offers)(const char *folder,
                         const char *extensions,
                         struct DsOffers **out,
                         char *error,
                         uintptr_t error_len);
  int32_t (*offers_view)(const struct DsOffers *o, struct DsExtensionsView *out);
  /*
   NULL accepté.
   */
  int32_t (*close_offers)(struct DsOffers *o);
  /*
   `shown` : 32 octets, ceux de l'offre montrée au joueur ; une autre archive est refusée.
   `older` : 1 si le joueur a confirmé vouloir une version plus ancienne que `newer`. En
   cas d'échec, l'ancienne version reste. Déjà installée : `DS_OK`.
   */
  int32_t (*install_extension)(const char *archive,
                               const char *extensions,
                               const uint8_t *shown,
                               uint32_t older,
                               char *error,
                               uintptr_t error_len);
  /*
   Efface l'extension et sa version de secours. Les records restent.
   */
  int32_t (*remove_extension)(const char *extensions,
                              const char *id,
                              char *error,
                              uintptr_t error_len);
  /*
   Revient à la version de secours ; l'autre prend sa place.
   */
  int32_t (*restore_extension)(const char *extensions,
                               const char *id,
                               char *error,
                               uintptr_t error_len);
  /*
   Mode de jeu, ou leçon (contenu « lesson » du catalogue, choisie aussi par `load_mode`, avec
   sa carte et son drone). Sans session, depuis tout thread. Attend le disque.
   */
  int32_t (*mode_info)(const struct DsCatalog *c,
                       const char *id,
                       struct DsModeInfo *out,
                       char *error,
                       uintptr_t error_len);
  /*
   Progression d'une leçon avec un `DS_DEVICE_*`, à part des records. Sans session, depuis
   tout thread, même pendant un vol. Ne crée aucun dossier. Attend le disque. Avec `DS_OK`,
   `error` reçoit une note si elle est abîmée ; celles des records viennent de `records_get`.
   */
  int32_t (*progress_get)(const struct DsCatalog *c,
                          const char *root,
                          const char *id,
                          const char *lesson,
                          uint32_t device,
                          struct DsProgress *out,
                          char *error,
                          uintptr_t error_len);
  /*
   Texte `DS_TEXT_*` de la leçon en cours. Le conseil change pendant `poll_events`.
   `DS_ERROR_STATE` avant `start`, ou hors d'une leçon.
   */
  int32_t (*get_game_text)(struct DsSession *s, uint32_t what, struct DsText *out);
  /*
   Zone de l'étape en cours, ou de la première avant le décollage. Mêmes erreurs que
   `get_game_text`.
   */
  int32_t (*get_lesson_zone)(struct DsSession *s, struct DsLessonZone *out);
  /*
   Ajoute un adversaire, trois au plus, un seul en duel, après un `load_mode` de genre
   `DS_MODE_VERSUS` ou `DS_MODE_DUEL` et avant `start`, qui les lance tous. Refusé en course si
   l'ordinateur ne connaît pas de tracé de cette carte pour le drone choisi. Changer de drone, de carte ou de mode les retire tous.
   `start` est à appeler depuis un thread qui dure : sa fin tue les adversaires. `destroy` les
   arrête. Attend le disque.
   */
  int32_t (*add_opponent)(struct DsSession *s,
                          const struct DsCatalog *c,
                          const struct DsOpponent *opponent);
  /*
   `DS_ERROR_STATE` sans adversaire, ou avant `start`. Suit `poll_events`.
   */
  int32_t (*get_race)(struct DsSession *s, double delay_s, struct DsRace *out);
  /*
   Vitesse que Betaflight demande manche à fond, en °/s, limite comprise : roulis, tangage,
   lacet.
   */
  int32_t (*tuning_full_stick)(const struct DsTuning *t, double (*out)[3]);
  /*
   Remplace un fichier du joueur d'un coup, et crée son dossier : une coupure laisse l'ancien ou
   le nouveau, entiers. À côté, `<path>.part` sert le temps d'écrire.
   */
  int32_t (*save_file)(const char *path,
                       const uint8_t *bytes,
                       uintptr_t len,
                       char *error,
                       uintptr_t error_len);
  /*
   Ce que donneront ces choix. `root` NULL : sans profil, `other_map` vaut 0. Sans session,
   depuis tout thread. Relit la carte et attend le disque.
   */
  int32_t (*outlook)(const struct DsCatalog *c,
                     const char *root,
                     const char *id,
                     const struct DsRecordQuery *query,
                     struct DsOutlook *out,
                     char *error,
                     uintptr_t error_len);
  /*
   Identifiant de la carte chargée, à noter avec chaque record : `outlook` s'en sert. Aucun
   effet sur le vol. Facultatif, après `load_map` et avant `start`.
   */
  int32_t (*note_map)(struct DsSession *s, const char *id);
  /*
   Monde du catalogue, avant `start` : il impose son air, sa gravité, son drone et les réglages
   Betaflight qui vont avec. `id` NULL : retour sur Terre, drone à choisir de nouveau, et
   l'air de `set_environment` oublié. Refusé si la météo ou le mode déjà choisis n'y sont pas
   possibles ; le monde précédent reste alors.
   Ensuite, tout autre drone et `set_environment` sont refusés. Attend le disque.
   */
  int32_t (*load_world)(struct DsSession *s, const struct DsCatalog *c, const char *id);
  /*
   `DS_ERROR_STATE` sur Terre.
   */
  int32_t (*get_world)(struct DsSession *s, struct DsWorld *out);
  /*
   Avant `start`, sur un monde choisi : il refera ses réglages Betaflight avec le préréglage du
   monde. Les anciens restent parmi les versions gardées. `DS_ERROR_STATE` sur Terre.
   */
  int32_t (*reset_world_settings)(struct DsSession *s);
  /*
   `out` vaut 1 si l'ordinateur a un tracé de cette carte pour ce drone, donc peut y faire la
   course ; 0 sinon, contenu inconnu compris. N'attend pas le disque. Depuis tout thread.
   */
  int32_t (*rivals_fly)(const struct DsCatalog *c, const char *map, const char *drone, uint32_t *out);
  /*
   Altitude du point le plus haut du décor à chaque nœud d'une grille, en m : dessous, il ne
   pleut pas. `low_m` : x et y du premier nœud ; `count` : nœuds selon x puis y,
   `DS_MAX_ROOFS` au plus en tout ; `out` : autant de valeurs, x d'abord, `-inf` s'il n'y a
   rien. Les arbres n'abritent pas. Depuis tout thread.
   */
  int32_t (*package_roofs)(const struct DsPackage *p,
                           const double *low_m,
                           double step_m,
                           const uint32_t *count,
                           float *out);
  /*
   Atelier : change hélices, moteurs et batterie d'un drone, sans session. `data` : dossier du
   joueur, créé au besoin ; rien n'est écrit ailleurs. `headless` et `betaflight` : programmes
   du vol automatique, qui peuvent manquer. N'attend rien : `busy`, puis le premier modèle
   choisi et les listes remplies, ou `DS_WORKSHOP_FILES` si le dossier est illisible.
   `settings` : `workdir` du 5 pouces livré. Une copie gardée reçoit une fois les réglages que
   le pilote y a faits, dans `settings`, un tiret, puis l'identifiant du nouveau drone.
   */
  int32_t (*open_workshop)(const char *data,
                           const char *headless,
                           const char *betaflight,
                           const char *settings,
                           struct DsWorkshop **out,
                           char *error,
                           uintptr_t error_len);
  int32_t (*workshop_view)(const struct DsWorkshop *w, struct DsWorkshopView *out);
  /*
   Rang dans la liste, moins de `drone_count`. Relire après chaque `done`.
   */
  int32_t (*workshop_drone)(const struct DsWorkshop *w, uint32_t index, struct DsWorkshopDrone *out);
  /*
   `slot` : `DS_WORKSHOP_PROP`, `MOTOR` ou `BATTERY`. Ne change plus après l'ouverture.
   */
  int32_t (*workshop_part)(const struct DsWorkshop *w,
                           uint32_t slot,
                           uint32_t index,
                           struct DsWorkshopPart *out);
  /*
   Essai à blanc de ces trois pièces et de cette forme sur ce drone : devient le brouillon, rien
   n'est écrit. `shape` NULL : la forme que le drone a déjà. `DS_ERROR_ARGUMENT` hors des bornes.
   */
  int32_t (*workshop_try)(struct DsWorkshop *w,
                          uint32_t drone,
                          const uint32_t (*parts)[3],
                          const struct DsWorkshopShape *shape);
  /*
   Dessin du brouillon, ou du drone tel qu'il est gardé si `kept` vaut 1. `DS_ERROR_STATE`
   pendant une demande. Valable jusqu'à la demande suivante, ou la fermeture.
   */
  int32_t (*workshop_model)(const struct DsWorkshop *w, uint32_t kept, struct DsWorkshopModel *out);
  /*
   `DS_WORKSHOP_KEEP`, `VALIDATE` ou `STOP`. La suite se lit dans `workshop_view`.
   */
  int32_t (*workshop_do)(struct DsWorkshop *w, uint32_t action);
  /*
   Abandonne le brouillon. NULL accepté. Attend la demande en cours : pour ne rien figer,
   demander `DS_WORKSHOP_STOP`, puis fermer quand `busy` vaut 0.
   */
  int32_t (*close_workshop)(struct DsWorkshop *w);
  /*
   `open_library`, plus les drones « local/nom » de l'atelier. `player` : le `data` de
   `open_workshop`, ou NULL. `choose_vehicle` les relit, mais la liste date de l'ouverture :
   rouvrir après l'atelier. Relit chaque drone : hors du fil du jeu s'il y en a beaucoup.
   */
  int32_t (*open_player_library)(const char *base,
                                 const char *extensions,
                                 const char *player,
                                 struct DsCatalog **out,
                                 char *error,
                                 uintptr_t error_len);
  /*
   Personne simulée de la leçon en cours : `center_m` est le point du sol où elle se tient,
   celui d'où la leçon mesure ses distances. `DS_SHAPE_NONE` : la leçon n'en a pas. Le
   drone la heurte. Mêmes erreurs que `get_game_text`.
   */
  int32_t (*get_lesson_person)(struct DsSession *s, struct DsLessonZone *out);
  /*
   Duel en cours ou fini. `DS_ERROR_STATE` hors d'un duel, ou avant `start`. Suit `poll_events`,
   au rythme qu'on veut : les touches se jugent à chaque pas du vol, pas ici.
   */
  int32_t (*get_duel)(struct DsSession *s, double delay_s, struct DsDuel *out);
  /*
   Met dans `out` `DS_PREPARED_*`. Mêmes `drone`, `world` et `workdir` que `open_tuner`. Lit
   le disque, sans lancer Betaflight.
   */
  int32_t (*drone_prepared)(const struct DsCatalog *c,
                            const char *drone,
                            const char *world,
                            const char *workdir,
                            uint32_t *out);
  /*
   Avant `start` : établi. Betaflight tourne et se règle, aucun moteur n'a de courant. Seul :
   `start` est refusé avec un mode ou un adversaire.
   */
  int32_t (*set_bench)(struct DsSession *s, uint32_t on);
  /*
   `DS_ERROR_STATE` hors de l'établi.
   */
  int32_t (*get_bench)(struct DsSession *s, struct DsBench *out);
} DsApi;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/*
 Table des fonctions, valable tant que la bibliothèque est chargée. NULL si la version
 demandée n'est pas exactement celle-ci.
 */
const struct DsApi *ds_get_api(uint32_t version);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* DRONE_SIM_H */
