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

---

## Résultat de la première version, formules de la norme
**Le modèle est trop fort face à la source principale** : de 19 à 71 % au-dessus des mesures sur 100 s, et une seule des six lignes sous 25 %. **Il est proche de la source de recoupement**, sur des durées de 30 minutes : 22 % au plus. Il n'est donc pas calé pour ce que sent un pilote pendant une à deux minutes.

### Source principale, 100 s
59 482 périodes gardées, entre octobre 2017 et avril 2020. z0 médian : 0,022 m (quartiles 0,003 et 0,100). Vent médian : 4,1 m/s à 2,5 m et 4,9 m/s à 5,3 m.

| Grandeur | Mesure, médiane | Quartiles | Modèle | Écart | Verdict |
|---|---|---|---|---|---|
| σu/U à 2,5 m | 0,188 | 0,160 à 0,230 | 0,223 | +19 % | proche |
| σv/U à 2,5 m | 0,140 | 0,119 à 0,174 | 0,233 | +67 % | écart |
| σw/U à 2,5 m | 0,085 | 0,073 à 0,109 | 0,119 | +40 % | écart |
| σu/U à 5,3 m | 0,151 | 0,128 à 0,185 | 0,190 | +26 % | écart |
| σv/U à 5,3 m | 0,116 | 0,098 à 0,145 | 0,198 | +71 % | écart |
| σw/U à 5,3 m | 0,072 | 0,064 à 0,087 | 0,102 | +42 % | écart |

Tri : 490 713 périodes aux deux hauteurs, 281 603 avec un vent de 2 à 8 m/s, 187 492 presque neutres, 59 482 avec un z0 possible. Part de l'écart type du modèle gardée en 100 s : 95 % pour u, plus de 99 % pour v et w.

### Source de recoupement, 30 min, air instable
| Site | Périodes | Hauteur médiane | σu/u* : mesure, écart | σv/u* : mesure, écart | σw/u* : mesure, écart |
|---|---|---|---|---|---|
| AHATS | 99 | 1,55 m | 2,52, +4 % | 2,14, +22 % | 1,14, +17 % |
| Cabauw | 875 | 3 m | 2,83, −8 % | 2,55, +2 % | 1,27, +4 % |
| CASES-99 | 104 | 5 m | 2,57, 0 % | 2,19, +18 % | 1,12, +19 % |
| **Tous** | 1 078 | 3 m | 2,78, −6 % | 2,48, +5 % | 1,25, +7 % |

Tous « proches ». Cabauw pèse 81 % du total. Modèle : 2,61, 2,61 et 1,33 (2,58 pour u et v à 5 m).

### Même source, 1 min, air stable : donné, non comparé
| Site | Périodes | σu/u* | σv/u* | σw/u* |
|---|---|---|---|---|
| AHATS | 5 346 | 2,12, +23 % | 1,74, +49 % | 1,25, +7 % |
| Cabauw | 12 962 | 2,17, +20 % | 2,02, +29 % | 1,36, −3 % |
| CASES-99 | 1 177 | 2,12, +21 % | 1,77, +45 % | 1,23, +8 % |
| **Tous** | 19 485 | 2,15, +21 % | 1,93, +35 % | 1,32, 0 % |

## Précisions absentes de la règle
Écrites avec le programme, avant de voir un résultat :
- au moins 90 % des mesures valides dans la période, vent d'au moins 0,1 m/s, température au-dessus de 200 K ;
- les deux mâts n'ont pas la même horloge : on associe les périodes distantes de 50 s au plus. Les données hautes vont du 18 octobre 2017 au 9 avril 2020 : le reste des données basses ne sert donc pas.

Vérifié ensuite : sans le filtre des 90 %, 79 680 périodes et des écarts de +21, +70, +41, +29, +75 et +42 %. Mêmes verdicts.

## Lecture
Calculs ajoutés **après** les résultats, donc sans verdict. Dans les périodes gardées, σu/u*, σv/u* et σw/u* mesurés valent 2,40, 1,81 et 1,14 à 2,5 m ; 2,39, 1,86 et 1,19 à 5,3 m.

- **De travers, l'écart est réel** : la norme pose σv = σu. Les deux sources mesurent σv plus petit, de 10 à 25 %, et l'écart grandit sur les durées courtes.
- **Sur 100 s, l'air réel perd ses mouvements les plus lents.** Le modèle n'en a presque pas : ses échelles, de 23 à 39 m pour u et v, passent en quelques secondes.
- **Le z0 tiré du profil est surtout du bruit.** Dans 76 570 périodes neutres sur 187 492, soit 41 %, il y a moins de vent en haut qu'en bas : le calcul n'a alors pas de sens. Tiré de u*, z0 vaut 0,012 m à 2,5 m et 0,008 m à 5,3 m, contre 0,022 m. Une part de l'écart sur σ/U vient donc de z0.
- [arXiv 2411.02756](https://arxiv.org/pdf/2411.02756) trouve aussi un σw/u* d'environ 1,17 à 1,20, sous le 1,33 du modèle.

## Proposition
La première rédaction proposait de régler σu, σv et σw sur ces mesures. **C'était une mauvaise idée** : un réglage unique par rapport au vent effacerait l'effet du terrain. À 2,5 m, σw/U médian va de 0,066 en janvier à 0,206 en septembre, sans doute parce que les cultures y sont hautes ; σw/u* reste entre 1,11 et 1,19. C'est donc u* qu'il faut suivre : voir la seconde version.

## Limites
Terrain dégagé et plat, air presque neutre, 1,5 à 10 m de haut. Seules les intensités sont comparées : ni les spectres, ni les rafales, ni l'écart de vent entre deux hélices.

## Données utilisées
Licences relues à la source le 27/12/2026. 238 Mo et 71 Mo téléchargés.

| Fichier | Taille, octets | SHA-256 | Licence |
|---|---|---|---|
| [Purdue, archive complète](https://purr.purdue.edu/publications/4000/serve/1?render=archive) | 237 607 104 | `4a509816807a1fe4adfccc85d1ec9fff8421bc9c035de62d6a6a414d293a3bdf` | CC0 1.0 |
| [AHATS](https://zenodo.org/records/6670056) | 39 259 968 | `2f6794f7bdaed37499e3479785339e7d913478b472f332c585fba964ea80a50d` | CC BY 4.0 |
| Cabauw, même adresse | 15 898 406 | `9c928b923be0d833ee1abf6ef1323fb3bc5b0b7a23865c413acf165fdfc34fd7` | CC BY 4.0 |
| CASES-99, même adresse | 15 563 341 | `732940bdd3876d4251b79162451517855ecd595c8e7de810e38f8caf5b9c0583` | CC BY 4.0 |

Refaire : mettre les six fichiers CSV dans un dossier, puis `cargo run --release -p weather --example comparer -- DOSSIER`.

---

# Seconde version : constantes d'air neutre

## Règle et prédictions, écrites avant le code
**Cette voie est choisie après avoir vu les données de Purdue et de Zenodo. Elles ne la valident donc pas**, même si les écarts baissent : il faudra des données neuves. Étiquette : « constantes publiées, non calée ».

- Vitesse de frottement : `u* = 0,4·U10/ln(10/z0)`.
- Écarts types : **2,39 le long du vent, 1,92 de travers, 1,25 à la verticale**, fois u*, fois `turbulence`. Panofsky et Dutton (1984), terrain plat, air presque neutre ; lus dans le tableau 2 de [Huynh et autres](https://ams.confex.com/ams/pdfpapers/101146.pdf) : source secondaire. Aucun réglage sur nos données.
- Avec la hauteur : facteur `exp(−3·f·z/u*)` le long du vent, `exp(−2·f·z/u*)` pour les deux autres. Hanna (1982), lu dans [Stohl et autres 2005](https://acp.copernicus.org/articles/5/2461/2005/acp-5-2461-2005.pdf), équations 26 et 27 : source secondaire. Hanna l'écrit avec 2,0 et 1,3 : garder sa seule décroissance est un assemblage **supposé**. `f = 10⁻⁴ s⁻¹`, latitude moyenne [supposé]. Hauteur de 1 m au moins, comme le vent moyen.
- Échelles de longueur inchangées [supposées].
- Domaine : terrain dégagé, et ville **au-dessus des toits**. Ni forêt, ni sous les toits.
- Comparaison : même programme, mêmes tris, même seuil de 25 %, tous les écarts donnés.

Prédictions, calculées à la main depuis les médianes déjà publiées plus haut :

| Purdue | σu | σv | σw |
|---|---|---|---|
| 2,5 m | +3 % | +16 % | +25 % |
| 5,3 m | +11 % | +21 % | +26 % |

| Zenodo, 30 min | σu | σv | σw |
|---|---|---|---|
| AHATS | −5 % | −10 % | +10 % |
| Cabauw | −15 % | −25 % | −2 % |
| CASES-99 | −7 % | −12 % | +12 % |
| Tous | −14 % | −23 % | 0 % |

Zenodo doit donc devenir **moins bon** le long du vent et de travers. Écarts types attendus dans `venteux` à 3 m : 0,985, 0,792 et 0,516 m/s, au lieu de 1,077, 1,077 et 0,549.

## Résultat
**Les prédictions sont tenues à un point près.** Ce n'est pas une validation : elles venaient des mêmes données.

### Purdue, 100 s
| Grandeur | Mesure, médiane | Modèle | Écart | Première version | Verdict |
|---|---|---|---|---|---|
| σu/U à 2,5 m | 0,188 | 0,193 | +3 % | +19 % | proche |
| σv/U à 2,5 m | 0,140 | 0,162 | +16 % | +67 % | proche |
| σw/U à 2,5 m | 0,085 | 0,106 | +24 % | +40 % | proche |
| σu/U à 5,3 m | 0,151 | 0,167 | +11 % | +26 % | proche |
| σv/U à 5,3 m | 0,116 | 0,140 | +21 % | +71 % | proche |
| σw/U à 5,3 m | 0,072 | 0,091 | +26 % | +42 % | **écart** |

Toujours trop fort, surtout à la verticale.

### Zenodo, 30 min, air instable : écart, et entre parenthèses la première version
| Site | σu/u* | σv/u* | σw/u* |
|---|---|---|---|
| AHATS | −5 % (+4) | −10 % (+22) | +10 % (+17) |
| Cabauw | −15 % (−8) | −25 % (+2) | −2 % (+4) |
| CASES-99 | −7 % (0) | −12 % (+18) | +12 % (+19) |
| **Tous** | −14 % (−6) | −23 % (+5) | 0 % (+7) |

Tous « proches » au sens de la règle, mais **moins bons qu'avant** le long du vent et de travers. Cabauw de travers est à la limite : −24,8 %.

### Zenodo, 1 min, air stable : donné, non comparé
| Site | σu/u* | σv/u* | σw/u* |
|---|---|---|---|
| AHATS | +13 % | +10 % | 0 % |
| Cabauw | +10 % | −5 % | −8 % |
| CASES-99 | +13 % | +8 % | +2 % |
| **Tous** | +11 % | 0 % | −6 % |

## Lecture
- Sur 30 minutes, l'air réel a des mouvements lents que le modèle n'a pas : il est trop faible. Sur 100 s, il est trop fort. Un seul nombre ne peut pas convenir aux deux durées.
- Le tableau 2 de Huynh et autres donne 2,20, 1,84 et 1,27 sur cinq mâts en ville, de 2,5 à 10 m : proche des constantes, sur des mesures que nous n'avons pas retraitées.
- La comparaison ignore la baisse avec la hauteur, environ 1 % au plus à ces hauteurs. Au-dessus de 10 m, rien n'est comparé.
- Le vent final n'est plus sans divergence : les intensités le long du vent et de travers diffèrent.
