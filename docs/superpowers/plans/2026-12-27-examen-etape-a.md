# Préparation à l'examen de télépilote, étape A : plan

**But** : dans un terminal, sans le jeu, un débutant passe un diagnostic A1/A3, lit la fiche de ses thèmes faibles et révise des questions au bon rythme.

**Document** : conception de la formation de télépilote et son complément pratique, approuvés le 27/12/2026. Règles de test : `docs/tests.md`. Tâche de fond : le simulateur passe avant.

## Contraintes communes
- `drone-theory` : calcul pur. La date et la graine viennent de l'appelant ; ni horloge, ni disque.
- **Le contenu reste hors de git** (`/theory-local/`) jusqu'à sa relecture par un télépilote formé. Le dépôt ne contient que des exemples inventés pour les essais.
- Tout le contenu est en `draft`. L'examen blanc reste fermé.
- Aucune question copiée. Une règle sans source officielle ouverte ne devient pas une question.

## Décisions prises pour cette étape
| Décision | Raison | Si c'est faux |
|---|---|---|
| Tirage et mélange par BLAKE3 de la graine et de l'identifiant | Même graine, même tirage, quel que soit l'ordre des fichiers | Remplacer une fonction |
| Progression enregistrée après chaque réponse, avec `doc-store` | Un arrêt brutal perd au plus la question en cours | Enregistrer par séance |
| Une question ratée au diagnostic revient le jour même | Le diagnostic ne montre pas la correction | Un jour, comme en révision |
| Une bonne réponse donnée avant l'échéance ne l'éloigne pas | Répéter dix fois le même jour n'est pas savoir | Une ligne |
| Une réponse datée dans le futur est à revoir maintenant | Sinon une horloge avancée par erreur bloque ses questions pour longtemps. En contrepartie, une horloge reculée repose des questions trop tôt, contre l'essai prévu par la conception | `Memory::is_due` |
| 10 questions par séance, dont 3 places pour les nouvelles | Les échues ne doivent pas empêcher d'avancer | Deux constantes |
| Jour en temps universel | Une séance finie juste après minuit compte pour la veille | Lire le fuseau |
| Champs `pool` et `exercise` absents | Ils servent à l'A2 et aux vols, qui n'existent pas encore | À ajouter avant de publier le format |

## Points à surveiller
1. Mélange des choix qui décale la bonne réponse ou son explication.
2. Horloge fausse : aucune question bloquée, aucune autre échéance changée.
3. Question corrigée entre deux séances : l'ancien résultat ne vaut plus.
4. Contenu expiré : montré « à vérifier », jamais comme une règle sûre.

### Tâche 1 : contenu
- [x] Fiches et questions lues en TOML ; champ inconnu, source absente, date incohérente, réponse hors liste : refusés, avec le nom de l'élément.
- [x] Fiche de plus de 300 mots, avec image, code ou balise : refusée. Un thème sans fiche : refusé.

### Tâche 2 : tirage, correction, révision
- [x] Choix mélangés 1 000 fois : la réponse et `why_wrong` suivent.
- [x] Diagnostic : 18 questions, 2 par thème, même graine, même tirage.
- [x] Échéances 1, 3, 7, 14, 30 jours ; une erreur ramène à 1 jour ; les ratées d'abord, jusqu'à deux bonnes de suite.
- [x] Horloge avancée par erreur puis remise à l'heure : les questions datées dans le futur sont reposées, les autres gardent leur échéance.

### Tâche 3 : commande `theory-cli`
- [x] `diagnostic`, `fiche`, `reviser`, `controler` ; rappel complet au lancement.
- [x] Arrêt brutal : les réponses déjà données sont gardées.
- [x] Une question ratée revient en fin de séance.

### Tâche 4 : contenu privé
- [x] 9 fiches et 27 questions originales, sources ouvertes, calculs refaits, `controler` sans erreur.

## Lancer
Depuis la racine du dépôt, avec le contenu privé dans `theory-local/` :
`cargo run --manifest-path rust/Cargo.toml -p theory-cli -- diagnostic`, puis `fiche THEME`, `reviser [THEME]` ou `controler`.

## Reste pour l'étape B
Relecture par un télépilote formé, 33 questions de plus (dont l'âge de 14 ans et la validité de 5 ans, présents dans les fiches seulement), examen blanc.
