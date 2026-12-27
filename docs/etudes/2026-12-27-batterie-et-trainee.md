# Drone de référence : batterie et traînée verticale

Suite de `2026-12-27-drone-de-reference.md`. Deux questions, sur les 24 vols de **calage** seulement (TII Racing, CC BY 4.0). Rien n'est changé dans la physique ni dans la fiche : cette étude propose, sans appliquer.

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
