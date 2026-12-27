# Dégâts du drone, étapes 1 « Touches » et 2 « Hélices simplifiées » : plan

**But** : le contact dit quelle pièce est touchée et avec quelle énergie ; les hélices s'abîment et le drone perd de la poussée. Premier résultat jouable.

**Document** : conception « Dégâts du drone », approuvée le 27/12/2026, sections 4, 6 à 9 et 11. Règles de test : `docs/tests.md`.

## Contraintes communes
- Réglage « désactivé » : états identiques au bit près à ceux de `main`.
- `drone-damage` : ni thread, ni horloge, ni E/S, ni allocation en vol. SI, `f64`.
- Énergie d'une touche : `½·Jn·v/(1+e)`, zéro si `v` est négatif.
- Un choc : touches d'une même pièce séparées de moins de 20 ms, énergies ajoutées. Dégât `(E − E0)/(E1 − E0)`, seule la hausse s'ajoute.
- Pale : E0 0,3 J, E1 1,5 J, part de l'énergie 0,3. Bout manquant → poussée : 0 → 1 ; 0,04 → 0,97 ; 0,10 → 0,90 ; 0,25 → 0,70 ; 0,5 → 0,35 ; 1 → 0.
- Simplifié : hélices seulement, 45 % de poussée au moins par hélice.
- Coût ajouté au p99 : moins de 0,1 µs désactivé, moins de 5 µs avec 32 contacts.

## Décisions prises pour ces étapes
| Décision | Raison | Si c'est faux |
|---|---|---|
| Les touches vont dans un tampon fourni par l'appelant (`step_touching`) ; `step` ne change pas | Rien à payer ni à modifier quand le module est éteint | Une signature |
| Sans phase de rotor avant l'étape 3, un choc va à la première pale encore présente | Même résultat au rejeu ; trois chocs forts pour perdre une hélice | Une fonction, remplacée à l'étape 3 |
| Le coup de pale attend l'étape 3 | Il va avec le rotor freiné, absent du mode simplifié | Déjà prévu par le document |
| « Réaliste » est refusé par l'API jusqu'à l'étape 3 | Ne pas promettre un effet absent | Retirer le refus |
| La dispersion de 0,85 à 1,15 vient de BLAKE3(graine, réapparition, pale) | Aucun lien avec le bruit des capteurs | Une fonction |

## Points à surveiller
1. Choc au moment d'un point de reprise : la suite doit être identique.
2. Journal d'une ancienne version : refus clair, jamais une lecture fausse.
3. Réapparition pendant un choc : le drone neuf ne reçoit pas la fin du choc.
4. Drone né dans le décor, ou posé longtemps : aucun dégât.
5. Fichier de drone sans section `[damage]` : vol normal, réglage refusé avec explication.

### Tâche 1 : touches
`drone-core` : `Touch { part, point, normal, speed, impulse, energy, object_id }`, `point` dans le corps ; `Touches`, taille fixe, une entrée par pièce et par normale ; `step_touching(..., &mut Touches)`. `part` : boîtes dans l'ordre du fichier, puis rotors. Tous les passages d'un sous-pas dans un décor comptent.
- [x] Chute à plat dans le vide, moteurs arrêtés : énergie totale égale à `m·g·h` à 1 % près, avec un rebond de 0 comme de 0,8.
- [x] Bonne pièce pour les 6 faces de la boîte et les 4 hélices, sur sol plan et dans un décor.
- [x] Posé 10 s : aucune touche au-dessus de 0,3 m/s.
- [x] `step` et `step_touching` donnent les mêmes états au bit près.

### Tâche 2 : section `[damage]`
`drone-params` : section facultative, exclue de `physics_hash`, avec sa propre empreinte `damage_hash`. Zones contrôlées, valeurs du document écrites dans `config/drones/5inch-6s.toml`.
- [x] L'empreinte du 5 pouces ne change pas ; celle des dégâts change avec un seuil.
- [x] Refus : E1 ≤ E0, zone hors d'une boîte ou impossible à toucher à plat, masses des zones supérieures à celle du drone, champ inconnu.

### Tâche 3 : crate `drone-damage`
`Damage::new(&DroneParams, Level, seed, respawn)`, `absorb(&Touches)` à chaque sous-pas, `finish_step() -> changement`, `apply(&base, &mut effective)`, `visit(&mut Fields)`, `zone_of`.
- [x] Deux chocs moyens donnent un dégât cumulé ; mille petits, séparés de 20 ms, rien.
- [x] Un choc coupé en morceaux donne le même dégât qu'en une fois.
- [x] Poussée jamais sous 45 % en simplifié, même après cent chocs.
- [x] Bonne zone pour un mur plat, un sol plat, un câble et un coin.

### Tâche 4 : simulation et journal
`Sim` garde les paramètres d'origine et une copie effective. Demandes `Damage(Level)` et `Repair`. Point de reprise de 256 mots, version du journal augmentée. Somme des impulsions du pas dans `TickOutput`.
- [x] Désactivé : vol avec chocs identique au bit près avec et sans section `[damage]`.
- [x] Mur à 10 m/s : le stationnaire demande ensuite plus de régime ; après réapparition, drone neuf.
- [x] Rejeu et reprise au milieu d'un choc identiques ; ancien journal refusé avec un message.
- [x] Réglage et réparation refusés drone armé. Aucune allocation en vol.

### Tâche 5 : API C version 5 et Unreal
`set_damage`, `repair`, `get_damage`, `DS_EVENT_DAMAGE`. Dans Unreal : réglage simplifié par défaut en vol libre, message après un choc, pale perdue cachée.
- [x] `tests/essai.c` : tailles, refus, événement reçu après un choc.
- [x] `scripts/unreal.sh essai` : le mur touché à 4,8 m/s abîme les deux hélices avant. La réapparition à neuf est vérifiée par `essai.c vol`.

Décision : le jeu ne montre pas encore de modèle 3D du drone, seulement la vue du pilote. Il n'y a donc pas de pale à cacher ; ce point attend ce modèle. `get_damage` donne déjà l'état de chaque pale.

Décisions prises après la relecture :
- `repair` répare tout. Le paramètre « pièce » du document arrive avec les autres pièces, à l'étape 3, dans une nouvelle version de l'API.
- Le travail de frottement par contact n'est pas livré : aucun dégât ne s'en sert avant l'étape 3. Il sera ajouté à `Touch` à ce moment.

### Fin
- [x] Coût mesuré, `Sim::advance` en version optimisée, 600 chutes avec et sans dégâts : moins de 0,1 µs d'écart, dans le bruit de la mesure (médiane 1,7 µs, p99 4,7 µs pendant les chocs).
- [ ] `scripts/verifier.sh complet`, une relecture indépendante, demande de fusion.
