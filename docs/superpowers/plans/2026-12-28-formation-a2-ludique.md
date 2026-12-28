# Formation A2 / BAPD par le jeu : plan

**But** : préparer l'examen A2 par des séances courtes : une notion illustrée, un vol qui la fait sentir, des questions liées, un bilan.

**Document** : `docs/superpowers/specs/2026-12-28-formation-a2-ludique-design.md` (« la conception »), **à approuver avant toute étape**. Il complète la formation de télépilote et sa partie pratique. Tâche de fond : elle ne retarde ni le réalisme ni les extensions.

**Rappel affiché partout** : le jeu aide à comprendre et à s'entraîner. Il ne remplace ni l'examen, ni l'autoformation avec un vrai drone ; aucun vol dans le jeu ne compte pour la déclaration.

## Contraintes
- Les questions de l'examen restent privées, dans la branche `formation-a2`. Ici : aucune question, seulement le lien par la ligne du programme.
- Tout seuil est « supposé » tant qu'il n'a pas été essayé avec des débutants. On ne change jamais un seuil pour faire passer un essai.
- Chaque essai doit pouvoir échouer pour une vraie raison : la colonne « le voir échouer » dit comment casser la règle.
- Une étape se livre seule. Les étapes 2 à 6 demandent du code : chacune attend son accord.
- Entrer dans la zone d'une personne est toujours une faute. Personnes neutres. Aucun logo de l'État, aucune promesse de réussite.
- Module partagé : une seule branche ouverte à la fois touche `drone-rules`.

## Étape 1 : trois vols et leurs fiches, en données seulement
Aucun code du jeu. Vols J1, J2, J3 de la conception (§5.1), sur le terrain d'école, par temps calme, avec le drone des leçons.

| Livré | Contenu |
|---|---|
| `a2-un-pour-un.toml` | J1 : tenir 30 m à 20 m de haut, puis reculer avant de monter à 60 m |
| `a2-arret.toml` | J2 : passer une borne à 8 m/s, s'arrêter en moins de 40 m |
| `a2-basse-vitesse.toml` | J3 : 40 m sans dépasser 3 m/s |
| trois fiches | l'idée, l'exemple, le piège, la source, le texte équivalent de l'illustration ; statut « brouillon non relu » |
| trois figures | d'après les croquis `un-pour-un.svg`, `distance-arret.svg`, `basse-vitesse.svg` ; en attendant l'étape 2, la fiche se lit hors du jeu avec son croquis |
| déclaration dans l'extension | les trois leçons, puis `drone-headless contenu … --sceller` |

Emplacement : décision 3 de la conception (extension `etherfpv.telepilote-fr`, sinon `etherfpv.base`).

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Lecture des trois fichiers | acceptés, puis réécrits à l'identique | mettre `weather = "rafales"` : refus « temps calme » |
| J1, trajectoire fabriquée juste (48 m puis 70 m) | réussite | — |
| J1, arrêt à 25 m de la personne | échec, conseil « Trop près » | réduire la boîte de 30 m à 20 m : l'essai doit devenir rouge |
| J1, montée à 60 m sans reculer | échec, conseil « Recule avant de monter » | retirer une marche : la montée à 45 m de distance passe, l'essai rougit |
| J1, les marches contre la règle | pour 1 000 points tirés d'une graine, aucune position plus haute que loin n'est acceptée dans l'axe du couloir | décaler une marche de 5 m |
| J2, freinage à 4 m/s² | réussite ; à 0,5 m/s², échec et conseil | porter la limite de 40 m à 400 m |
| J2, passage de la borne à 6 m/s | l'étape ne s'ouvre pas | baisser le seuil à 5 m/s |
| J3, 40 m à 2,5 m/s | réussite ; une pointe à 4 m/s pendant 0,5 s : échec et conseil | porter la tolérance de 0,3 s à 1 s |
| Vols avec le vrai Betaflight (`drone-headless lecon`) | par leçon, un bon vol réussit et un vol fautif échoue avec le conseil attendu ; le rejeu du journal redit la même fin | **si le bon vol ne réussit pas en automatique, la leçon est revue ou retirée**, le seuil n'est pas assoupli |
| Chiffres des fiches et des figures | recalculés par l'essai : max(30 ; hauteur) ; 8 + 8 = 16 m et 16 + 32 = 48 m ; 5 ÷ 3 = 1,7 s | changer un chiffre dans une fiche |
| Contrôle des fiches | source, date et texte équivalent présents ; expiration à six mois | retirer le texte équivalent |
| `scripts/verifier.sh complet` | réussi | — |

Fin d'étape : les trois vols sont dans la liste des leçons du jeu. Ce qui manque encore, et qui est dit : la fiche dans le jeu, la personne visible, le chiffre mesuré au bilan.

## Étape 2 : la fiche et la figure dans le jeu
Format « figure » en données (conception §4.5), dessin par `DroneUi`, écran `Formation > Parcours A2 > séance`.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Lecture d'une figure | formes hors du cadre, étiquette sans traduction, texte équivalent absent : refus | retirer `alt` |
| Échelle | une figure « à l'échelle » a un seul rapport mètres / écran sur les deux axes | étirer un axe |
| Thèmes | contraste 4,5 du texte et 3 des traits, en nuit et en jour, calculé sur les couleurs du thème | prendre la couleur « discret » pour un texte |
| Sans la couleur | figure rendue en gris : chaque zone garde un motif ou un nom distinct | retirer les hachures |
| Séance complète à la manette seule, textes à 150 % | fiche, vol, questions, bilan | — |
| Captures d'écran des trois figures, nuit et jour | regardées | — |

## Étape 3 : le parcours, les médailles, le lien erreurs → exercices
Carnet de route, médailles bronze, argent, or, proposition d'un vol après deux erreurs sur une ligne (conception §6, §7). Demande la progression A2 de `drone-theory`.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Chaque ligne du programme A2 | a une fiche ; sinon échec avec la liste des lignes nues | retirer une fiche |
| Deux erreurs sur b3iii parmi trois réponses | J1 proposé, jamais imposé ; une erreur : rien | seuil à 1 |
| Question d'après vol | jamais de la famille d'une question ratée | une seule famille dans la banque d'essai |
| Argent | deux bonnes séries le même jour : pas d'argent ; deux jours : argent | compter les réponses, pas les jours |
| Or | horloge reculée : aucune médaille gagnée | lire l'horloge directement |
| Temps passé | dix heures de jeu sans réussite : aucune médaille, aucun point | — |
| Textes | aucun des mots interdits (« officiel », « agréé », « garanti », reproche) dans les écrans | en ajouter un |

## Étape 4 : le vent (J6, J7, P7)
Lever le refus « temps calme » des leçons ; mesure `wind_mps` ; pour J7, une carte avec un bâtiment et le vent d'obstacle en jeu, d'abord vérifié.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| Leçons existantes | toujours acceptées et rejouées à l'identique | — |
| J6 en vol automatique, manches lâchés | dérive mesurée plus grande à 40 m qu'à 5 m, dans le sens du vent | vent nul : l'essai rougit |
| J7 | sortie de l'abri : écart mesuré plus grand qu'en terrain nu, **sinon J7 est retiré** | retirer le bâtiment |
| Bulletin de P7 | la décision juste change avec la graine ; rafale au-dessus de la limite : « Voler » est une faute | — |

## Étape 5 : l'énergie et la masse (P8, J10)
Charge imposée, mesure `battery_left`, drone lesté fait par l'atelier, trace du vol au bilan.

| Essai | Attendu | Le voir échouer |
|---|---|---|
| P8 en vol automatique | le nombre de tours prévu réussit, un de trop échoue, sinon l'exercice est retiré (déjà approuvé) | vent nul |
| J10 | écart de distance d'arrêt d'au moins 20 % entre les deux drones, sinon J10 est retiré | même masse |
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
