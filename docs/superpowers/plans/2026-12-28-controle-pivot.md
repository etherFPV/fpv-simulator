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

## Prédictions à vérifier, sans rien régler ensuite
- [ ] Avertissement au trou de dalle, tracés a et b.
- [ ] Aucun avertissement sur les vols réussis : plongée, `anneau-10`, `maison-controle`, `maison`, `terrain-ecole`.
- [ ] Verdict de chaque carte, avant et après. Une prédiction fausse s'écrit ici ; ni la règle ni la carte ne change.
