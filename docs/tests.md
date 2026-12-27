# Tests : règles et budget

But : attraper les vraies erreurs sans ralentir le développement.

## Quoi tester

- **Oui** : formats de fichiers et de paquets, calculs physiques, repères et signes, cas d'erreur visibles par l'utilisateur, tout bug corrigé.
- **Non** : accesseurs, code qui se contente d'appeler une bibliothèque, texte exact d'un message, détails internes.
- Un test vérifie un comportement et peut échouer pour une vraie raison. S'il fait double emploi, il est supprimé.
- On l'écrit avant le code et on le voit échouer. Pas de seuil de couverture.

## Deux niveaux

| Niveau | Quand | Budget |
|---|---|---|
| Rapide : `scripts/verifier.sh` | avant chaque commit | 60 s, 5 s par test |
| Complet : `scripts/verifier.sh complet` | fin de tâche, avec le vrai Betaflight | 5 min |

Un essai qui demande Betaflight, Unreal ou plus de 5 s porte `#[ignore]` et n'est lancé qu'au niveau complet.

## Mesures de temps

Au niveau complet, `scripts/mesurer.sh` lance seuls, avant les autres essais, le coût d'un pas (`cout budget`) et la cadence avec Betaflight (60 s). Il note les cœurs pris par d'autres programmes et exige la priorité temps réel. Au-delà de 2 cœurs [supposé], ou sans cette priorité, le résultat est « NON MESURABLE » : le contrôle complet finit alors par « INCOMPLET », code 3. Ce n'est pas une réussite : relancer sur une machine calme, sans toucher aux seuils.

## Surveillance

Le script affiche la durée de chaque étape et la compare au budget, puis garde un historique local dans `travail/mesures.csv`. Un dépassement avertit sans bloquer. S'il se répète trois fois : accélérer, déplacer au niveau complet ou supprimer le test le plus lent, avant d'en ajouter d'autres.

`scripts/productivite.sh` réunit les historiques de toutes les copies de travail et signale les étapes qui ralentissent. À lancer en fin d'étape du projet.

Une seule relecture complète par étape du projet, pas à chaque commit.
