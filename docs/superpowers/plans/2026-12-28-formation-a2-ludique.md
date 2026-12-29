# Formation A2 / BAPD par le jeu : plan

**But** : préparer l'examen A2 par des séances courtes : une notion illustrée, un vol qui la fait sentir, des questions liées, un bilan.

**Document** : `docs/superpowers/specs/2026-12-28-formation-a2-ludique-design.md` (« la conception »), approuvée par délégation après audit le 28/12/2026 (décision 85 de `docs/decisions.md`) ; elle reste locale, comme les autres conceptions. Elle complète la formation de télépilote et sa partie pratique. Tâche de fond : elle ne retarde ni le réalisme ni les extensions.

**Rappel affiché partout** : le jeu aide à comprendre et à s'entraîner. Il ne remplace ni l'examen, ni l'autoformation avec un vrai drone ; aucun vol dans le jeu ne compte pour la déclaration.

## Contraintes
- Les questions de l'examen restent privées, dans la branche `formation-a2`. Ici : aucune question, seulement le lien par la ligne du programme.
- Tout seuil est « supposé » tant qu'il n'a pas été essayé avec des débutants. On ne change jamais un seuil pour faire passer un essai.
- Chaque essai doit pouvoir échouer pour une vraie raison : la colonne « le voir échouer » dit comment casser la règle.
- Une étape se livre seule. Les étapes 2 à 6 demandent du code du jeu : chacune attend son accord.
- Entrer dans la zone d'une personne est toujours une faute. Personnes neutres. Aucun logo de l'État, aucune promesse de réussite.
- Module partagé : une seule branche ouverte à la fois touche `drone-rules`.

## Étape 1 : trois vols et leurs fiches — **faite le 28/12/2026**
Leçons en données. Seul code ajouté au jeu : la silhouette d'une personne (ci-dessous) et le pilote d'essai. Sur le terrain d'école, par temps calme, avec le drone des leçons, en mode Angle (aucun essai ne part sans assistance active : contrôle déjà dans le moteur).

| Livré | Contenu |
|---|---|
| `extensions/etherfpv.base/data/lessons/a2-un-pour-un.toml` | une personne simulée est debout à gauche du couloir, à 55 m du départ et dans l'image : monter à 20 m, avancer jusqu'à la borne 100 en restant à 30 m d'elle et sous 30 m de haut, puis monter à 60 m dans le cadre. Aucune borne haute de distance |
| `…/a2-arret.toml` | passer la borne 40 entre 8 et 10,5 m/s, s'arrêter en moins de 25 m [supposé] |
| `…/a2-basse-vitesse.toml` | 40 m depuis le départ sans dépasser 3 m/s ; la consigne dit que la lenteur ne donne jamais droit aux 5 m |
| `docs/formation-a2/fiches/*.toml` | trois fiches : l'idée, l'exemple, le piège, la limite, la règle française de l'agglomération, la source, le texte équivalent ; « brouillon non relu » |
| `docs/formation-a2/*.svg` | trois croquis originaux ; la fiche se lit hors du jeu jusqu'à l'étape 2 |
| `etherfpv.base` 1.11.0 | les trois leçons déclarées, empreintes refaites |
| `person_m` dans une leçon, API C 25 | où se tient la personne simulée ; le jeu y dessine une silhouette |

Emplacement : `etherfpv.base`. Une extension séparée passerait par l'installation signée, et le pilote d'essai ne lit que `etherfpv.base` ; à déplacer quand `etherfpv.telepilote-fr` existera.

### La personne se voit
On n'apprend pas à garder ses distances avec quelqu'un qu'on ne voit pas. Une leçon peut déclarer `person_m`, le point du sol où se tient une personne simulée. Le jeu y dessine une silhouette debout de 1,75 m, en formes simples comme la manche à air : jambes, buste, bras, tête, sans visage, couleurs neutres. Elle n'existe que dans les leçons qui la déclarent. Depuis le 29/12/2026, le drone la heurte (corps dans `drone-core/src/person.rs`), la toucher est une faute dite même après la fin de l'essai, et la distance au sol s'affiche en direct.

- Les règles mesurent depuis des zones posées au même point : un essai le contrôle.
- Elle est à découvert, loin du préau, 27,5 m à l'ouest de la borne 40. Du départ, face au nord, elle est à 43° à gauche : dans l'image. Sous le préau ou à côté, elle était hors de l'image.
- Pour la mettre dans l'image, le cadre a reculé de la borne 60 à la borne 100 : plus près, on ne serait pas à 65 m d'elle. Les seuils n'ont pas changé : 30 m, 1 pour 1, 30 m de haut hors du cadre, cadre de 55 à 65 m.
- Non fait, pour l'étape 6 : sa distance affichée en direct (le jeu ne reçoit pas cette mesure), et le cercle des 30 m dessiné au sol.

### La règle 1 pour 1 dit vrai partout, à toutes les étapes
Corrigé après deux relectures. La première version jugeait avec des boîtes alignées sur le couloir : hors de l'axe, elle punissait « trop près » à 44 m de la personne. La deuxième ne jugeait rien pendant la première étape : on pouvait survoler la personne, monter à 60 m au départ, redescendre et réussir.

- **Fautes « règle »** (« Trop près »), à toutes les étapes : quatre boules de 30 m autour de la personne, tous les 10 m de haut. Une boule ne déborde jamais des 30 m : la faute ne punit jamais une position permise. Entre deux boules, il manque au plus 0,5 m.
- **Fautes « consigne »**, à toutes les étapes : au-dessus de 30 m hors du cadre. Elles couvrent toute position plus haute que loin. Leur conseil dit ce que l'élève a fait, pas que la règle est enfreinte : à 31 m de haut et 55 m de la personne, elle ne l'est pas. Monter trop tôt une fois à la borne 100 a son propre conseil, qui ne dit pas « avant la borne ».
- Un essai parcourt toute la carte, tous les 2 m et à chaque mètre de haut, pour chacune des trois étapes : aucune faute « règle » sur une position permise, aucune position acceptée en infraction, aucune infraction de plus de 0,5 m sans faute.
- Un essai général viole chaque règle à chaque étape des trois leçons.

**Ce que le moteur ne sait pas exprimer** : une distance mesurée au sol. Ses zones sont des boules et des boîtes ; la vraie règle est un cylindre de 30 m et un cône à 45°. Les boules approchent le cylindre ; le cône n'est tenu que par la consigne du cadre, plus sévère que la règle. **Plus petit ajout proposé, non codé** : une mesure `person_margin_m`, égale à la distance au sol jusqu'à la personne moins la plus grande de 30 m et de la hauteur — déjà prévue pour P4 par la conception pratique. Une seule condition `person_margin_m < 0` remplacerait les quatre boules et les quatre boîtes, et donnerait la distance à afficher.

### L'arrêt : vitesse permise et distance accordées par le calcul
Valeurs supposées : 1 s de réaction, puis un freinage de 4 m/s². À la vitesse v, il faut v + v²/8 mètres : 22,5 m à 10 m/s, 24,3 m à 10,5 m/s, 26,1 m à 11 m/s, 30 m à 12 m/s. Limite : 25 m. Élan permis : de 8 à 10,5 m/s, la plus grande vitesse où ce calcul tient dans la limite. À toute vitesse permise, ce pilote-là réussit ; un essai le contrôle, et la fiche porte les mêmes nombres.

### Essais
`rust/crates/drone-rules/tests/a2.rs`. Chaque règle est cassée dans l'essai même, sur une copie du fichier : la faute doit alors passer.

| Essai | Attendu | Vu échouer |
|---|---|---|
| Lecture des trois fichiers | acceptés, réécrits à l'identique | `weather = "rafales"` : refusé |
| 1 pour 1, bon vol ; aussi bien plus loin (125 m devant) | réussite | — |
| La personne | là d'où les règles mesurent ; à découvert ; dans l'image au départ ; place recalculée depuis le fichier de la carte | `person_m` à 10⁹ m : refusé |
| 1 pour 1, à chaque étape : à 29 m dans six directions, survol à 10 m ; à 31 et 44 m | échec « Trop près » ; aucune faute | boules de 20 m : plus d'échec ; fautes de l'étape 1 retirées : rouge |
| 1 pour 1, montée avant la borne 100 ; dès le décollage ; à la borne avant les 2 s | échec, chacun avec son conseil | « au-dessus de 30 m » relevé : plus d'échec |
| 1 pour 1, sortie du cadre par le haut, l'arrière ou l'ouest ; par l'est ou plus loin | échec avec son conseil ; aucune faute | plafond retiré : plus d'échec |
| 1 pour 1, toute la carte, trois étapes | la règle dit vrai partout (ci-dessus) | cadre trop haut ; fautes de l'étape 1 retirées : rouge |
| Chaque règle à chaque étape, trois leçons | échec ; l'étape jugée des 3 m/s ne s'ouvre qu'au départ | fautes de l'étape 1 retirées : rouge ; zone de départ retirée : réussite |
| Arrêt : 8 à 10,4 m/s, 1 s de réaction, 4 m/s² ; freinage de 2 m/s² ; réaction de 2 s | réussite ; échec ; échec | limite à 400 m : réussite ; élan permis jusqu'à 12 m/s : le pilote du calcul échoue |
| Arrêt, borne passée à 6 ou à 11 m/s | l'étape ne s'ouvre pas | seuil à 5 m/s : elle s'ouvre |
| 3 m/s : 2,5 m/s ; pointe à 4 m/s de 0,2 s ; de 0,5 s | réussite ; réussite ; échec et conseil | tolérance d'une seconde : réussite |
| Fiches | champs, règle française, source, date à six mois, croquis avec son texte équivalent | texte équivalent vidé : rouge |
| Chiffres des fiches | recalculés et comparés aux leçons, élan permis compris | 48 changé en 50 : rouge |
| API C, `scripts/essai-c.sh vol` | la personne de « un pour un » est à 37,5 m à l'ouest et 40 m au nord du départ ; aucune dans la leçon 2 | lancé une fois, réussi ; non cassé |
| Vols avec le vrai Betaflight, `scripts/vols.sh` | par leçon, un bon vol réussit, un vol fautif échoue avec le conseil attendu, le rejeu redit la même fin | voir ci-dessous |

Vols automatiques du 28/12/2026, sans Unreal [Mesuré, un vol chacun] :
- 1 pour 1 : réussite ; montée au-dessus de 30 m à 40 m devant : échec avec le bon conseil.
- Arrêt : borne passée à 9,2 m/s, une seconde sans rien changer, puis cabré de 30° : arrêt en 16,3 m, réussite. Cabré de 2° seulement : 27,0 m, échec.
- 3 m/s : réussite à 2,3 m/s, échec à 5 m/s.
- Des vols d'essai ont dû être corrigés, pas les leçons : le pilote ralentissait avant la borne, tenir un point lointain n'avance qu'à 1,4 m/s, et il ne restait pas arrêté assez longtemps.

Dans le jeu, `scripts/unreal.sh essai-lecon a2`, le 28/12/2026 [Mesuré, un vol chacun, captures regardées] : les trois leçons sont volées jusqu'au bilan et réussies ; la consigne de l'étape jugée est lue à l'écran, en français, et en anglais pour l'arrêt ; la silhouette est posée là où la leçon le dit, haute de 1,75 m, et absente des deux autres leçons. Vu échouer avant de réussir : pilote d'essai resté en Acro, puis élan hors de la vitesse permise (deux fois). Constats sur les captures :
- les textes tiennent sur deux ou trois lignes et se lisent ; la hauteur est affichée en mètres, le cadre et la zone d'arrivée sont dessinés ;
- la vitesse est affichée en km/h seulement : les consignes donnent aussi les km/h ;
- le conseil de l'arrêt dit que 25 m est une limite supposée, pas une règle ;
- au départ, la personne est dans l'image, à gauche de la manche à air ; à 55 m, elle est petite, une trentaine de points de haut : le cercle des 30 m au sol la rendrait plus lisible ;
- à 50 m de haut, tout est noir sous l'horizon : la carte s'arrête à 150 m et le sol prolongé (`DroneSim.Horizon`) était coupé par défaut. Corrigé le 29/12/2026 : allumé hors des forêts.

Ce qui manque encore, et qui est dit à l'élève : la fiche dans le jeu, la distance à la personne et le cercle des 30 m, le chiffre mesuré au bilan. Aucun écran du jeu ne dit encore que ces vols ne remplacent ni l'examen ni l'autoformation : c'est écrit dans les fiches, hors du jeu, jusqu'à l'étape 2.

## Étape 2 : la fiche et la figure dans le jeu
Écran `Formation > Parcours A2 > séance`. Les trois figures sont dessinées directement par le code de l'écran, avec les couleurs du thème ; pas de format de figures tant qu'il n'y en a pas une dizaine.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Échelle | une figure « à l'échelle » a un seul rapport mètres / écran sur les deux axes | étirer un axe |
| Thèmes | contraste 4,5 du texte et 3 des traits, en nuit et en jour, calculé sur les couleurs du thème | prendre la couleur « discret » pour un texte |
| Sans la couleur | figure rendue en gris : chaque zone garde un motif ou un nom distinct | retirer les hachures |
| Texte équivalent | celui de la fiche est lu par l'écran | le vider |
| Séance complète à la manette seule, textes à 150 % | fiche, vol, questions, bilan | — |
| Captures d'écran des trois figures, nuit et jour | regardées | — |

## Étape 3 : le parcours, la marque « maîtrisé », le lien erreurs → exercices
Carnet de route, une seule marque « maîtrisé » (vol réussi 3 fois sur 5 et questions justes deux jours différents), proposition d'un vol après deux erreurs sur une ligne (conception §6, §7). Demande la progression A2 de `drone-theory`.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Chaque ligne du programme A2 | a une fiche ; sinon échec avec la liste des lignes nues | retirer une fiche |
| Deux erreurs sur b3iii parmi trois réponses | J1 proposé, jamais imposé ; une erreur : rien | seuil à 1 |
| Question d'après vol | jamais de la famille d'une question ratée | une seule famille dans la banque d'essai |
| « Maîtrisé » | deux bonnes séries le même jour : non ; deux jours : oui ; horloge reculée : rien de gagné | compter les réponses, pas les jours |
| Temps passé | dix heures de jeu sans réussite : aucune marque, aucun point | — |
| Textes | aucun des mots interdits (« officiel », « agréé », « garanti », reproche) dans les écrans | en ajouter un |

## Étape 4 : le vent (J6, P7)
Lever le refus « temps calme » des leçons ; mesure `wind_mps`. J7, derrière un bâtiment, est repoussé (audit).

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Leçons existantes | toujours acceptées et rejouées à l'identique | — |
| J6 en vol automatique, manches lâchés | dérive mesurée plus grande à 40 m qu'à 5 m, dans le sens du vent | vent nul : l'essai rougit |
| Bulletin de P7 | la décision juste change avec la graine ; rafale au-dessus de la limite : « Voler » est une faute | — |

## Étape 5 : l'énergie (P8)
Charge imposée, mesure `battery_left`, trace du vol au bilan. J10, masse ajoutée, est repoussé (audit).

| Essai | Attendu | Le voir échouer |
|---|---|---|
| P8 en vol automatique | le nombre de tours prévu réussit, un de trop échoue, sinon l'exercice est retiré (déjà approuvé) | vent nul |
| Bilan | aucun chiffre du jeu sans la mention « dans le jeu » | retirer la mention |

## Étape 6 : les personnes et la perte de liaison (P4, P5, P9), l'entraînement (J4, J5, J13)
Après les silhouettes (étape F de la pratique). J1 est alors remplacé par P4. J4 et J5 sont en données et peuvent venir plus tôt si l'utilisateur le demande.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Ceux de la pratique, étapes D à F | inchangés | — |
| Chapitre « Entraînement » | la phrase « ne compte pas pour ta déclaration » est sur chaque écran | la retirer d'un écran |

## Hors plan
Approche à 5 m en basse vitesse, froid simulé, vue depuis le sol, estimation des distances à l'œil, classement entre élèves : écartés par la conception (§9).

## Avant toute publication
Relecture des fiches par l'utilisateur et par un télépilote formé ; relecture des sources dans le mois ; essai avec trois à cinq débutants, comme prévu par la pratique (§8).
