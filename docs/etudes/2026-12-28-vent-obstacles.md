# Vent derrière un bâtiment : données de comparaison

28/12/2026. Lot V1 du plan `2026-12-28-meteo-etapes-5-et-6.md`. Aucun modèle n'est encore écrit. Les seuils du plan datent d'avant l'ouverture de ces données (53e7d8b) et n'ont pas changé.

## Sources essayées

| Source | Licence | Résultat |
|---|---|---|
| [TWEET-IE, cube avec ouvertures, vitesses](https://zenodo.org/records/10019002) | CC BY 4.0 | **Refusé** : 403, « trafic inhabituel », déblocage réservé à une personne. Non contourné |
| [AIJ, cas B, immeuble 1:4:4, vitesses](https://zenodo.org/records/15401456) | CC BY 4.0 | Même dépôt : non demandé |
| [Étable ouverte au 1:50, 233 points de vitesse](https://data.mendeley.com/datasets/c4kt7xn2b5/3) | CC BY 4.0 | **Refusé** : fiche lue, fichiers en 403 |
| [Silsoe, cube de Reading](https://researchdata.reading.ac.uk/143/) | CC BY 4.0 | Ouvert. **Ne convient pas** : pressions sur les façades, aucune vitesse d'air autour |
| CEDVAL, Hambourg | Citation demandée | Mot de passe à demander par courriel : non fait, ce serait écrire au nom de l'utilisateur |
| [Singh, Pardyjak et Brown, AMS 104607](https://ams.confex.com/ams/pdfpapers/104607.pdf) | Article public, sans licence indiquée : valeurs citées, figures non recopiées | **Retenu** |

Le cube avec ouvertures resterait la meilleure source : il suffit qu'une personne le télécharge. Facultatif. Ces deux dépôts ne sont plus essayés par programme.

## Source retenue

Cube plein de 200 mm, face au vent, couche limite de soufflerie en puissance 0,16, Reynolds 34 682. Mesures de Snyder et Lawson (1994). x : distance depuis la face arrière. y : depuis l'axe. H : hauteur du cube.

Relevé par reconnaissance des cercles sur les images de la source, figures 5 à 10. Les deux côtés d'un profil donnent la même valeur à 0,01 près. Précision de lecture estimée : 0,02. Chaque profil est divisé par sa valeur au bord (y = 2,5 H, ou z = 2 H) : déduit des figures, car la source dit seulement « vent non perturbé ».

**En travers, à z = 0,1 H**

| y/H | 0 | 0,13 | 0,25 | 0,38 | 0,5 | 0,6 | 0,75 | 0,88 | 1 | 1,25 | 1,5 | 2 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| x = 0,5 H | −0,39 | −0,36 | −0,21 | 0,11 | 0,46 | 0,69 | 0,82 | 0,90 | 0,94 | 0,93 | 0,93 | 0,99 |
| x = 1 H | −0,20 | −0,17 | 0,02 | 0,25 | 0,45 | 0,57 | 0,72 | 0,77 | 0,79 | 0,84 | 0,86 | 0,94 |
| x = 1,5 H | 0,09 | 0,12 | 0,24 | 0,35 | 0,50 | 0,55 | 0,63 | 0,70 | 0,77 | 0,80 | 0,88 | 0,97 |

**En hauteur, dans l'axe**

| z/H | 0,1 | 0,2 | 0,3 | 0,4 | 0,5 | 0,6 | 0,8 | 1 | 1,1 | 1,2 | 1,4 | 1,6 | 1,8 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| x = 0,5 H | −0,22 | −0,22 | −0,20 | −0,17 | −0,16 | −0,12 | 0,04 | 0,49 | 0,64 | 0,75 | 0,91 | 0,98 | 0,99 |
| x = 1 H | −0,11 | −0,09 | −0,07 | −0,03 | 0,00 | 0,05 | 0,28 | 0,59 | 0,72 | 0,81 | 0,93 | 0,97 | 0,98 |
| x = 1,5 H | 0,06 | 0,08 | 0,11 | 0,15 | 0,20 | 0,26 | 0,43 | 0,65 | 0,73 | 0,80 | 0,93 | 0,97 | 0,99 |

Le vent est inversé à 1 H et ne l'est plus à 1,5 H : cohérent avec la poche de 1,45 H de la formule.

## Partage des mesures, fixé avant d'écrire le code

| Part | Points | Usage |
|---|---|---|
| x = 0,5 H et x = 1 H, en travers et en hauteur | 50 | **Régler** |
| x = 1,5 H, en travers et en hauteur | 25 | **Juger**, une seule fois, réglage fini |

Le profil gardé est le plus loin du cube, au-delà du vent inversé. Les seuils du plan s'appliquent à ces 25 points. Le résultat sur les 50 autres est donné aussi, mais ne prouve rien. Si le jugement échoue, il reste écrit tel quel : pas de second réglage sur les mêmes points.

Un seul nombre devait se régler : l'étalement du sillage sur ses bords. Mis au point sur les 50 points, il ne servait à rien et a été retiré : **aucun nombre n'est réglé**.

## Résultat, code figé au commit 4336084

Cube de 10 m, cases de 2 m. Jugement fait une seule fois, le 28/12/2026.

| Points | Proches (seuil 50 %) | Erreur quadratique | Sans obstacle | Verdict |
|---|---|---|---|---|
| **25 gardés, x = 1,5 H** | **76 %** | **0,156** | 0,473 (limite : 0,236) | **Passe** |
| 50 de mise au point | 78 % | 0,163 | 0,650 | Pour information |
| Les mêmes 50, cases de 1 m | 66 % | 0,192 | 0,650 | Pas mieux : 2 m gardé |

**Ce que ce résultat prouve** : la formule publiée est bien recopiée, et proche d'un cube en soufflerie. Ce n'est **pas** une prédiction validée :

| Sur les 25 mêmes points | Proches | Erreur quadratique | Seuils |
|---|---|---|---|
| Vent sans sillage | 32 % | 0,473 | Échoue |
| Profil mesuré à 1 H, simplement recopié à 1,5 H | 56 % | **0,138** | **Passe**, avec une erreur plus faible que le modèle |
| Formule de Röckle seule, sans conservation de l'air (chiffre de la relecture) | 72 % | non donné | Au-dessus de 50 % |
| Modèle | 76 % | 0,156 | Passe |

Le seuil de 50 % est donc large : le passer dit peu. La conservation de l'air n'apporte presque rien sur ce cas. Les 25 valeurs avaient aussi été relevées par l'auteur du code avant de l'écrire : elles n'ont servi à aucun réglage, mais le jugement n'était pas à l'aveugle. Les seuils restent ceux écrits d'avance.

**Point faible** : les côtés du sillage. À 1,5 H derrière, de 0,5 à 1 H de l'axe, le vent calculé vaut 0,73 à 0,99 fois le vent libre, contre 0,50 à 0,77 mesuré : trop fort de 0,22 à 0,42. Le bord du sillage est trop net. Non corrigé : ce serait régler sur les points du jugement. Dans l'axe et en hauteur, l'écart ne dépasse pas 0,16.

L'essai reste dans le contrôle comme simple garde contre une régression. Il ne prouve plus rien de nouveau.

**Après le jugement**, la lecture du vent près des arêtes a changé : elle sautait de 11 m/s en 1 cm (plan, V1.7). Écart permis écrit d'avance : 0,02 par vitesse. Les 75 vitesses, relues avant et après, sont identiques à 0,0001 près : aucune n'est assez près d'un mur pour changer. Ces mesures ne disent donc **rien** du vent au ras des arêtes, et cette comparaison n'est **plus un jugement indépendant**.

## Flancs et toit : cas B de l'AIJ

Bloc plein de 50 × 200 × 200 mm (long, travers, haut), face au vent. Mesures de l'Architectural Institute of Japan, relues sur les graphiques de la [page de comparaison 009301 de Dlubal](https://www.dlubal.com/en/downloads-and-information/examples-and-tutorials/verification-examples/009301), sans licence indiquée : valeurs citées, figures non recopiées. Précision de lecture estimée : 0,02 m/s.

Autres sources essayées : [le site de l'AIJ](https://www.aij.or.jp/jpn/publish/cfdguide/index_e.htm) rend une page vide à un programme ; les données de Martinuzzi et Tropea (Virginia Tech) sont refusées (403). Non contournés.

x : depuis le milieu du bloc, le long du vent. H = 200 mm. Vent libre à H : 5,13 m/s.

**À côté du flanc**, m/s, selon la distance au mur. Hauteur non donnée par la page : prise à 12,5 mm, d'après le vent mesuré loin du bloc [Déduit].

| x | 0,05 H | 0,125 H | 0,25 H | 0,375 H | 0,5 H | 0,75 H | 1 H | 1,25 H |
|---|---|---|---|---|---|---|---|---|
| −25 mm | 4,30 | 4,51 | 4,18 | 3,78 | 3,53 | 3,38 | 3,45 | 3,36 |
| 0 | 0,14 | 2,91 | 3,65 | 3,49 | 3,39 | 3,39 | 3,42 | 3,44 |
| 25 mm | 0,41 | 1,39 | 3,45 | 3,67 | 3,54 | 3,49 | 3,45 | 3,46 |

**Au-dessus du toit**, dans l'axe, m/s :

| x | 0,05 H | 0,125 H | 0,25 H | 0,375 H | 0,5 H | 0,75 H |
|---|---|---|---|---|---|---|
| −25 mm | 4,22 | 4,53 | 4,99 | 5,29 | 5,57 | 5,88 |
| 0 | 0,37 | 5,45 | 6,06 | 6,08 | 6,14 | 6,35 |
| 25 mm | 1,11 | 1,89 | 5,54 | 5,73 | 5,83 | 6,00 |

**Cette comparaison ne prouve presque rien.** Bloc de 10 m, cases de 2 m ; points à 25 % près, puis écart quadratique, en part du vent libre au toit :

| Points | Modèle | Vent libre, sans aucun bloc |
|---|---|---|
| Tous, 42 | 33 ; 0,26 | **33** ; 0,27 |
| À plus de 0,2 H du mur, 30 | 30 ; 0,06 | **29** ; 0,09 |
| À moins de 0,2 H, 12 | 3 ; 0,47 | 4 ; 0,49 |
| **Ceux que le bloc change de plus de 25 %, 9** | **2 ; 0,53** | 0 ; 0,56 |

Le dernier groupe est le seul qui juge l'effet du bloc : une mesure en fait partie si elle s'écarte de plus de 25 % du vent d'entrée mesuré à la même hauteur. Le modèle n'y réussit que 2 points sur 9, à peine mieux que rien : l'air décolle près du mur, et il ne le sait pas. Des cases de 0,5 m n'y changent rien.

Réserves :
- la hauteur des mesures de flanc est déduite, non donnée ;
- le profil d'entrée n'avait pas été comparé au nôtre. Fait depuis, sur le graphique de la même page : 0,60 contre 0,61 au flanc ; au-dessus du toit, le nôtre est plus faible, de 0 à 6 % ;
- les limites de 25 % (reprise du premier jugement) et de 0,2 H ont été retenues après avoir vu les valeurs.

[URock](https://gmd.copernicus.org/articles/16/5703/2023/gmd-16-5703-2023.pdf), section 4.3, constate le même excès juste à côté du bloc, faute de zone prévue à cet endroit.

## Durée au chargement

Machine **chargée** (charge moyenne de 10 à 14), un cœur, météo `venteux` : à refaire au calme.

| Carte | Cases | Durée | Critère de 1 s |
|---|---|---|---|
| Bando freestyle, la plus longue à calculer | 201 × 149 × 38 | 1,1 à 2,0 s | **Non tenu** sous cette charge |
| Grand bando | 154 × 119 × 23 | 0,5 à 0,9 s | Tenu |

Champ gardé en mémoire : 36 octets par case, soit 41 Mo pour la plus grande (limite : 50). Lecture en cinq points : 0,06 à 0,45 µs au p99 selon la carte (limite : 1 µs). « Boucle du club », en forêt : 0,3 s.

## Limites
- Étiquettes à garder partout : **« comparé à un cube plein »** pour les sillages, **« [supposé], non comparé »** pour les ouvertures des ruines.
- Un cube plein, vent de face : ni ouverture, ni vent de biais ; côtés et toit : section « cas B de l'AIJ ».
- Les mêmes mesures ont servi aux auteurs à juger leurs formules : ce contrôle vérifie surtout notre calcul, pas un cas nouveau.
- Aucune turbulence dans ces figures.
