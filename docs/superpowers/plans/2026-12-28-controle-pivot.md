# Contrôle : le temps de pivot, plan

**But** : le contrôle suppose que la poussée se retourne aussitôt. Il doit dire où le drone n'a pas le temps de pivoter et n'a pas la place de s'écarter.

Règle, valeurs et niveau écrits le 28/12/2026 **avant** de regarder le verdict des cartes. Seule la ligne de `bando-freestyle-course` a servi à les établir.

## Ce qu'un pivot coûte
| Grandeur | Valeur | Origine |
|---|---|---|
| Vitesse de rotation la plus forte, 5 pouces de référence | 533 °/s | réglages publiés : `rc_rate` 80, `srate` 70, soit 200 × 0,8 / (1 − 0,7) |
| Même vitesse, `5inch-6s` et `whoop-65-1s` | 670 °/s | réglages d'usine de Betaflight |
| Montée à 533 °/s, moteurs compris | 31 à 49 ms | calculée avec les trois fiches (inertie, bras, moteurs), roulis et tangage, commandes de 5 et 60 % |
| Demi-tour complet, départ et arrêt compris | 180 / 533 + 0,04 = **0,38 s** | calculé ; appliqué aux trois drones [supposé] |

## Comparaison avec le vol
Ligne livrée, 12 vols déjà enregistrés à 100 %, `5inch-6s` non calé.

| Endroit | Poussée demandée | Écart mesuré, moyen et plus grand | Dérive de la règle |
|---|---|---|---|
| Avant le trou | vers le bas 0,32 s, 0,67 g au plus | 0,43 et 0,61 m | 0,21 m |
| Après le trou | deux retournements en 0,3 s, puis 3,4 g | 0,28 et 0,93 m | 0,38 m |
| Entrée de la tour | retournement de 0,28 s en se redressant | 0,38 et 0,45 m, une seconde plus tard | 0,64 m |
| Pied de la plongée | retournements de 0,2 à 0,36 s | 0,29 et 0,35 m | 0,65 m |
| Avant la fenêtre sud | vers le bas 0,32 s, 0,37 g au plus | 0,13 et 0,13 m | 0,12 m |
| Reste du tour | aucun retournement bref | 0,28 m au plus | 0,02 m au plus |

La dérive a le bon ordre de grandeur, à un facteur 2,5 près selon l'endroit, tantôt trop, tantôt trop peu. Elle ne remplace pas un vol.

**Le temps de pivot n'explique pas tout.** Un suivi simplifié du même tracé, avec cette limite de rotation et sans Betaflight, ne s'écarte que de 0,1 m au trou. Dans les vols, gaz à zéro, le drone ressent jusqu'à 3 à 5 g pendant les pivots : Betaflight accélère les moteurs pour tourner, et la poussée part du mauvais côté. Part du pilote d'essai et part de Betaflight : non séparées.

## Règle
1. **Retournement bref** : à partir d'un instant du tracé, la force demandée passe à plus de 90° de sa direction en moins de 0,38 s, puis en revient en moins de 0,38 s. Le drone n'a pas le temps de faire l'aller et le retour ; au-delà de 90°, sa poussée ne peut plus aider.
2. **Dérive** : la part opposée de la force demandée, intégrée deux fois sur 0,38 s depuis le début du retournement. C'est l'écart d'un drone qui coupe les gaz et attend [supposé].
3. **Place** : du début du retournement jusqu'à deux pivots plus tard (dériver, puis corriger), l'obstacle le plus proche doit être plus loin que la dérive, rayon du drone déduit.
4. Sinon, **avertissement** `pivot`, sur l'obstacle, avec la place et la dérive. Pas un refus : 56 vols sur 60 passent le trou, et la dérive est une estimation.

Aucune vitesse estimée ne change. Force demandée : virage, changement de vitesse et pesanteur, sans traînée.

## Prédictions, et ce qui est arrivé
- [x] Avertissement au trou de dalle, tracés a et b : **faux**. Dérive de 0,41 m, place de 0,52 m : la règle ne dit rien là où 4 vols sur 60 touchent.
- [x] Aucun avertissement sur les vols réussis : juste pour la plongée, `anneau-10`, `maison-controle` et `terrain-ecole` ; **faux pour `maison`**, avec 10 avertissements. Dérive annoncée de 0,41 à 0,49 m, écart mesuré en vol de 0,18 m au plus, 3 vols sur 3 réussis.
- [x] Verdicts : aucun ne change, pour 14 cartes et trois drones. Avertissement nouveau aussi sur `base/piece`, mur ouest.

## Décision : la règle n'est pas gardée
Elle se tait sur le seul échec connu et alerte sur une carte qui se vole bien. La régler après coup sur ces deux cas ne prouverait rien : il n'y a qu'un passage raté pour l'établir et pour la vérifier. Le contrôle ne change donc pas. Le code essayé reste dans l'historique, commit `010f041`.

**Ce que la règle calcule** : la part du pivot, c'est-à-dire la dérive d'un drone qui coupe les gaz faute de temps pour se retourner.

**Ce qu'elle ne calcule pas** : l'écart complet en vol. Il contient aussi la poussée des moteurs pendant le pivot, gaz à zéro (3 à 5 g ressentis), et les réactions du pilote d'essai, qui changent d'un vol à l'autre : 0,3 à 0,93 m sur le même tracé.

**Pour reprendre** : séparer d'abord ces deux parts, en vol, avec plusieurs passages à retournement bref ; écrire ensuite une règle et la vérifier sur des passages qui n'ont pas servi à l'établir.

## Comparaison avec la poussée verticale
Programme jetable de la session des cartes, sans traînée, `5inch-6s`, passage du trou :

| Carte | Poussée verticale la plus faible | Retournement au trou |
|---|---|---|
| Livrée | −0,52 g | oui |
| Trou élargi, en préparation | +0,45 g | non : la force reste vers le haut, de 0,46 à 2,35 g |

Le nouveau tracé supprime le retournement au lieu de compter sur la marge. Il reste à voler.
