# Drone de référence : batterie et traînée verticale

Suite de `2026-12-27-drone-de-reference.md`. Deux questions, sur les 24 vols de **calage** seulement (TII Racing, CC BY 4.0). Rien n'est changé dans la physique ni dans la fiche : cette étude propose, sans appliquer.

**En bref**
- **Batterie : modèle insuffisant, résistance non tranchée.** L'erreur dépasse 0,3 V sur 21 vols sur 24, et les montages demandent des résistances de 0,65 à 2 fois la nôtre.
- **Traînée verticale : à peine contrainte.** Selon la règle, 0,015 à 0,030 m² restent possibles, sans borne haute trouvée. La vitesse maximale calculée va alors de 141 à 191 km/h.
- **Aucune valeur n'est proposée.**

## Protocole, écrit avant la mesure

### A. Le modèle prédit-il la tension de la batterie ?
- **Mesure** : `vbat`, notée à 50 Hz par pas de 0,1 V. Betaflight 4.3.1 la lisse avant de l'envoyer : premier ordre, 1/3 Hz, soit 0,48 s (valeur d'usine, absente de la liste des réglages changés).
- **Prédiction** : régimes calculés par `drone-compare` avec la fiche, couple de l'hélice, puis courant du moteur et tension du pack. La charge de départ se lit sur la tension avant le décollage. Ensuite, rien n'est recalé. Le résultat passe par le même filtre.
- **Variantes** : R0 et R1 multipliées ensemble par 0,25 à 2.
- **Limite connue d'avance** : seul le produit résistance × courant se voit. Un courant faux de 10 % donne une résistance fausse de 10 %.

**Règle.**
1. Le modèle est jugé bon si l'erreur efficace est de 0,3 V au plus sur chaque vol. Limite supposée : 0,3 V font 1,3 % de tension.
2. Une autre résistance n'est proposée que si les valeurs préférées des quatre montages tiennent à 15 % de leur moyenne, si la valeur commune améliore au moins 16 vols sur 24, et si aucun montage n'empire de plus de 0,05 V.
3. Sinon : non tranché.

### B. Les vols fixent-ils la traînée verticale ?
- CdA z figé à 0,010, 0,015, 0,020, 0,023, 0,025 et 0,030 m². À chaque fois, on réajuste de la même façon ct à J = −0,3 et 0,45, le centrage, le retard et la masse. Mêmes poids que l'étape 7.
- ct à J = 0,9 n'est pas ajusté : on note d'abord quelle part des vols dépasse J = 0,45.

**Règle.** Si l'erreur axiale totale bouge de moins de 0,2 point entre toutes les valeurs, et de moins de 1 point au-dessus de 12 m/s, les vols ne peuvent pas trancher. Sinon, l'intervalle retenu est celui des valeurs à moins de 0,2 point de la meilleure. Dans les deux cas, on donne la vitesse maximale que chaque valeur entraîne.

## Résultats

### A. Tension
Avec la fiche, erreur efficace en V :

| Montage | Vols | Courant moyen calculé | Erreur, fiche | Sens de l'erreur | Facteur préféré | Erreur alors |
|---|---|---|---|---|---|---|
| 0, autonomes, circuits simples | 8 | 10 à 19 A | 0,36 | Tension prédite trop haute | 1,15 | 0,32 |
| 1, autonomes, grand circuit | 4 | 18 à 19 A | 0,86 | Trop haute | 1,60 | 0,36 |
| 2, pilotés, circuits simples | 8 | 9 à 10 A | 0,53 | Trop haute | 2,00, bord de l'essai | 0,20 |
| 3, pilotés, grand circuit | 4 | 47 à 63 A | 1,29 | Trop basse, jusqu'à 3,4 V | 0,65 | 0,59 |

- **Point 1 de la règle : raté.** 3 vols sur 24 tiennent dans 0,3 V (01a, 02a et 06a).
- **Point 2 : raté.** Les facteurs vont du simple au triple. La valeur commune, 0,85, n'améliore que 4 vols sur 24.
- **Verdict : non tranché.** Aucune résistance unique ne convient.
- **Essais de solidité**, faits après coup : sans le filtre, 0,95, 1,40, 1,90 et 0,55 ; avec 25 W d'électronique au lieu de 10, 1,10, 1,60, 1,85 et 0,65. Même verdict.
- La relecture indépendante trouvait 1,25, 1 et 0,5 selon le montage, par un autre calcul. Les valeurs diffèrent des miennes, la contradiction reste.

**Lecture [Supposé].** À faible courant il manque de la chute de tension, à fort courant il y en a trop. Une résistance seule ne peut pas faire les deux. Suspects : la courbe de tension à vide, la charge de départ, une résistance qui baisse quand la batterie chauffe, ou un courant calculé trop fort à haut régime (+12 % au banc à 80 % des gaz). Le montage 3, le plus proche du plein gaz, est le seul à demander moins de résistance : il va dans le sens des 7,5 de poussée/poids publiés, sans suffire à le prouver.

**Conséquence pour l'étude de calage** : elle impose à ses rejeux la tension notée. Or celle-ci est lissée sur 0,48 s : dans une relance, la vraie tension est plus basse que la valeur utilisée. Effet non mesuré.

### B. Traînée verticale
0,35 % seulement des mesures dépassent J = 0,45. À la vitesse maximale calculée, J vaut environ 0,6 à 0,7 : ct y est donc extrapolé, et ct à J = 0,9 n'est pas mesurable ici.

| CdA z, m² | Erreur axiale | Au-dessus de 12 m/s | ct à −0,3 | ct à 0,45 | Vitesse maximale | Si ct à 0,9 vaut 0,2 au lieu de 0 |
|---|---|---|---|---|---|---|
| 0,010 | 9,9 % | 15,8 % | 0,87 | 0,53 | 182 km/h | 223 km/h |
| 0,015 | 9,8 % | 15,4 % | 0,86 | 0,55 | 166 | 191 |
| 0,020 | 9,7 % | 15,1 % | 0,85 | 0,58 | 155 | 173 |
| 0,023 (fiche) | 9,7 % | 15,0 % | 0,84 | 0,60 | 150 | 165 |
| 0,025 | 9,7 % | 14,9 % | 0,83 | 0,61 | 148 | 160 |
| 0,030 | 9,6 % | 14,6 % | 0,82 | 0,64 | 141 | 151 |

- **Règle** : l'erreur bouge de 0,3 point en tout et de 1,2 point en vitesse, juste au-dessus des seuils de 0,2 et 1. Les vols écartent donc 0,010, de peu. 0,015 à 0,030 restent. La meilleure valeur est au bord de l'essai : aucune borne haute.
- **Prudence** : avec ces poids, l'ajustement sacrifie la force aux rotations (9,7 % au lieu de 8,7 % sans toucher à ct). Essai fait après coup, forces seules : 8,7 à 8,5 % en tout, 12,3 à 11,6 % en vitesse. Sous les seuils, donc plus rien n'est tranché. ct à −0,3 y passe de 0,82-0,87 à 1,08-1,14 : même sa direction dépend des poids choisis.
- **Traînée et ct se compensent** : plus de traînée, plus de poussée à J = 0,45, même erreur.
- **179 km/h** : atteignable avec 0,010 à 0,020 selon ct à grande avance. Ces vols ne disent pas quel couple est le bon.

## Proposition
1. Ne changer ni la résistance, ni CdA z, ni ct.
2. **Batterie** : chercher un relevé publié de décharge à plusieurs courants pour un pack voisin (1300 à 1500 mAh, 6S), avec licence. Il fixerait la tension à vide et la résistance séparément.
3. **Poussée à grande avance** : chercher une soufflerie publiée d'hélice 5 pouces à fort pas, jusqu'à J = 0,9 au moins. Avec ct fixé, les vols pourraient mieux borner CdA z.
4. D'ici là, poussée/poids et vitesse maximale restent des écarts connus, et la vitesse de pointe du drone de référence ne doit pas être présentée comme fiable.

## Refaire
Vols de contrôle jamais lus.
1. `drone-compare <données> extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml --set duty=0.029 --weights 1,1,3,.4,.4,.2 --fit cg,delay,load --dump <sorties>`
2. `python3 -I essais/batterie/tension.py extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml <sorties>`
3. Traînée : même commande que 1, sans `--dump`, avec `--set cdz=…` et `--fit cg,delay,load,ct0,ct2`. Forces seules : `--weights 1,1,3,0,0,0 --fit delay,load,ct0,ct2`.
