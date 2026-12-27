# Turbulence de la météo, comparée à du vent réel

**Question** : les intensités de turbulence de la crate `weather` (formules de la norme MIL-F-8785C) ressemblent-elles à celles mesurées à quelques mètres du sol ?

## Règle, écrite avant tout téléchargement
Enregistrée seule, avant d'ouvrir la moindre donnée. Elle ne change plus ensuite ; tout écart forcé par le format des données est noté à part, avec sa raison.

**Écart** = modèle / mesure − 1, sur la médiane. **« Proche »** : 25 % au plus [supposé]. Sinon : « écart ». Toutes les lignes sont données, même mauvaises. Aucune valeur de la crate ne change dans cette étude.

### Source principale
Grant, université Purdue, [doi 10.4231/JP60-BN82](https://purr.purdue.edu/publications/4000) : anémomètres soniques à 2,5 et 5,3 m, terrain agricole plat, statistiques sur 100 s, de 2013 à 2021.

1. Lire d'abord le dictionnaire de données. S'il manque le vent moyen, une variance ou les covariances u'w' et w'T' : ne pas deviner, passer à la source de recoupement.
2. Garder une période si, aux deux hauteurs, les valeurs existent et sont possibles (vent de 0 à 40 m/s, variances positives), et si :
   - vent à 2,5 m de 2 à 8 m/s ;
   - air presque neutre à 2,5 m : `abs(z/L) < 0,05`, avec `u*² = √(u'w'² + v'w'²)`, `L = −u*³·T/(0,4·9,81·w'T')`, T en kelvins ;
   - z0 entre 0,0002 et 0,5 m, avec `ln z0 = (U₂·ln z₁ − U₁·ln z₂)/(U₂ − U₁)`. Hauteur des cultures ignorée : limite connue.
3. Mesure, par période et par hauteur : σu/U, σv/U, σw/U. u est le long du vent moyen de la période ; les covariances servent à tourner les axes si besoin.
4. Modèle, pour la même période : `σw/U(z) = 0,1·ln(6,096/z0)/ln(z/z0)` et `σu = σv = σw·rapport(z)`, puis multiplié par la perte due à la durée de 100 s. Cette perte se calcule avec la crate : écart type sur 100 s au vent médian des périodes gardées, divisé par l'écart type total.
5. Comparer les six médianes. Donner aussi les quartiles et le nombre de périodes.

### Source de recoupement
Stiperski et Calaf, [doi 10.5281/zenodo.6670056](https://zenodo.org/records/6670056) : σu/u*, σv/u* et σw/u* sur 13 sites.

1. Sites plats seulement : AHATS, Cabauw, CASES-99. Hauteur sous 10 m, `abs(ζ) < 0,05`.
2. Deux durées de moyenne : 30 min en air instable, 1 min en air stable. Donner les deux à part. Seule la première est comparée : une minute perd trop d'énergie de u et v.
3. Modèle : `σw/u* = 0,25·ln(6,096/z0)` avec z0 = 0,03 m [supposé pour ces sites], soit 1,33 ; σu et σv par le rapport de la norme à la hauteur médiane.
4. Comparer les trois médianes, site par site, puis tous sites réunis.

### Données
Hors du dépôt. Adresse, taille, empreinte BLAKE3 ou SHA-256 et licence écrites ici. Rien n'est exécuté depuis ces fichiers.
