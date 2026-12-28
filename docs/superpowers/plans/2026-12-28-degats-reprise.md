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

## Tâche 0 : cas rejoués avec le vrai Betaflight (fait le 28/12/2026)

Stationnaire à 25 m, dégâts « Réaliste », panne imposée par `Session::wear_part`. Essais ignorés « vrai Betaflight » de `drone-runtime/tests/session.rs` ; lignes `REPRISE`. Tout est [Mesuré] dans le simulateur, rien n'est comparé à un vol réel.

| Cas | Mesure | Contre l'audit |
|---|---|---|
| Bras arrière gauche rompu | bascule jusqu'à 54°, rotation 3,2 rad/s au plus, lacet 0,5 rad/s ; au sol en 2,9 s. Betaflight reste armé et pousse les autres moteurs à fond. Au sol : réarmement accepté, gaz remis, le drone ne décolle pas (0,02 m) | conforme. **Écart trouvé** : le moteur du bras rompu s'emballe à 4 914 rad/s (régime à vide) alors que son hélice est encore dessus |
| Moteur bloqué | lacet 0,9 rad/s à 0,1 s puis 3,6 rad/s en moyenne, bascule jusqu'à 95°, rotation 7,7 rad/s au plus ; au sol en 2,6 s ; ne redécolle pas | **différent** : la conception annonçait un coup de lacet de 1,7 rad/s. Mesuré : moitié moins au début, le double ensuite. Non expliqué ici |
| Batterie éjectée | chute droite (1° d'inclinaison), au sol en 2,7 s, hélices à 28 rad/s après 0,5 s. Betaflight reste armé et commande toujours ; la tension affichée reste 25,1 V | conforme à l'audit : seuls les moteurs sont coupés, Betaflight reste alimenté et la tension affichée ne tombe pas. **Écart à corriger à l'étape 2** |
| Posé sur une pente de 20° puis de 35° | 20° : armé. 35° : refus « drone trop incliné », Betaflight estime 35,0° | conforme (`small_angle` 25°) |
| Sur le dos, resté armé, gaz à 30 % pendant 3 s | moteurs à 1 600 et 860 rad/s, drone immobile : 0,00 m, 0,0 rad/s | conforme au code, mais un vrai drone glisse et tressaute : **écart noté**, non calé |
| Sur le dos, désarmé puis réarmé | refus « drone trop incliné » | conforme |
| Reprise entière : batterie éjectée à 3 m, drone retourné si besoin, batterie remise, réarmé | sans réparation : 0 rad/s. Après : réarmé, 22 m gagnés en 2,5 s. Le même Betaflight du début à la fin. Rejoué quatre fois : le drone finit à 4° ou sur le dos (167° à 174°) selon le vol, les deux cas réussissent | — |

Deux pièges vus en écrivant ce dernier vol, à dire au joueur à l'étape 2 : la réparation est refusée tant que l'interrupteur d'armement est levé ; après avoir retourné le drone, un interrupteur levé avant que Betaflight ait recalé son horizon (une seconde environ) doit repasser en bas.

## Étape 1 : ce qui est fait (28/12/2026)

Les noms d'essais prévus plus haut ont été regroupés ; voici ceux qui existent.

- [x] **Les trois états** (`drone-damage`) : `Damage::verdict()` rend `Fit` (peut repartir), `Field` (hélice sans pale ou batterie éjectée : à réparer sur place) ou `Grounded` (bras rompu, moteur bloqué, châssis cassé, batterie détruite). Le partage est celui de l'usage du terrain [Supposé]. `Damage::mend` change les hélices et remet la batterie, rien d'autre. Essais : `a_worn_drone_may_leave_as_it_is`, `a_bare_propeller_or_a_lost_battery_needs_a_field_repair`, `a_broken_structure_grounds_the_drone`, `a_field_repair_changes_the_propellers_and_puts_the_battery_back`, `a_destroyed_battery_is_not_put_back`.
- [x] **Réparer sur place** (`drone-runtime`) : `Sim::mend`, `Session::mend`, journal 33. `Sim::repair` (journal 23, remise à neuf) est inchangé : le stand du duel et les anciens journaux s'en servent. Essais : `a_field_repair_puts_the_battery_back_and_keeps_the_rest`, `a_field_repair_is_replayed`.
- [x] **Panne imposée** : `Sim::wear_part`, `Session::wear_part`, journal 34. Essais : `a_part_broken_on_purpose_acts_like_a_broken_one`, `an_imposed_failure_is_replayed`.
- [x] **Rester sur place** (`drone-rules`) : `Tick::fragile` ; en vol libre avec dégâts, plus de retour au départ après un choc, sauf hors de la carte. Essai `with_damage_a_crashed_drone_stays_where_it_fell`, vu échouer sans la règle ; course et vol libre sans dégâts contrôlés dans le même essai.
- [x] **API C version 30** : `DsDamage` complet (moteurs, bras, châssis, éléments, sangle, `verdict`, `overturned`), `mend`, `upright` (vol libre seulement, drone désarmé, arrêté et penché de plus de 25°), `get_damage_text` (toutes les causes puis un geste, français et anglais). Texte de `DS_GAME_UPRIGHT` : « Drone retourné à la main : aide du jeu, ce n'est pas le mode tortue ». Essais du texte dans `drone-cabi/src/damage.rs` (vus échouer avec un geste faux), essai en C complété, en-tête régénéré.
- [x] **Unreal, écrit et non compilé** : état des dégâts affiché en orange sous le dernier message tant qu'il dure (`GetDamageText`) ; touche T, retourner le drone ; touche R, réparer sur place. À compiler au signal.
- [x] **Après la relecture indépendante (28/12/2026)** :
  - « Trop penché » n'est dit que pour un drone posé, arrêté et désarmé, jamais en vol (`damage::lying`).
  - Retourner le drone : en pause, rien ne bouge ; contre un mur, le drone est posé à côté, à un mètre au plus [Supposé : un pas], jamais derrière un obstacle ; sans place, refus dit au joueur, et plus aucun retour au départ sans demande. Essais `by_a_wall_the_drone_is_put_upright_next_to_it`, `with_no_room_within_a_metre_nothing_moves`, `turning_the_drone_over_is_refused_in_pause_armed_or_moving`.
  - Texte d'état : le geste d'abord, la liste des dégâts ensuite ; trop long, c'est la liste qui est coupée, entre deux caractères.
  - Réparer sur place : vol libre seulement ; refusé en course, en leçon et en duel.
  - Coup de pale et lacet : exact dans la convention du noyau (régime d'un rotor compté dans le monde), essai `a_still_obstacle_gives_nothing_to_a_yawing_drone` réussi sans changer le code. Les 2 mJ venaient d'un terme croisé que j'avais ajouté à tort au bilan de `crash.rs` : retiré. La convention elle-même est une simplification (3 % à 30 rad/s de lacet), écrite dans `fault.rs`.
  - **Bras rompu** : les fils du moteur partent avec le bras [Supposé] ; plus de courant dans ce moteur, qui ralentit (467 rad/s après 0,5 s) au lieu de s'emballer à 4 914 rad/s. Essai `a_broken_arm_takes_the_motor_wires_with_it`, vu échouer (2 828 rad/s). Le courant de la batterie tombe à 79 % et non 75 % : moins chargée, elle tient mieux sa tension et les trois autres moteurs tirent plus.
  - **Lacet au moteur bloqué, expliqué** : l'annonce de 1,7 rad/s est le coup instantané `J·Ω/Izz`, sans Betaflight ; mesuré 1,72 (`a_seized_motor_gives_its_spin_to_the_frame`). Avec Betaflight : 1,3 rad/s à 20 ms, 0,8 à 0,1 s (il contre le lacet), puis 2 à 0,3 s et 3,8 à 1 s quand le drone bascule et que ses moteurs saturent.
  - Ralenti armé mesuré sur les trois drones : 0,055 partout (5 pouces, petit drone, drone de référence).
  - **Manette** : « Retourner le drone » et « Réparer sur place » sont des lignes du menu de pause, proposées seulement quand elles servent ; le geste se fait à la reprise du vol. Aucun bouton de plus : Options ouvre la pause, croix directionnelle et bouton du bas choisissent. Écrit, non compilé.
  - **Deuxième relecture (28/12)** : poser le drone à côté, à un mètre au plus, ne vaut qu'en vol libre ; dans une épreuve chronométrée l'ancienne règle reste (sur place, sinon retour au départ). En vol libre, petit drone sans place : rien ne bouge, une phrase dit comment revenir au départ. Sur le dos et encore armé : « Désarme pour te remettre à l'endroit », à l'écran, à la touche T et dans la pause. La liste des dégâts s'arrête après un dégât entier. « En pause » n'est dit qu'en pause. Vol « retourne » : sans obstacle, 10 cm au plus. Journal : 33 est suivi d'un octet (0 réparer, 1 retourner à la main).
- [ ] Reste pour l'étape 2 : **batterie éjectée** (Betaflight reste alimenté, tension affichée 25,1 V)  ; vol entier « choc léger contre un mur, puis reprise » ; durée de la réparation (aujourd'hui immédiate) ; Betaflight qui reste alimenté quand la batterie est éjectée.

## Essai à part : mode tortue (30 minutes au plus)

Copie de Betaflight hors du dépôt, en local. Question unique : SITL se construit-il avec `USE_DSHOT` donné à la compilation, sans modifier un fichier ? Réponse : oui ou non, avec la première erreur. Rien de plus.

## Fin d'étape

`scripts/verifier.sh` avant chaque commit, `scripts/verifier.sh complet` à la fin, `scripts/productivite.sh`, décision 87 écrite, cases cochées ici, demande GitHub en brouillon.
