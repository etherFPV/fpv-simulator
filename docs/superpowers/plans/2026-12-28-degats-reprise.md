# Dégâts du drone, reprise et redécollage : plan

**Demande** (28/12/2026) : « améliorer le réalisme en cas de dégâts, incluant la chute et la possibilité de repartir en cas de dégâts non structurels ».

**Document** : `docs/superpowers/specs/2026-12-28-complement-degats-reprise-design.md`, approuvé par délégation le 28/12/2026 (décision 87). Règles de test : `docs/tests.md`.

**Branche** : `degats-reprise`, depuis `origin/groupe-5` (996cc01). Ce plan couvre l'**étape 1** seule ; les étapes 2 à 4 auront leur plan juste avant leur code (décision 7).

## Décision 87 (à écrire dans `docs/decisions.md`)

En vol libre avec dégâts, le drone reste où il est tombé ; « Recommencer » devient un choix du joueur. Remise à l'endroit par le jeu, qui représente le pilote allant retourner son drone à la main. Réparation sur place limitée aux hélices et à la batterie. Course, leçons, duel et poursuite inchangés. Le mode tortue du vrai Betaflight est absent de SITL (compilé sans DShot).

## Contraintes

- Dégâts désactivés, course, leçons, poursuite, duel : mêmes demandes et mêmes états qu'avant, au bit près.
- Un vol commencé ne relance jamais Betaflight. Betaflight ni modifié ni copié.
- Le jeu ne bloque jamais l'armement par une ruse : c'est Betaflight qui refuse, et la physique qui empêche de partir.
- Aucun seuil changé. Valeur nouvelle : « supposé ».
- API C : version 30. Journal : 33 (réparer sur place) et 34 (panne imposée d'une pièce, pour les essais et les leçons) ; 30, 31 et 32 restent réservés.
- Point de reprise : 6 mots libres, rien n'y est ajouté.
- Unreal : code écrit, mais compilé seulement au signal du coordinateur.

## Écarts notés, sans correction ici

| Écart | Suite |
|---|---|
| La conception des dégâts promet « l'image tremble » pour une pale entamée ; calcul : environ 0,01° à 169 Hz, invisible | Aucun tremblement inventé. Le son est la bonne piste : étape 4 |
| Protection de décollage de Betaflight éteinte après le premier vol réussi | Comme sur un vrai drone qui garde sa batterie ; noté |

## Avant l'étape 1 : physique 2.0.0 (demandé le 28/12/2026 après l'audit du moteur)

- [x] **Roue libre à commande nulle.** L'ESC freinait jusqu'à 20 A dès que la commande tombait à zéro (désarmement, batterie vide) : l'hélice s'arrêtait en 0,05 s. Or le frein à l'arrêt (« Brake on stop ») est coupé par défaut [Supposé : rapporté par des utilisateurs]. Désormais, courant nul à commande nulle ; une commande faible mais non nulle garde son freinage. Étiquette et source : conception du noyau, ligne « ESC ».
- [x] **Coup de pale borné.** Trouvé en faisant ce changement : avec des hélices qui tournent plus longtemps, l'essai d'énergie au choc tombait. Cause prouvée par un essai à part (`a_still_obstacle_never_gives_energy_through_a_blade`, vu échouer : 43,077 → 43,084 J) : une pale lente dont le moyeu recule plus vite qu'elle n'avance recevait de l'énergie d'un obstacle immobile. L'obstacle arrête maintenant au plus la pale par rapport à lui.
- [x] **Bilan d'énergie des essais.** Deux essais comptaient l'énergie du drone sans celle du balourd d'une hélice abîmée : elle monte et descend à chaque tour (±0,03 J). Le freinage d'avant la cachait en 50 ms. Le terme manquant est ajouté au bilan (`tests/energie/mod.rs`) ; les règles « jamais plus de 0,1 % » et « jamais de hausse vue de l'air » sont inchangées et tiennent.
- [x] `PHYSICS_VERSION` 2.0.0 (majeure : mêmes entrées, autre vol). Vols figés mis à jour avec leur raison : `frozen.rs` (moteurs coupés à 0,5 s), `version.rs` (choc hélices en marche).

| Mesure | Avant | Après |
|---|---|---|
| Hélice, du stationnaire (1 063 rad/s) à commande nulle [Calculé, essai `a_coasting_propeller_stops_in_about_half_a_second`] | 224 rad/s à 0,05 s, arrêt avant 0,25 s | 844 rad/s à 0,05 s, 359 à 0,25 s, 19 à 0,5 s |
| Chute moteurs coupés depuis le stationnaire, à 0,25 / 0,5 / 1 / 2 s (chute libre : 0,31 / 1,23 / 4,90 / 19,61 m) | 0,27 / 1,14 / 4,58 / 17,06 m | 0,14 / 0,79 / 3,81 / 15,66 m |
| Vrai Betaflight, armé : plus petite commande au sol, en montée, gaz coupés en l'air [Mesuré] | — | 0,0550 partout : jamais zéro, le vol armé ne change pas |
| Vrai Betaflight, désarmé en l'air [Mesuré] | — | 478 rad/s, puis 416 à 0,05 s, 198 à 0,25 s, 0 à 0,6 s |
| Vrai Betaflight, hélice arrière droite perdue [Mesuré] | 78°, lacet 1,9 rad/s, 21 m perdus en 2,5 s | 78°, lacet 1,9 rad/s, 21,3 m perdus en 2,5 s |
| Vrai Betaflight, 8 % d'une pale [Mesuré] | 0,1°, 0,11 rad/s, 0,6 m en 4 s | identique |

Le vol armé ne change pas : le courant est celui d'avant au bit près pour toute commande au-dessus de zéro (`any_command_above_zero_keeps_its_current`), et le vol figé du noyau (`drone-core/tests/version.rs`) n'a pas bougé. La durée d'arrêt de 0,5 s dépend du courant à vide de la fiche : « non calée ».

**Mode tortue, essai borné** : SITL ne se construit pas avec la seule option `USE_DSHOT` (`make TARGET=SITL OPTIONS=USE_DSHOT`, copie à part, aucun fichier modifié). Première erreur : `src/main/drivers/dshot.c` inclut `build/atomic.h`, qui contient de l'assembleur ARM : « `__ASM` non déclaré ». Réponse : **non**.

## Tâche 0 : rejouer ce qui n'a été que lu (avant tout code)

Vrai Betaflight, 5 pouces du jeu, mode Angle, réglage Réaliste, 3 cœurs. Mesures écrites dans ce plan, lignes `REPRISE`.

- [ ] Bras rompu en stationnaire à 25 m : bascule, chute, comparé à l'hélice perdue.
- [ ] Moteur bloqué en stationnaire : coup de lacet attendu 1,7 rad/s [Calculé par la conception], puis chute.
- [ ] Batterie éjectée en vol : chute sans poussée ; ce que Betaflight annonce (armé ? raisons ?).
- [ ] Drone posé sur le dos, puis armement demandé : refus « drone trop incliné » ; même chose couché à 30° et à 20°.
- [ ] Armé sur le dos, gaz à 30 % pendant 3 s : le drone glisse-t-il, tremble-t-il, gagne-t-il de l'énergie ?

Il faut pour cela imposer l'état d'une pièce en vol : `WearBlade` existe pour les pales seulement. Ajout : `Sim::wear_part` et `Session::wear_part` (moteur, bras, châssis, éléments, sangle), écrits au journal sous le code 34, comme `WearBlade`.

**Si un résultat contredit l'audit, il est rapporté avant de continuer.**

## Tâche 1 : les trois états (`drone-damage`)

`Damage::verdict() -> Verdict` : `Fit` (peut repartir), `Field` (à réparer sur place), `Grounded` (structurel).
- `Grounded` : un bras, un moteur, le châssis ou les éléments à 1.
- `Field` : sinon, une hélice sans aucune pale, ou la sangle à 1.
- `Fit` : le reste.

`Damage::mend(p)` : réparation de terrain. Pales des quatre hélices à zéro, chocs des pales oubliés ; sangle à zéro si les éléments ne sont pas détruits. Bras, moteurs, châssis, éléments : inchangés. La solidité tirée au sort ne change pas (même drone).

- [ ] `a_chipped_blade_may_leave`, `a_bare_propeller_needs_a_field_repair`, `a_broken_arm_grounds_the_drone` : un essai par ligne du tableau de la conception, section 4.
- [ ] `a_field_repair_changes_the_propellers_and_nothing_else` : hélices neuves, bras toujours fendu, arbre toujours faussé.
- [ ] `a_field_repair_puts_the_battery_back_unless_it_is_destroyed`.
- [ ] Réglage Simplifié : toujours `Fit` ou `Field`.

## Tâche 2 : réparer sur place (`drone-runtime`)

- `Sim::repair` devient la réparation de terrain (`mend`), mêmes refus (armé, en mouvement). Batterie remise : le centre de gravité revient, le drone ne bouge pas (calcul déjà fait par `renew`).
- La remise à neuf entière reste celle de la réapparition. Le duel répare par sa propre couche : vérifier sur `duel-jeu` qu'il n'appelle pas `Sim::repair` ; sinon lui laisser l'ancienne demande (code 23) et donner le code 33 à la nouvelle.
- Journal : code 33 pour la réparation de terrain ; 23 relu comme avant.

- [ ] `a_field_repair_is_replayed` : même état au rejeu.
- [ ] `an_old_journal_still_repairs_everything`.
- [ ] `a_battery_put_back_does_not_move_the_drone`.

## Tâche 3 : rester sur place (`drone-rules`)

- `Game` reçoit « dégâts actifs » à sa création.
- Vol libre (`alone`), dégâts actifs : après un choc, désarmer ne demande plus de retour. Hors de la carte : retour, comme avant.
- Remise à l'endroit : la demande `Upright` existe ; elle devient aussi une demande **du joueur** (`Session::upright`), acceptée drone désarmé et immobile, pour tout drone en vol libre. Le petit drone garde sa remise automatique.

- [ ] `a_crash_in_free_flight_leaves_the_drone_where_it_fell` : aucun `Request::Respawn` ; échoue avec le code d'aujourd'hui.
- [ ] `without_damage_a_crash_still_returns_to_the_start` ; mêmes essais en course et en leçon : inchangés.
- [ ] `falling_out_of_the_map_still_returns`.
- [ ] `the_player_may_put_any_drone_upright_in_free_flight` ; refusé armé ; refusé en course.

## Tâche 4 : API C, version 30 (`drone-cabi`)

| Ajout | Contenu |
|---|---|
| `DsDamage` | En plus des pales : moteurs, bras (4 chacun), châssis, éléments, sangle ; `verdict` (`DS_VERDICT_FIT`, `_FIELD`, `_GROUNDED`) ; `overturned` (1 : au-delà de 60°, la valeur du jeu) |
| `upright(session, seat)` | Demande du joueur |
| `repair` | Réparation de terrain |
| `damage_text(session, seat, langue, tampon, taille)` | État en mots simples, toutes les pièces touchées, puis le geste utile. Français et anglais |
| Message de `DS_GAME_UPRIGHT` | « Drone retourné à la main : aide du jeu, ce n'est pas le mode tortue » |

Textes : cause, puis geste. Exemples : « Hélice avant gauche : une pale entamée (8 %). Tu peux repartir. » ; « Hélice arrière droite perdue. Change-la : Réparer sur place. » ; « Bras avant droit rompu. Ce drone ne revolera pas : Recommencer. » ; « Drone sur le dos : Betaflight refuse d'armer. Retourne-le. »

- [ ] `the_damage_report_names_every_part` : trois dégâts, trois lignes, aucune effacée.
- [ ] `the_report_exists_in_french_and_in_english`.
- [ ] `an_old_caller_is_refused_with_the_version` (règle existante de version).
- [ ] En-tête `drone_sim.h` régénéré par cbindgen ; essai d'égalité existant.

## Tâche 5 : vol entier avec le vrai Betaflight (`session.rs`, niveau complet)

- [ ] `a_light_crash_then_upright_then_rearm_flies_again` : mur à 2 m/s, gaz coupés, chute, désarmement ; aucun retour au départ ; remise à l'endroit ; réarmement ; stationnaire 3 s. Dégâts identiques avant et après, position de reprise à moins de 1 m du point de chute.
- [ ] `on_its_back_betaflight_refuses_until_put_upright`.
- [ ] `a_lost_propeller_rearmed_does_not_take_off` puis, après réparation de terrain, `…takes_off_again`.
- [ ] `a_broken_arm_never_flies_again_before_the_respawn`.
- [ ] Betaflight jamais relancé pendant ces vols : même numéro de processus du début à la fin.

## Tâche 6 : Unreal (écrit, compilé au signal)

- Panneau d'état : texte de `damage_text`, affiché drone désarmé tant que `verdict` n'est pas neuf ou que le drone est sur le dos ; en vol, à la demande. Thème nuit.
- Trois actions : Retourner le drone, Réparer sur place, Recommencer. Touches et boutons : à choisir avec les réglages existants des commandes.
- Sous la raison de Betaflight (« drone trop incliné »), le geste utile.
- Les messages de dégâts ne s'effacent plus entre eux : le panneau fait foi.
- Essai : `unreal.sh essai-chute` prolongé : après la chute, remise à l'endroit, réarmement, décollage.

## Essai à part : mode tortue (30 minutes au plus)

Copie de Betaflight hors du dépôt, en local. Question unique : SITL se construit-il avec `USE_DSHOT` donné à la compilation, sans modifier un fichier ? Réponse : oui ou non, avec la première erreur. Rien de plus.

## Fin d'étape

`scripts/verifier.sh` avant chaque commit, `scripts/verifier.sh complet` à la fin, `scripts/productivite.sh`, décision 87 écrite, cases cochées ici, demande GitHub en brouillon.
