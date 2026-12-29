# Plan : écran de l'atelier

Date : 28/12/2026. **Approuvé le 28/12/2026 par délégation, décision 75**, avec deux précisions, reprises plus bas. Conception : `2026-12-27-atelier-de-drones-design.md` (approuvée), et section 4.3 de l'interface. Remplace les lots E1 et E2 de `2026-12-27-atelier-etapes-1-a-5.md`, et fait sa case « Pièces de rechange ».

But : depuis l'accueil et sans terminal, choisir un modèle, changer un composant, voir l'effet, garder, vérifier en vol, voler.

## Ce qui existe, et ce qui manque [Lu]
- `drone-hangar` sait déjà tout calculer : copie, essai à blanc, refus avec pièce de remplacement, fabrication, vol automatique.
- **Une seule pièce de chaque genre est livrée.** Sans l'étape 1, le joueur n'aurait rien à changer.
- Le vol automatique exige `scripts/isoler.sh`, donc le dépôt : impossible dans le jeu empaqueté.
- `choose_vehicle`, les réglages Betaflight et les records lisent le drone dans le catalogue. Un drone `local/…` n'y est pas.
- L'entrée `Workshop` de l'accueil et ses textes existent ; elle est absente du vrai jeu.

## Ce que voit le joueur
Deux écrans, neuf lignes au plus, avec les composants des menus : ligne à choix, brouillon, geste tenu, message.

```
ATELIER                                            NON CALÉ : estimation, jamais comparée à un vrai vol
Masse 706 → 732 g · poussée/poids 8,1 → 7,7 · stationnaire 7 à 13 → 8 à 15 min

  Drone          5 pouces générique 2             2 sur 3
  Hélices        127 × 109 mm, 3 pales            1 sur 3
  Moteurs        1900 KV, 32 g                    1 sur 3
> Batterie       6S 1480 mAh, 236 g               2 sur 4
  Garder         À faire
  D'origine      Maintenir
  Détails        1 avertissement
  Vérifier       Jamais vérifié
  Voler          Garde d'abord ce montage

DÉTAILS                                            NON CALÉ : estimation, jamais comparée à un vrai vol
  Masse                    732 g                  supposé
  Poussée / poids          7,7                    supposé
  Gaz en stationnaire      24 à 29 %              supposé
  Courant maximal          109 A                  supposé
  Autonomie, stationnaire  8 à 15 min             supposé
  Autonomie, freestyle     3 à 5 min              supposé
  Autonomie, course        2 à 3 min              supposé
> Contrôles                1 avertissement
```
Nombres des croquis : exemples. Une pièce est décrite par ses mesures ; le nom d'une fiche locale s'y ajoute, coupé à 28 caractères.

- **Effet** : la ligne du haut garde toujours les deux valeurs, avant → après, tant que le montage n'est pas gardé.
- **Drone** : les modèles livrés, puis les drones du joueur. Changer une pièce d'un modèle prépare une copie, nommée « 5 pouces générique 2 » : rien à taper à la manette.
- **Hélices, Moteurs, Batterie** : les quatre hélices ou moteurs à la fois. Chaque choix relance l'essai à blanc ; rien n'est écrit.
- **Garder** : tout le brouillon en une révision, puis fabrication. Interdit tant qu'il y a un refus : un drone gardé par l'écran peut toujours voler.
- **D'origine** : tenu une seconde, revient au drone livré avec ses pièces. Un montage non gardé est abandonné ; les drones gardés restent.
- **Vérifier** : vol automatique en arrière-plan. Quitter l'atelier l'arrête.
- **Voler** : ouvre « Avant le vol » avec ce drone choisi. La vérification n'est pas obligatoire.

### Textes (`fr.json` ; anglais écrit en même temps)
| Cas | Le joueur lit | Anglais |
|---|---|---|
| Toujours, sur les deux écrans | NON CALÉ : estimation, jamais comparée à un vrai vol | NOT CALIBRATED: an estimate, never compared with a real flight |
| Avant le vol | {masse} g, {elements}S, non calé sur un vrai vol (texte existant) | texte existant |
| Refus, avec une solution | Montage impossible : {raison}, {valeur} (limite {limite}). Essaie {piece}. | Cannot be built: {raison}, {valeur} (limit {limite}). Try {piece}. |
| Une pièce du drone gardé manque | Comparaison impossible : une pièce du drone gardé manque. | Cannot compare: a part of the saved drone is missing. |
| Garder pendant un refus | Rien n'est gardé : corrige d'abord le montage. | Nothing saved: fix the build first. |
| Retour avec un brouillon | Ce montage n'est pas gardé. Encore Retour pour l'abandonner. | This build is not saved. Back again to discard it. |
| Avant de vérifier | Betaflight fait voler ce drone seul, 1 à 2 minutes. Quitter l'atelier arrête la vérification. | Betaflight flies this drone by itself, 1 to 2 minutes. Leaving the workshop stops the check. |
| Pendant | En vol : {minutes} min {secondes} s, sur 1 à 2 minutes. Retour pour arrêter. | Flying: {minutes} min {secondes} s, out of 1 to 2 minutes. Back to stop. |
| Réussi | Vérifié en simulation : il vole avec Betaflight. Cela ne dit pas qu'il est fidèle à un vrai drone. | Checked in simulation: it flies with Betaflight. This does not make it true to a real drone. |
| Raté | Vérification ratée, batterie {pleine ou faible}. Tu peux quand même voler. Recommence machine au calme : une autre charge peut fausser l'essai. | Check failed, {full or low} battery. You can still fly. Try again with nothing else running. |
| « Avant le vol », après un échec sur ce montage | Vérification ratée : ce drone peut mal voler. | Check failed: this drone may fly badly. |
| Système qui refuse l'isolation | Ton système ne permet pas la vérification. Tu peux quand même voler. | Your system does not allow the check. You can still fly. |
| Réglages du pilote plus anciens que la pièce | Tes réglages Betaflight n'ont pas changé. Pour ceux de ce montage : Réglages, Betaflight, D'origine. | Your Betaflight settings are unchanged. For this build's own: Settings, Betaflight, Defaults. |
| Fiche changée ailleurs | Ce drone a changé hors du jeu : le voici. Refais ton changement. | This drone changed outside the game: here it is. Redo your change. |

Un code de l'API choisit la phrase : jamais de texte ni de chemin venu de Rust.

**Durée** [Mesuré] : 78 à 88 s sur huit contrôles complets, 5 pouces de 1300 mAh, en même temps que d'autres vols. [Calculé] Une batterie de 2200 mAh attend environ 30 s de plus. D'où « 1 à 2 minutes » et le temps écoulé, sans pourcentage inventé. Arrêt forcé à 4 minutes [supposé].

### Commandes
Aucun geste nouveau. Haut, bas, valider et retour suffisent.

| Geste | Manette | Clavier | Radio |
|---|---|---|---|
| Choisir une ligne | croix ou stick droit | flèches | tangage |
| Changer une pièce | gauche, droite | gauche, droite | valider, tangage, valider |
| Valider | Croix ou A | Entrée | roulis à droite |
| Abandonner, arrêter le vol automatique | Rond ou B | Échap | roulis à gauche |

## API C
Même forme que `open_tuner` : un thread, une demande à la fois, tableaux fixes, codes. Le numéro est 25.

```c
int32_t (*open_workshop)(const char *data, const char *headless, const char *betaflight,
                         struct DsWorkshop **out, char *error, uintptr_t error_len);
int32_t (*workshop_view)(const struct DsWorkshop *w, struct DsWorkshopView *out);
/* Rang dans la liste ; les modèles d'abord. */
int32_t (*workshop_drone)(const struct DsWorkshop *w, uint32_t index, struct DsWorkshopDrone *out);
int32_t (*workshop_part)(const struct DsWorkshop *w, uint32_t slot, uint32_t index, struct DsWorkshopPart *out);
/* Essai à blanc de ces trois pièces sur ce drone. */
int32_t (*workshop_try)(struct DsWorkshop *w, uint32_t drone, const uint32_t parts[3]);
/* DS_WORKSHOP_KEEP, VALIDATE ou STOP. */
int32_t (*workshop_do)(struct DsWorkshop *w, uint32_t action);
int32_t (*close_workshop)(struct DsWorkshop *w);
```
- `DsWorkshopView` : occupé, compteur de demandes finies, problème, nombre de drones et de pièces, rapport avant et après, refus et avertissements (code, emplacement, valeur, limite, rang de la pièce proposée), niveau, état du vol, secondes écoulées, partie ratée.
- `open_library` ne change pas. `open_player_library`, à côté, reçoit en plus le dossier des données du joueur, NULL accepté. Un `local/<id>` s'ouvre alors par le **même** chemin que les autres : `choose_vehicle`, réglages, records et liste n'ont rien d'autre à apprendre.
- Un échec est gardé à côté des fichiers fabriqués, pour ce montage exact ; une nouvelle pièce ou une réussite l'efface. « Avant le vol » le lit.
- `DsVehicle` gagne `mass_kg` et `cells`, pour tous les drones.

Le calcul est appelé dans la bibliothèque, sans programme à part ni JSON à relire en C++. La conception disait « l'écran lance l'outil » : voir décision 1.

## Étapes
Chacune se livre seule, dans l'ordre. Chaque essai est écrit d'abord et vu échouer, de la façon indiquée.

### 1. Pièces de rechange (Rust, données)
Dans `hangar-cli/catalog/` : deux hélices, deux moteurs et trois batteries (1100, 1480, 2200 mAh) de plus, génériques, toutes « supposé », valeurs rondes, sans nom de marque.
- [x] `each_spare_has_an_effect` : chaque pièce, montée sur `generic-5in`, n'est pas refusée et change la masse ou la poussée dans le bon sens. Vu échouer : pièce de rechange identique à l'actuelle.
- [x] `every_public_part_is_supposed` : aucune valeur publique ne se dit publiée. Vu échouer : une source changée.

**Écrit, compilé et essayé le 28/12/2026 ; chaque essai vu échouer.** Pas des hélices : 94 et 122 mm, 109 aujourd'hui. Moteurs : 1700 et 2000 KV, 1900 aujourd'hui. Batteries dessinées à la même longueur, donc trop hautes : plus longues, elles toucheraient les hélices du modèle, et l'atelier les refuserait. Une hélice de rechange n'a pas d'essai : l'avertissement « déduite d'une voisine » s'affiche, et c'est juste.
Les sept pièces ont aussi réussi le vol automatique avec le vrai Betaflight, une par une, 82 à 88 s chacune [Mesuré, 28/12/2026].
- [x] Les noms du catalogue local, lus sur la machine, sont absents des fichiers suivis hors `docs/`. Contrôlé le 28/12/2026 : aucun dans cette branche. Il en reste un, plus ancien : la source citée du moteur de référence, dans `NOTICE` et `extensions/etherfpv.base/extension.toml`. Gardé, décision du 28/12/2026 : c'est la source d'une valeur mesurée, avec « sans lien avec le fabricant ».

### 2. Vol automatique hors du dépôt (Rust, `composants.sh`)
**Écrit, compilé et essayé le 28/12/2026 ; chaque essai vu échouer.** Le code de `hangar-cli` sans ligne de commande ni MCP devient une crate, `hangar-core`. Plus de `isoler.sh` : `drone-headless --reseau isole` existe déjà et met Betaflight dans son réseau. Le programme de vol meurt avec le thread qui l'a lancé. `--betaflight` dit où il est ; absent, le refus est `NO_PROGRAM`, à la place de `WRONG_FOLDER`. Système qui refuse l'isolation : `NO_ISOLATION`. `drone-headless` rejoint les composants du jeu, avec ses licences.

À savoir pour l'étape 5 : `--reseau isole` refuse de voler si un autre Betaflight est visible sur la machine. L'écran des réglages Betaflight doit donc être fermé avant « Vérifier ».
- [x] `validate_works_from_anywhere` : lancé d'un dossier vide, avec un faux programme. Vu échouer : code d'aujourd'hui.
- [x] `a_system_without_isolation_proves_nothing` : code à part, et la preuve d'un vol précédent reste. Vu échouer : rendu comme un vol raté.
- [x] `no_flight_outlives_a_killed_program`, existant : vu échouer sans `follow`. Puis une fois avec le vrai Betaflight.
- [x] `composants.sh essai` : `validate` réussit avec les fichiers livrés, hors du dépôt. Depuis l'étape 3, c'est la bibliothèque livrée qui le lance, par `essai-c.sh vol`. Pas dans `verifier.sh complet` : 90 s de plus, et la charge fausserait le vol.

### 3. API C (Rust, `essai.c`)
**Écrit et essayé le 28/12/2026 ; chaque règle cassée, son essai vu échouer.** Précisions :
- La liste du catalogue date de son ouverture : le rouvrir en quittant l'atelier. `choose_vehicle` relit toujours le disque.
- Le rappel « Vérification ratée » se lit dans `DsContent.check`, `DS_CHECK_FAILED`.
- Vol arrêté, trop long, ou programme absent : le résultat du vol précédent reste.
- Refus nouveau, `PARTS_CROSS` : deux pièces qui se traversent de plus de 2 mm [supposé, mousse et sangle]. Hélices à part, électronique dans le châssis permise, châssis caréné écarté : sa forme enveloppe tout.
- Une batterie changée garde sa face contre le châssis ; avant, celle de 2200 mAh s'y enfonçait de 10 mm.
- Une pièce locale au nom d'une pièce livrée est ignorée et signalée ; un drone qui s'en servait doit être gardé de nouveau.
- Relecture du 28/12/2026, quatre corrections, les trois premières avec un essai vu échouer : une fiche locale abîmée ne cache plus la pièce livrée ; une pièce manquante laisse calculer « après » seul ; une panique du calcul rend l'atelier libre, code `DS_WORKSHOP_INTERNAL` ; la lecture des drones sort du fil du menu.
- [Mesuré, machine chargée] Ouvrir : moins de 0,1 ms, liste prête 0,2 s après. Arrêter : moins de 1 µs. Fermer : 0,1 ms au repos, 200 ms pendant un calcul. Catalogue : 1 ms seul, 6 ms avec 20 drones.
- [x] Parcours en C : ouvrir, essayer, garder, relire ; `choose_vehicle("local/…")` donne la nouvelle masse. Vu échouer : l'ancien montage est relu.
- [x] Essai refusé : rien d'écrit, brouillon et raison lisibles. Fiche changée ailleurs : `REV_CONFLICT`, rien d'écrasé.
- [x] Fiche plus récente que les fichiers fabriqués : drone « refusé », jamais l'ancien en vol. Vu échouer : sans comparer les révisions.
- [x] Vol automatique arrêté par STOP, par la fermeture, par le délai : aucun processus restant, preuve précédente gardée.
- [x] Réglages Betaflight du pilote inchangés, à l'octet, après « Garder ».

### 4. Écrans (Unreal, modèle et faux jeu)
Fichiers : `DroneUiWorkshop.h`, `DroneUiWorkshopScreens.cpp`, interface et faux jeu, textes, essais. L'interface du jeu gagne `KeepWorkshop`, `Workshop`, `TryParts`, `WorkshopDo`.
**Compilé et essayé dans Unreal le 28/12.** Trois défauts vus à ce moment et corrigés : deux textes trop longs à 150 %, « 0,0 mm » coupé en fin de ligne, et une valeur trop longue qui rapetissait toutes les autres lignes. Précisions :
- Neuf lignes au lieu de huit : « D'origine » en plus. [Calculé] Elles tiennent à 1080 lignes, texte normal.
- « limite » au lieu de « pour … permis » : certaines limites sont des minimums.
- Changer de drone avec un montage non gardé est refusé, avec la raison : rien ne se perd sans le vouloir.
- Pendant un calcul, l'ancienne valeur reste et la nouvelle s'affiche « … ». Seul le dernier montage choisi est calculé.
- Deux essais de plus : `AtelierOrigine`, `AtelierMessages`.
- [x] `Atelier` : parcours entier avec quatre actions, sans impasse. Vu échouer : une ligne sans retour.
- [x] `AtelierEffet` : les valeurs d'avant et d'après sont visibles ensemble avant « Garder ». Vu échouer : l'ancienne valeur remplacée.
- [x] `AtelierRate` : après un échec, « Voler » marche et « Avant le vol » le rappelle en une ligne ; pièce changée, la ligne disparaît.
- [x] `AtelierRefus` : pièce, valeur, limite et solution visibles ; « Garder » et « Voler » ne font rien, et disent pourquoi.
- [x] `AtelierEtiquettes` : « NON CALÉ » sur les deux écrans, dans les deux langues, même après « Vérifié » ; chaque valeur a sa provenance ; chaque autonomie est une fourchette. Vu échouer : bandeau caché après « Vérifié ».
- [x] `AtelierDuree` : le temps écoulé avance, aucun pourcentage ; Retour arrête le vol.
- [x] `AtelierBrouillon` : premier Retour averti, second parti, rien d'écrit.
- [x] `ui.sh essai`, puis captures nuit et jour, texte à 150 %, regardées. Vu échouer : toutes les valeurs réduites avec la plus longue.

### 5. Dans le vrai jeu (Unreal)
**Compilé et volé dans Unreal le 28/12.** Le dossier du joueur d'essai est hors du dépôt : l'atelier refuse un dossier pris dans un dépôt relié à un serveur. Le script y pose une marque, `.essai-drone-simul` ; sans elle, les essais des menus refusent toujours un dossier hors du projet (`DroneUi.Isolement`). `FDroneSimWorkshop` suit le modèle de `FDroneSimTuner`. L'entrée apparaît à l'accueil, entre « Leçons » et « Réglages ».
- **Quitter ne fige rien** : l'atelier est annulé sur le fil du menu, puis fermé sur un autre, qui relit aussi la liste avec `open_player_library`. Un vol demandé avant la fin attend cette liste, menu vivant.
- Le drone gardé est montré tout de suite dans « Avant le vol » ; sa masse arrive avec la liste relue.
- Rouvert trop vite, l'atelier montre « Calcul en cours » jusqu'à la fin de la fermeture.
- L'atelier s'ouvre sur le drone que le joueur vole, s'il vient de l'atelier.
- Reste une attente sur le fil du menu : ouvrir les réglages Betaflight dans les 0,2 s qui suivent la sortie de l'atelier.
- [x] `unreal.sh essai-atelier` : `DroneAtelier.Montage` (sans image ; fermeture en moins de 5 ms ; [Mesuré] 0,2 à 3,0 ms en six fermetures), puis `DroneUiJeu.Atelier` au clavier ; dossier temporaire, drone composé, vol ; batterie changée, second vol, masse volée différente (642 puis 697 g). Vu échouer : seconde liste jamais reprise, donc premier montage gardé.
- [x] Course avec adversaires (`rivals_fly` rend 0 pour un drone composé [Mesuré, `essai.c`]) : refusée avant le vol, avec la raison, vue à l'écran (décision 93). Le programme adverse prend le drone du joueur dans l'extension, où un drone composé n'existe pas [Lu].
- [ ] Cinq vérifications de suite, menu ouvert : cinq réussites. Sinon, limiter les images du menu pendant le vol, sans toucher aux seuils.
- [ ] Jeu empaqueté, manette virtuelle : le parcours du but, en entier. Puis `essai`, `essai-petit`, `essai-reference`, `essai-menus` : inchangés.

## Limites écrites
Trois genres de pièces seulement ; châssis, ESC et positions restent à la commande et au serveur MCP. Ni renommage, ni suppression, ni publication dans l'écran. Un drone composé ne s'abîme pas. Vérification sur Terre, sans vent.

Des 21 cases ouvertes de l'ancien plan, celui-ci couvre les 10 des lots E1 et E2, et 2 du lot D (pièces de rechange, noms locaux). Restent là-bas le drone TII, le modèle local, leurs vols et W2. Un seul modèle est donc livré tant que le drone TII n'est pas fait.

## Décisions, confirmées (décision 75)
| N° | Choix proposé | Raison | Si c'est faux |
|---|---|---|---|
| 1 | Calcul dans la bibliothèque, au lieu de lancer `drone-hangar` (écart avec la conception, section 4) | même forme que les réglages Betaflight ; un programme de moins à livrer | garder `hangar-core` et relire `report --json` |
| 2 | Voler sans vérification permise | la fabrication refuse déjà l'impossible ; attendre 1 à 2 minutes à chaque pièce découragerait | exiger le niveau « vérifié » dans « Avant le vol » |
| 3 | Hélices, moteurs et batterie seulement | c'est la promesse de l'accueil ; une seule pièce livrée pour le reste | une ligne de plus par genre |
| 4 | Records permis, propres à chaque montage | l'empreinte de la physique les sépare déjà | vol « non classé » |
| 5 | Le drone TII après l'écran, et non avant | l'écran ne dépend pas de lui | faire le lot D1 d'abord : le choix de modèle en vaut la peine |
