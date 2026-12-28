# Course contre l'ordinateur, plan

**But** : le joueur court contre des drones pilotés par l'ordinateur, sur trois niveaux. Étapes 1 à 3 de `2026-12-27-multijoueur-ia-design.md`. **Hors sujet** : réseau (décision 20), duel, vrai agent IA (payant, accord de l'utilisateur).

Lu dans `main` e58d0b1, `modes-chronometre` et `modes-records`. Rien n'a été mesuré pour ce plan.

## Ce qui sert tel quel
- `drone_runtime::Session` : un drone complet avec son Betaflight.
- `scripts/isoler.sh` : `vols.sh` lance déjà plus de dix vols isolés à la fois, ports habituels.
- Pilote Acro et suivi de tracé de `drone-headless`, allure de 0,1 à 1.
- `drone-rules::Game` (branche) : passages, tours et chocs de **chaque** drone.
- Fantôme (branche, Rust) : poses datées, secours sans Betaflight.

## Contradictions avec la conception
| Conception | Code | Correction la plus petite |
|---|---|---|
| Sockets de Betaflight isolés puis transmis au jeu | Rien ; ports fixes | **Un programme par adversaire** |
| `drone-pilot` déjà prévue | N'existe pas | La tirer de `drone-headless` |
| Classement dans la session | — | Dans `drone-rules` ; `drone-session` transmet |
| Réaction de 0,25 à 0,5 s | Pilote corrigé à chaque pas : ce retard risque de le faire tomber | Retard sur les décisions, jamais sur la stabilisation |
| Le pilote suit le parcours | Tracé calculé depuis le document ; `.dsmap` ne l'a pas et refuse tout fichier de plus | Fichier de tracé à côté du paquet |
| Trois tours | `Mode` refuse un nombre imposé ; `Game` oublie ses tours à la réapparition | Le classement compte les tours |
| Départ au signal | Chronomètre lancé à la ligne | Temps de course séparé |
| API prête pour plusieurs places | Place autre que 0 refusée | Lot J : la place du joueur reste 0, `get_race` donne les autres |

## Solution retenue
`drone-adversaire` isole son réseau **au démarrage, avant tout thread**, puis ouvre une `Session` ordinaire. Il échange ordres, poses et événements avec le jeu par une paire de sockets Unix héritée. Le drone du joueur ne change pas et garde Configurator.

- `drone-bf-link` reste intact ; un adversaire planté ne touche pas le joueur.
- Prix : un programme de plus à livrer.
- L'isolation du drone du joueur reste exigée avant tout réseau.
- **Secours** si le système refuse l'isolation (Ubuntu 24.04) : vols enregistrés, affichés « Enregistrement ».

**Déterminisme** : même graine et mêmes mesures donnent les mêmes manches et fautes. Le vol entier peut varier, car Betaflight tourne en temps réel : aucun essai ne promet deux vols identiques.

## Lots
| Lot | Contenu | `Plugins/` ou `drone-cabi` | Attend |
|---|---|---|---|
| **M** | Coût par adversaire | non | **rien** |
| **T** | Tracé | non | **rien** ; accord de simu-card (`map-cli`) |
| **P** | `drone-pilot`, niveaux | non | T, chronomètre fusionné |
| **R** | Départ, classement | non | chronomètre fusionné ; pas pendant les leçons |
| **S** | Assemblage | non | M, P, R |
| **J** | Course jouable | **oui** | S, branche libre |
| **A** | Endurance, agent factice | non | S |
| **K** | Leur écran | **oui** | J, A |

Une branche et une copie par lot. En parallèle : M et T, puis P et R, puis J et A. Les mesures de M passent seules, machine calme.

## Lot M : combien d'adversaires ?
Mesuré à l'audit, sans Unreal : 1,5 % d'un thread et 3,5 Mo par Betaflight. L'attente active ajoute environ 10 % par simulation (lu, non mesuré). Soit environ **12 % d'un thread par adversaire** [calculé]. Sous `steam-run`, quatre Betaflight n'avaient tenu que 0,87 à 0,89 réponse par paquet.

**Cause cherchée le 28/12/2026.** Quatre vols isolés ensemble, 20 s, deux séries, machine chargée par d'autres travaux ; réponses par paquet, du pire au meilleur vol :

| Calage d'horloge | Priorité | Hors `steam-run` | Sous `steam-run` |
|---|---|---|---|
| oui | temps réel | 0,9998 à 1 | 0,9993 à 1 |
| oui | nice −11 | 0,939 à 0,991 | 0,972 à 0,979 |
| non | temps réel | 0,983 à 0,993 | 0,985 à 0,995 |
| non | nice −11 | 0,852 à 0,917 | 0,762 à 0,787 |

- La perte se revoit, même hors `steam-run`, quand manquent le calage et le temps réel. Le script de l'audit n'avait ni l'un ni l'autre ; le jeu a les deux. Avec eux, `steam-run` ne fait rien perdre.
- Sans calage ni temps réel, `steam-run` semble aggraver la perte ; la charge changeait d'un essai à l'autre, donc rien n'est conclu.
- **Risque qui reste** : un ordinateur sans droit au temps réel. Sous charge, la cadence y passe sous 0,99.

- [ ] `scripts/mesurer-adversaires.py` (écrit, essayé en court) : 0, 1, 2, 3, 5 puis 7 vols isolés à côté du vol mesuré, 60 s, trois séries dans un ordre mélangé. Noter processeur (simulation et Betaflight séparés), mémoire, réponses, pire seconde, priorité.
- [ ] Conditions : seul ; sous `steam-run` ; jeu actuel ouvert sur le bando ; limité à 8 threads.
- [x] Cause de la perte sous `steam-run` : ci-dessus.

Condition « jeu » : la caméra du jeu parcourt le bando, et le vol mesuré tourne à côté, sous `steam-run`. Le vol du jeu lui-même sera contrôlé à l'acceptation de J.

**Règle écrite avant la mesure.** N est le plus grand nombre qui, dans les trois séries, jeu ouvert, garde :
1. au moins 0,99 réponse par paquet pour chaque drone ;
2. la pire seconde du joueur à 0,02 au plus sous celle sans adversaire [supposé] ;
3. un temps d'image médian allongé de 5 % au plus [supposé].

Le jeu propose min(N, 3). N = 0 : vols enregistrés, décision à reprendre avant S.

## Lot T : tracé
- [x] `drone-map trace` écrit `<version>.<extension>+<drone>.trace.json` : points, vitesses, passages, empreintes de la carte et du drone. Il appelle `map_check::check` : compatible avec le plan « ligne partagée ».
- [ ] Fichiers pour `anneau-10` et `bando` ; vérifier que le catalogue les accepte. Essayés hors du dépôt le 28/12/2026 : 202 et 316 ko. À écrire et sceller après la fusion du chronomètre.
- [x] Essai : autre carte ou autre drone, refus. Échoue si l'empreinte n'est pas comparée.

Une carte sans tracé n'offre pas la course et dit pourquoi.

## Lot P : pilote et niveaux
- [x] Déplacer `pilot`, `track`, `rates` et `hover`, sans autre changement ; `vols.sh` : mêmes réussites. C'est le lot P de la vague 1, à ne faire qu'une fois.
- [x] Lire le fichier de tracé scellé : `ContentCatalog::trace`.
- [x] Programme `drone-pilot`, un par adversaire (`drone-adversaire` dans ce plan) : il isole son réseau, vole, et s'arrête quand son entrée se ferme. Code 3 sans isolation ou sans temps réel (décision 47).
- [x] `a_killed_opponent_changes_nothing_for_the_player` : un adversaire tué, un autre privé du jeu ; le joueur garde sa cadence et sa place, aucun Betaflight ne reste.
- [x] Niveaux [supposé] :

| Niveau | Allure | Réaction | Écart latéral lent | Fautes par tour |
|---|---|---|---|---|
| Débutant | 0,45 | 0,5 s | 0,30 m | 1 |
| Moyen | 0,65 | 0,35 s | 0,20 m | 0,5 |
| Bon | 0,85 | 0,25 s | 0,10 m | 0,2 |

Une faute est un ralentissement, jamais un choc voulu ; le virage large attend un besoin. L'écart prend au plus un tiers de la place au portique. Le niveau ne dépend **jamais** de la place du joueur.

- [x] `same_seed_same_sticks` : mêmes mesures, mêmes voies ; une autre graine les change. Échoue si l'horloge sert de hasard.
- [x] `scripts/niveaux.sh` : 20 départs par niveau, au moins 18 arrivées, médianes dans l'ordre. 28/12/2026 : 120 arrivées sur 120, un tour ; médianes de 23,9, 16,7 et 12,5 s sur `anneau-10`, de 37,7, 26,2 et 19,7 s sur `bando`. Sinon, corriger le pilote ou écrire la limite, sans bouger le seuil. Commande à part : le contrôle complet approche déjà 5 min.

- [x] **Deux chocs sur 20** (« bon », `anneau-10`, graines 6 et 8, machine chargée), puis aucun dans les 120 vols suivants. Critère écrit avant l'essai : 40 vols « bon », graines 1 à 40, vingt à la fois comme `niveaux.sh`, machine calme (2 cœurs au plus pris par d'autres programmes).
  - 0 choc sur 40 : la charge est retenue comme cause. Limite : cela écarte un défaut qui toucherait plus de 7 % des vols (à 95 %), pas un défaut plus rare.
  - Un choc ou plus, au calme : défaut à chercher, quelle que soit la cadence du vol.
  - Machine non calme, ou moins de 40 vols jugés : aucune conclusion, tout est refait.
  - **Résultat, 28/12/2026 : 40 arrivées, 0 choc. Charge retenue comme cause, non prouvée** : les chocs n'ont pas été reproduits sous charge. Cadence de 0,9999 à 1, aucun pas en retard, silence de 1 ms au plus ; autres programmes : 1,1 cœur. `drone-pilot` dit maintenant ces mesures à la fin de chaque vol.

- [x] **Chocs du « bon » après la bosse d'`anneau-10`** (17 arrivées sur 20 en « hiver »). Cause : au sommet, la force voulue est faible ; le pilote en retirait la traînée mesurée sur l'instant, qui monte avec le régime des hélices. Chaque correction en demandait donc une plus forte, jusqu'à se retourner. La mesure est lissée sur 30 ms [supposé] ; 80 ms donne le même résultat.
  - 28/12/2026, trois tours, « bon » : 20 sur 20 en « hiver » (et 20 sur 20 avec les graines 21 à 40), 20 en « brise », 18 en « venteux » (14 avant), 19 en « rafales ». « Moyen » et « débutant » : 19 ou 20 partout. Sans vent, un tour : 120 sur 120.
  - **Seconde série, 28/12/2026**, critère écrit avant : graines 21 à 40, trois tours, au moins 18 sur 20 pour chaque niveau et chaque météo, tout abandon compté. « Moyen » et « bon », rafales de 9 et de 13 m/s : 20 sur 20 dans les quatre cas, machine chargée. Les trois niveaux volent donc jusqu'à 13 m/s, la météo la plus dure du jeu (décision 69). Même série sur `bando` : 20, 20, 19 et 20 sur 20.

## Lot R : règles, dans `drone-rules`
`Contest`, sans horloge ni fichier, reçoit les événements datés de chaque `Game`.

- [ ] **Grille** : rangées de 4 à 1,5 m derrière le départ, tirage avec graine ; place sans sol ou dans un obstacle, refus.
- [ ] **Départ** : décompte, puis 0,5 à 2 s. Départ anticipé : on recommence ; au second, dernière place.
- [ ] **Course** : 3 tours ; réapparition, tour perdu ; fin 60 s après le premier, autres classés aux passages.
- [ ] **Temps** : temps de jeu depuis le signal, plus retards et gels ; au-delà de 1 s, « perturbé ». La pause arrête tous les drones.
- [ ] **Mode** : genre `versus`, `laps = 3`, `ranked = false`.

Essais :
- arrivées reçues dans le désordre : classées par date ; échoue si l'ordre de réception compte ;
- gel de 500 ms : 500 ms pour ce drone, 0 pour les autres ;
- réapparition au tour 3 : deux tours gardés ;
- même date : même rang.

## Lot S : assemblage
- [x] `drone-pilot` : isolation, `Session`, pilote. Il s'arrête avec le jeu, même figé, et son Betaflight avec lui. Le lancer depuis un fil (thread) du jeu qui dure : sa fin tue l'adversaire.
- [ ] `drone-session` : lance N programmes, donne un instant de départ commun, nourrit `Contest`. Aucune règle ici.
- [x] Messages bornés, avec version, lus sans attente (`drone_pilot::opponent::Opponent`). Une file pleine perd des poses, jamais un événement. Muet 2 s, trop bavard ou incohérent : perdu, et tué.
- [ ] Adversaire absent après 10 s : course sans lui, annoncée. Planté : abandon.
- [ ] Un journal par place.

Essais avec Betaflight (`#[ignore]`) : un tour à 3 drones sans Unreal ; un adversaire tué, les autres finissent ; jeu tué, aucun processus restant ; ordres différents, aucun échange croisé. Budget : 45 s en parallèle des vols, sinon commande à part.

## Lot J : course jouable
- [x] API 16 : `add_opponent(programme, extension, carte, dossier, graine, niveau)` avant `start`, `get_race` pour les poses, le classement et l'état ; événements `DS_EVENT_RACE`. Sans adversaire, rien ne change.
- [x] Règles : décompte de 3 s puis attente de 0,5 à 2 s [supposé] ; premier faux départ, tout le monde recommence ; second, dernière place ; 60 s pour finir après le premier. Une réapparition refait le tour en cours.
- [x] Drones adverses sans collision, semi-transparents à moins de 3 m, genre et niveau toujours écrits (`DroneRivals`, `DroneVersus`). Volé dans Unreal le 28/12/2026 (`essai-course`, `essai-arrivee`), images relues.
- [x] Écran : décompte, rang, tour, écart, résultats, abandon, temps faussé par une machine trop lente. Volé dans Unreal le 28/12/2026 (`essai-course`, `essai-arrivee`), images relues.
- [x] Menu : nombre et niveau dans la ligne « Mode », car l'écran n'a pas la place d'une ligne de plus ; « Revanche » remplace « Réapparaître » dans la pause. Branche `course-menu`, posée sur les menus. Volé dans Unreal le 28/12/2026 (`essai-course`, `essai-arrivee`), images relues.
- [x] `drone-pilot` livré à côté de la bibliothèque : `composants.sh essai` fait voler une course avec les fichiers livrés.
- [x] Le menu dit avant le vol qu'une carte ou un drone n'a pas de tracé, et nomme ceux qui en ont un, d'après l'extension (`rivals_fly`, API 22). Course, nouvelles et refus (`DS_ERROR_RACE_*`) en français et en anglais.
- [ ] Acceptation : joueur automatique et N adversaires, 10 min, règle du lot M tenue, images relues.

- [x] Faux départ : il se voit après le signal, les adversaires volent déjà. Ils sont donc relancés, et repartent du sol. Pause : les délais d'un adversaire se comptent en temps simulé. Betaflight figé 2 s : adversaire perdu, et c'est annoncé.
- [x] Même météo pour tous : même fiche, même graine, même abri, et le vent repart de zéro pour chacun au début du décompte. Le joueur doit donc être désarmé à ce moment, et l'écran le lui dit. Milieu d'un autre monde, ou météo absente du catalogue : course refusée. Rafales trop fortes pour un niveau : course refusée, avec la raison ; limites mesurées par `METEO=… TOURS=3 scripts/niveaux.sh`.

Limites de cette version : aucun vol enregistré de secours, donc un adversaire en panne abandonne, et c'est annoncé ; un adversaire arrivé n'est plus montré ; aucun son.

**Première version jouable : fin de J.**

## Lots A et K : endurance, agent factice
- [ ] Endurance : une batterie, atterrissage obligatoire (ordre `Land`), réapparition éliminatoire.
- [ ] Ordres `pace` (0,5 à 1), `line`, `save_battery` ; jamais les manches.
- [ ] `drone-agent-mcp` : `match_join`, `match_rules`, `match_wait`, `match_order`, `match_result`. Socket local 0600, même utilisateur, code à usage unique, limites de la conception. Aucun port, aucun appel sortant.
- [ ] Agent **factice** : lent, muet 30 s (retour à l'automatique), bavard, ordres invalides, nom piégé jamais transmis. La course finit toujours.
- [ ] K : écran d'endurance ; « Agent IA » caché tant qu'aucun essai réel n'a eu lieu.

## Relectures
Une indépendante après P et R, S, J, puis A et K. Pour S : d'abord isolation et processus restants.

## Risques
| Risque | Réponse |
|---|---|
| Cadence perdue sans temps réel | M en premier ; vols enregistrés |
| Niveaux mal réglés | À caler après essai du joueur |
| Le bon pilote rate le bando | Commencer par `anneau-10` ; limite écrite |

## Décisions, acceptées le 28/12/2026 (n° 44)
1. Un programme par adversaire, au lieu des sockets transmis.
2. Vols enregistrés en secours, au lieu d'un contrôleur de vol en Rust.
3. Tracé à côté du paquet, format `.dsmap` inchangé.
4. Course jamais classée dans les records.
5. Trois adversaires au plus, même si la machine en tient davantage.
