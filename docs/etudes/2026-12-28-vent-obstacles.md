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

Le profil gardé est le plus loin du cube, au-delà du vent inversé : il demande au modèle de prévoir, pas de combler un trou. Les seuils du plan s'appliquent à ces 25 points. Le résultat sur les 50 autres est donné aussi, mais ne prouve rien. Si le jugement échoue, il reste écrit tel quel : pas de second réglage sur les mêmes points.

Un seul nombre se règle : l'étalement du sillage sur ses bords. Les autres viennent des sources.

## Limites
- Étiquettes à garder partout : **« comparé à un cube plein »** pour les sillages, **« [supposé], non comparé »** pour les ouvertures des ruines.
- Un cube plein, vent de face : ni ouverture, ni vent de biais, ni côtés, ni toit.
- Les mêmes mesures ont servi aux auteurs à juger leurs formules : ce contrôle vérifie surtout notre calcul, pas un cas nouveau.
- Aucune turbulence dans ces figures.
