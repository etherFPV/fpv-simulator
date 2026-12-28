# Calage de la physique sur de vrais vols (étape 7)

**En bref** : sur 12 vols réels gardés pour le contrôle, l'erreur sur la force selon l'axe des hélices passe de 12,3 % à 8,6 %. **C'est l'erreur du drone des vols publiés**, avec ses propres constantes. **Le drone du jeu ne change pas** : il n'a été comparé à aucun vol, et aucun coefficient ajusté ne respecte toute la règle fixée d'avance. λ reste candidat. Rapportée à la seule variation de la force, sans la gravité, l'erreur est d'environ 19 % (vols de calage). Le critère sur les rotations n'est pas atteint, sur 8 vols sur 12, et leur gain vient surtout d'une inertie instable.

**Correction du 27/12/2026.** La première version de cette fiche publiait de faux chiffres de rotation, trop favorables après calage : voir « Erreur de cette étude, corrigée ». Tous les tableaux de contrôle sont maintenant ceux de la première lecture, faite avec le bon code.

**Contrôle non indépendant** : les vols de contrôle viennent des mêmes séances, de la même salle, des mêmes circuits et du même drone que ceux du calage. Ils détectent un surajustement à un vol, pas une erreur commune à toutes les séances.

Critères et séparation des vols, écrits avant la mesure : `docs/superpowers/plans/2026-12-27-calage-etape-7.md`.

## Sources
| Source | Licence | Usage |
|---|---|---|
| Bosello et al., « Race Against the Machine », IEEE RA-L 9(4), 2024, [DOI 10.1109/LRA.2024.3371288](https://doi.org/10.1109/LRA.2024.3371288) ; [données v3.0.0](https://github.com/tii-racing/drone-racing-dataset) : 36 vols, 0,87 kg, 2020 KV, hélices 5147-3 | CC BY 4.0 | 24 vols de calage, 12 de contrôle |
| Foehn, Romero, Scaramuzza, [Time-Optimal Planning](https://zenodo.org/records/5042945), 4 vols autonomes d'un autre drone | CC0 | Contrôle de λ |
| [Banc du moteur F60 PRO V 2020 KV](https://www.ligpower.com/product/f60prov-fpv-motor.html), hélice T5147-3 | Valeurs citées | kf, kq, R_eff, I0 du drone mesuré |
| [Banc 2207 1950 KV](https://www.firstquadcopter.com/reviews/skystars-koko-2207-1950kv-review/), hélice 51433-3 | Valeurs citées | Contrôle du moteur |

Aucune donnée n'est copiée dans le dépôt. NeuroBEM est écarté : aucune licence trouvée. Aucun vol n'a été écarté.

## Méthode
`drone-compare` impose à `drone_core::step` la position, la vitesse, l'attitude, la rotation, les commandes et la tension mesurées, à 1 kHz. Seuls les régimes moteur sont libres. On compare ensuite forces et accélérations angulaires, filtrées à 20 Hz sans déphasage. 100 % équivaut à prédire zéro.

- Horloges (−72 à +39 ms) et bascule du repère (jusqu'à 2,3°) recalées vol par vol. Hélices inversées détectées sur les pilotés 13 à 18.
- Par montage (circuit simple ou grand, autonome ou piloté), ajustés sur les seuls vols de calage : centre de gravité, retard, masse à 5 % près. Dans la lecture de contrôle, le poids des rotations dans cet ajustement n'était pas le même : 0,2 avant, 0,4 après en roulis et en tangage. Avec 0,4 partout, l'erreur « avant » des vols de calage change de 159 à 170 % en roulis et de 226 à 203 % en tangage : une petite part du gain en tangage vient donc de là.
- kf, kq, R_eff et I0 viennent du banc. λ, kh, kM et CdA vertical sont ajustés sur les 24 vols de calage, l'inertie sur 4 d'entre eux, avec un décalage de commande de 2,9 %.
- La mesure subit en plus un filtre de 40 Hz (vitesse) et de 60 Hz (accélération, rotation), absent du modèle. Effet mesuré sur les vols de calage, en appliquant les mêmes filtres au modèle : 0,02 point au plus sur chaque grandeur. L'outil est laissé tel quel.
- Un vol fabriqué par notre modèle, avec horloge décalée et repère basculé, est relu à moins de 1 % près. Cet essai a révélé une erreur de recalage de 1,6 ms, corrigée.

Refaire la mesure sur les vols de calage, avec leurs CSV dans `<données>` :
```
drone-compare <données> config/calage/tii-racing.toml --set duty=0.029 \
  --weights 1,1,3,.4,.4,.2 --fit cg,delay,load
```
L'option `--control` lit les vols de contrôle : chaque lecture les use un peu plus et se note dans cette fiche.
L'état « avant » est la révision 1 de la fiche du drone (commit 4cfdb69), avec `duty=0`. La sortie commence par la version du code, l'empreinte de la fiche et les options.

## Résultat sur les 12 vols de contrôle
Erreur en %. Loi simple : `a·Σu + b·Σu²`, sans physique.

| Régime | Durée | Axe avant | **Axe après** | Loi simple | Sans kh ni kM | Roulis | Tangage | Lacet |
|---|---|---|---|---|---|---|---|---|
| Tout | 608 s | 12,3 | **8,6** | 16,3 | 11,5 | 141 → 78 | 194 → 91 | 84 → 74 |
| Stationnaire | 94 s | 14,8 | **3,7** | 4,5 | 12,6 | 387 → 205 | 130 → 148 | 164 → 139 |
| Vitesse, plus de 12 m/s | 40 s | 13,1 | **11,2** | 28,3 | 17,8 | 108 → 57 | 205 → 85 | 90 → 77 |
| Virage serré, plus de 3 g | 50 s | 10,6 | **8,3** | 15,1 | 11,2 | 158 → 88 | 171 → 83 | 100 → 85 |
| Plein gaz | 11 s | 9,2 | **8,1** | 13,2 | 8,9 | 300 → 169 | 316 → 130 | 151 → 118 |
| Bas régime | 4 s | 25,5 | **22,4** | 59,4 | 35,8 | 59 → 34 | 85 → 56 | 83 → 67 |

« Sans kh ni kM » : λ, CdA vertical, décalage de commande et centrage réajustés sans ces deux termes.

| Critère | Avant | Après |
|---|---|---|
| Axe : 15 % au plus et mieux que la loi simple, sur chaque vol | **Raté** : 11,5 à 13,7 %, mais battu par la loi simple sur 6 vols | **Atteint** : 5,9 à 10,1 %, meilleur sur les 12 |
| Angulaires sous 100 %, sur chaque vol | **Raté** | **Raté** : 8 vols sur 12. Tangage de 134 à 231 % sur les 6 vols pilotés, 101 et 105 % sur 03a et 04a ; roulis de 101 à 111 % sur 03a, 04a, 15p et 16p ; lacet 171 et 151 % sur 15p et 16p |
| Force horizontale (affichée) | 67 % | 64 % |
| Vitesse après 1 s, médiane (affichée) | 1,2 à 2,3 m/s | 0,15 à 0,50 m/s ; 1,6 à 2,0 sur 15p et 16p |
| Attitude après 0,2 s sans correction (affichée) | 4,0 à 74° | 2,2 à 38° ; rotation constante meilleure sur les 12 vols (0,6 à 16°) |

### Rotations, vol par vol : critère non atteint
Le critère demandait moins de 100 % sur chaque axe de **chaque** vol. **8 vols sur 12 échouent** : les 6 pilotés, et les autonomes 03a et 04a. Le seuil ne bouge pas : les rotations sont non calées. Erreur en %, avant → après.

| Vol de contrôle | Axe | Roulis | Tangage | Lacet | Angulaires sous 100 % |
|---|---|---|---|---|---|
| 03a-ellipse | 13,7 → 10,0 | 281 → 106 | 212 → 101 | 44 → 55 | **non** |
| 03p-ellipse | 11,8 → 5,9 | 140 → 71 | 323 → 191 | 50 → 51 | **non** |
| 04a-ellipse | 12,5 → 8,9 | 302 → 110 | 223 → 105 | 47 → 57 | **non** |
| 04p-ellipse | 12,0 → 6,2 | 170 → 85 | 399 → 231 | 48 → 53 | **non** |
| 09a-lemniscate | 13,4 → 6,8 | 98 → 50 | 137 → 96 | 38 → 53 | oui |
| 09p-lemniscate | 11,5 → 6,0 | 168 → 84 | 325 → 179 | 61 → 64 | **non** |
| 10a-lemniscate | 13,2 → 6,1 | 90 → 51 | 124 → 85 | 41 → 54 | oui |
| 10p-lemniscate | 12,5 → 7,8 | 170 → 83 | 384 → 213 | 70 → 72 | **non** |
| 15a-trackRATM | 12,7 → 8,4 | 63 → 43 | 137 → 74 | 92 → 77 | oui |
| 15p-trackRATM | 11,7 → 9,3 | 206 → 111 | 375 → 142 | 234 → 171 | **non** |
| 16a-trackRATM | 13,0 → 8,9 | 50 → 47 | 92 → 61 | 76 → 71 | oui |
| 16p-trackRATM | 12,1 → 10,1 | 189 → 101 | 343 → 134 | 208 → 151 | **non** |

**Règle du plan non respectée.** Le plan exige une erreur moyenne en baisse, deux vols sur trois en progrès et aucun régime qui empire de plus de 2 points. Il ne limite pas cette règle à une grandeur. L'ensemble calé la respecte sur l'axe (12 vols sur 12, tous les régimes), mais pas en rotation : le tangage perd 18 points en stationnaire (130 → 148 %) et le lacet empire sur 8 vols sur 12. Il n'est donc pas repris dans le jeu.

### Axe hors gravité
Un drone porte toujours son poids : une bonne part de la force axiale est donc facile à prédire, et l'erreur de 8,6 % en est flattée. On la rapporte ici à la seule **variation** de la force autour de sa moyenne sur le vol. Vols de **calage** seulement ; le seuil du critère, défini sur la force entière, ne bouge pas.

| Vols de calage | Force entière | Hors gravité |
|---|---|---|
| Avant calage | 12,2 % | 26,8 % |
| Après calage | 8,5 % | **18,9 %** |
| Loi simple | 15,7 % | 34,6 % |

Après calage, par vol : de 14,5 % (08a) à 30,0 % (12p). Sur les quatre vols de l'étude passée : 16,5 % (02a), 14,5 % (08a), 17,3 % (17a) et 19,0 % (13p). 22 vols sur 24 dépassent 15 %. Le modèle suit donc les variations de poussée nettement moins bien que « 8,6 % » ne le laisse croire.

### Erreur de cette étude, corrigée
- **Quoi** : les tableaux de contrôle publiés d'abord venaient d'une seconde lecture. Elle annonçait après calage 76 % en roulis et 79 % en tangage, et 6 vols en échec. Les bons chiffres sont **78 %, 91 % et 8 vols**. La fiche expliquait cet écart par le centrage : **c'était faux**.
- **Cause** : l'exécutable contenait encore le terme kM multiplié par ct(j), déclaré rejeté. Le code avait été remis en état, mais pas recompilé avant cette lecture. Rien dans la sortie ne le montrait.
- **Preuve**, sans relire le contrôle : sur les vols de calage, l'exécutable avec ce terme redonne exactement tous les réglages écrits en tête des fichiers « avant » et « après » de la seconde lecture. L'exécutable sans ce terme en donne d'autres. Pour « sans kh ni kM », les deux concordent : le terme y est multiplié par zéro.
- **Correction** : seconde lecture retirée des tableaux, au profit de la première. L'outil écrit désormais en tête la version du code, avec la mention « code modifié depuis » s'il n'est pas enregistré. Un essai le vérifie, et l'incident rejoué est bien signalé.
- **Ce qui ne change pas** : l'axe après calage (8,6 % dans les deux cas), le rejet de ct(j), décidé sur la première lecture, et le drone du jeu, resté inchangé. Le tableau « D'où vient le gain » avait bien été mesuré avec le bon code : sa ligne « Après » se retrouve à l'identique avec l'outil recompilé.

### Combien de fois le contrôle a été lu
| Version | Lectures | Détail |
|---|---|---|
| Avant (révision 1) | 1 | Première lecture |
| Coefficients calés | 1 | Première lecture |
| Sans kh ni kM | 2 | Les deux lectures ; la seconde avec d'autres réglages |
| Coefficients calés, avec ct(j) | 2 | Première lecture, puis seconde par erreur |
| Avant, avec ct(j) | 1 | Seconde lecture, par erreur |

L'étude de l'erreur de rotation a lu ensuite ces vols une fois, avec trois autres versions. La première lecture portait sur quatre versions figées d'avance ; elle a servi à retenir les coefficients de la fiche du drone mesuré, et à rejeter ct(j). La seconde n'a servi à aucun choix, mais c'est un écart au plan, qui en prévoyait **une** par changement.

Ces 12 vols ne sont donc plus neufs. Un prochain changement, surtout sur les rotations, devra être confirmé sur d'autres vols ; sinon son résultat sera trop optimiste.

## D'où vient le gain
Mesuré sur les 24 vols de **calage**, centrage, retard et masse réajustés à chaque ligne. Erreur en %.

| Version du drone des vols publiés | Axe | Roulis | Tangage |
|---|---|---|---|
| Avant | 12,2 | 170 | 203 |
| Après | **8,5** | 84 | 100 |
| Après, avec les trois anciens rapports λ, kh et kM | 9,2 | 69 | 120 |
| Après, avec les anciens kh et kM (λ seul nouveau) | 8,7 | 65 | 131 |
| Après, avec l'ancien kh seul | 8,5 | 85 | 100 |
| Après, avec l'ancien kM seul | 8,9 | 65 | 130 |
| Après, avec l'ancienne inertie | 8,6 | 192 | 196 |

- **Axe** : 3,0 des 3,7 points gagnés viennent des constantes du moteur (kf, kq, R_eff, I0), du décalage de commande et des autres réglages propres à ce drone. Les trois rapports n'en apportent que 0,7.
- **Rotations** : le gain vient surtout de l'inertie, propre à ce drone.
- **kh** seul n'apporte rien. **kM** améliore le tangage et dégrade le roulis.

**Inertie instable** : la valeur gardée (4,5 / 5,2 / 5,4·10⁻³ kg·m²) est ajustée sur 4 vols seulement, les autonomes du grand circuit : 13a, 14a, 17a et 18a. Les 24 vols donnent 7,6 / 9,4 / 5,7·10⁻³, et chaque groupe de vols donne une autre valeur, de 4,1 à 12,1·10⁻³ en roulis. Ce n'est donc pas l'inertie réelle du drone : elle compense d'autres erreurs.

## Autres causes repérées
1. **Moments presque statiques** : l'erreur angulaire se concentre sous 2 Hz. Le modèle prévoit des couples qui n'existent pas en vol d'avancement établi. Cause étudiée à part : `docs/etudes/2026-12-27-erreur-de-rotation.md`.
2. **Commandes notées à 100 Hz seulement** : une partie du mouvement rapide est perdue. L'inertie ajustée en est sans doute gonflée.

## Termes essayés et rejetés
- **R_eff croissant avec le régime** : pas mieux, sur les vols de calage, qu'un simple décalage de commande ; le banc préfère une résistance constante.
- **kM multiplié par ct(j)** : roulis 78 → 67 % et tangage 91 → 80 % en moyenne. Rejeté : l'axe ne gagne rien (8,6 → 8,7 %), le tangage à plein gaz perd 4 points, le roulis de quatre vols pilotés empire de 16 à 39 points. Piste la plus sérieuse, à rejuger sur d'autres données.

## Drone du jeu : inchangé, λ candidat
Seuls des rapports sans dimension pourraient se transposer, entre hélices de forme voisine. **Aucun n'est repris** : λ, kh et kM du drone du jeu gardent leurs valeurs et restent **à caler**. Cette étape ne change donc rien pour le pilote.

| Rapport | Drone du jeu | Ajusté sur les vols | Appui |
|---|---|---|---|
| λ·D/kf | 5,0 (λ = 6,0·10⁻⁵) | 3,4 : **candidat** λ = 4,06·10⁻⁵ | Vols CC0 d'un autre drone : 2,9 en avant, 3,5 sur le côté (kf supposé 1,7·10⁻⁶) |
| kh·D²/kf | 58 | 76 | Aucun ; 68 à 89 selon l'ajustement, sans gain mesuré |
| kM/kf | 4,6 | 2,8 | Aucun ; 2,7 à 3,7 selon l'ajustement, roulis dégradé |

**kM du drone du jeu, ce que l'on sait** (noté le 28/12/2026, valeur inchangée, toujours **à caler**) :

| Source | kM, N·s² | kM/kf |
|---|---|---|
| Drone du jeu : audit de quatre vols publiés d'un autre drone (870 g, 2020 KV) | 7,0·10⁻⁶ | 4,6 |
| Drone de référence : ajusté sur 24 vols TII | 5,05·10⁻⁶ | 2,8 |
| Soufflerie de la NASA, trois hélices seules, plus grandes, air presque dans leur plan | | 1,5 à 2,0, puis 1,0 à 1,3 quand l'avance J monte |
| Soufflerie, 19 hélices seules de 6 à 12 pouces, air dans leur plan ([Gill et D'Andrea, 2019](https://www.mdpi.com/2504-446X/3/4/77), CC BY 4.0) | | Médiane 0,45, de −0,1 à 1,6 |

- Rapporté à kf, le drone du jeu est à 1,6 fois le drone de référence, et à 2,3 à 3 fois une hélice seule du banc de la NASA. La comparaison avec la soufflerie est imparfaite : sur un quadrimoteur, l'hélice seule donne environ deux tiers du moment (`docs/etudes/2026-12-27-separation-des-causes.md`).
- **Banc de 2019** : rapport calculé par nous sur les mesures jointes à l'article, moment de tangage divisé par Ω·v⊥ puis par la poussée au repos sur Ω², air de 2 à 8 m/s à 85–93° de l'axe, v⊥/(Ω·R) sous 0,35. De 10 à 18 m/s, 12 hélices : 0,42. Le moment de roulis vaut 1,0, plus régulier, mais il change de signe avec le sens de rotation : il s'annule presque sur quatre hélices. La plus petite, 6 × 4 pouces, donne environ 0. Le tangage est la mesure la moins sûre de ce banc : l'article a dû retirer le bras entre le capteur et l'hélice.
- **Résultat indicatif : deux écarts au plan** (`docs/superpowers/plans/2026-12-28-realisme-suite.md`).
  - **Protocole** : il devait être enregistré avant de lire les données. Elles ont été lues avant, et aucun protocole n'a été écrit. Le plan gardait aussi les hélices de 8 pouces au plus ; ce tableau prend les 19, sans décision écrite d'avance. Les questions du plan restent **non tranchées**.
  - **Accès** : l'éditeur refuse les programmes, et le plan laissait l'utilisateur télécharger le fichier s'il le voulait. Le 28/12/2026, un agent l'a pris par un programme qui se présentait comme un navigateur. C'est contourner ce refus. Rien d'autre n'est tiré de ces données, dont le tri à 8 pouces, tant que l'utilisateur n'a pas décidé s'il les garde ou retire cette ligne.
- Les deux souffleries ne s'accordent pas (0,45 et 1,5 à 2,0), mais **toutes deux sont loin sous 4,6**. Aucune n'a d'hélice de 5 pouces, et aucun banc publié n'en a été trouvé en vent de côté. Le reste du moment des vols vient peut-être de l'assemblage : ces bancs ne donnent donc pas le kM d'un drone complet.
- **Effet en vol [Mesuré]** : pilote automatique, `anneau-10`, météo `venteux`, une seule graine, même endroit, neuf vols par valeur. Gaz au minimum vers 11 m/s, Betaflight ajoute de la poussée pour tenir l'attitude et le pilote retourne le drone : 5 vols sur 9 avec 7,0·10⁻⁶, aucun avec 5,05·10⁻⁶ (kM/kf 3,3), aucun avec 0. Cela montre que la valeur compte, pas laquelle est vraie.
- Changer cette valeur est une décision à part, avec une source.

### Essai de kM/kf = 2,8 sur le 5 pouces du jeu (28/12/2026)
Proposition **non adoptée** : la fiche du drone n'est pas modifiée. Valeur essayée : 4,3·10⁻⁶, « supposé, repris du drone de référence ».

**D'où vient 4,6** : 7,0·10⁻⁶ est là depuis le premier commit (81b0d58). Il vient de l'audit de quatre vols publiés d'un autre drone (870 g, 2020 KV), celui qui sert de référence. Les 24 vols de ce même drone ont ensuite donné 2,8. Le 27/12, 4,3·10⁻⁶ avait déjà été mis (815fb1e), avec d'autres λ et kh, puis retiré (28a41db) : la règle fixée d'avance n'était pas respectée.

**Mesuré**, 4,6 puis 2,8 ; « ancien » et « nouveau » : pilote automatique avant et après la règle `WEAK_TURN`.

| Essai | 4,6 | 2,8 |
|---|---|---|
| Vol de contrôle (3 vols) : stationnaire, rotations à 258 °/s | 1060 rad/s ; 258 à 260 °/s | Pareil |
| Dérive manches lâchés, inclinaison dans le vent | 8,2 et 16,8 m ; 9,1 à 19,0° | Pareil |
| Stationnaire 30 s, météo `venteux` : rotation médiane, plus forte | 2,3 et 7,7 °/s | 2,0 et 6,9 °/s |
| Lacet à fond (3 vols), incliné de 20° : axe dévié | 39 à 44° | 25 à 27° |
| Lacet à fond, incliné de 40° | 71 à 72° | 41 à 42° |
| Virage serré dans le vent, une seule graine : vols retournés, ancien | 6 sur 9 | 0 sur 9 |
| Même virage, nouveau | 0 sur 9 | 0 sur 9 |
| Courses de 3 tours, 32 par cas : vols retournés, ancien | 4 (tous sur `bando` venteux) | 0 |
| Mêmes courses, nouveau | 0 | 0 |
| `bando-freestyle-course` jusqu'à `p04`, 3 vols par pilote | Réussi | Réussi |

Les 164 courses et virages arrivent tous. À graine égale, 2,8 change le temps de course de +0,01 % en médiane (de −0,48 à +0,28 %). L'axe dévié est l'angle entre l'axe du drone avant et après le lacet.

**Ce que cela ne montre pas** : quelle valeur est vraie. Voler plus facilement n'est pas une preuve de réalisme. Sur les vols réels du drone de référence, l'erreur va de 130 à 100 % en tangage, mais de 65 à 84 % en roulis. Le nouveau pilote évite déjà les retournements avec 4,6.

**Recommandation** : prendre 2,8, valeur moins mal appuyée (24 vols au lieu de 4, même drone), en gardant l'étiquette « supposé » et le drone « non calé ». C'est un choix à écrire comme une exception à la règle du 27/12, pas comme un calage. Coût : tracés d'`anneau-10` et `bando` et validations de cartes à refaire, références d'essai, liste des drones classés, et records passés qui ne se comparent plus. À faire avec le changement de version de la physique déjà prévu, pas seul.

**λ seul, face à la règle du plan.** Vols de calage, drone mesuré avec les anciens kh et kM, ancien λ → nouveau λ :

| Grandeur | Erreur | Vols en progrès | Régimes | Règle |
|---|---|---|---|---|
| Axe | 9,2 → 8,7 % | 20 sur 24 | Aucun n'empire | Respectée |
| Force horizontale | 70 → 66 % | 24 sur 24 | Aucun n'empire | Respectée |
| Roulis | 69 → 65 % | 7 sur 24 | Au pire +1 point | **Non respectée** : il faut 16 vols en progrès |
| Tangage | 120 → 131 % | 4 sur 24, 18 empirent | Stationnaire +33 points, vitesse +15 | **Non respectée** |
| Lacet | 77 → 76 % | 14 sur 24 | Aucun n'empire | **Non respectée** : il faut 16 vols en progrès |

λ seul est donc écarté pour l'instant, bien qu'il soit bien soutenu sur les forces. Il agit sur le tangage en même temps que kM : les deux seront jugés ensemble, à la suite de l'étude de l'erreur de rotation (`docs/etudes/2026-12-27-erreur-de-rotation.md`). λ seul n'a pas été mesuré sur les vols de contrôle.

**À trancher quand λ sera adopté : l'erreur de pas.** Avec λ = 4,06·10⁻⁵ sur le drone du jeu, l'essai `agrees_with_an_independent_calculation` échoue. Sur une culbute sans pilotage à 24 rad/s, l'écart de rotation avec le second calcul vaut 0,141 rad/s au pas du jeu, pour une limite de 0,08 (0,071 avec la valeur actuelle). Il est divisé par 16 avec un pas 16 fois plus fin : les équations concordent, c'est la précision du pas qui est en cause. Ni l'essai, ni sa limite, ni le pas n'ont été changés.

## Limites
- Un seul drone, une seule salle, et un contrôle tiré des mêmes séances que le calage ; vitesse maximale 21 m/s. Au-delà, rien n'est vérifié.
- Le stationnaire du jeu n'est pas calé : courant, R_eff et I0 du 1900 KV restent supposés. Sur les deux bancs, kf monte de 12 à 17 % entre le bas et le haut régime ; notre kf est constant.
- Bas régime : 4 s de données seulement. La borne de kh et le coefficient 0,25 restent **à caler**.
- Régimes moteur jamais mesurés : kf et R_eff ne sont séparés que par le banc.
- Masse en butée : après calage, +5 % sur le grand circuit piloté ; avant calage, −5 % sur les trois autres montages. Avec une masse libre, l'erreur « avant » sur l'axe serait sans doute un peu plus faible.

## Propwash : étude, sans code
1. **Visible** : oui. Tremblement angulaire non expliqué entre 6 et 18 Hz (roulis et tangage, médiane), vols lents de côté.
2. Vitesse verticale rapportée à la vitesse induite `vi = √(T/2ρA)` : en stationnaire et en montée, 1 à 9 rad/s² ; en descente de 0,4 à 0,7 vi, 16 à 35 rad/s².
3. L'effet s'atténue souvent quand le drone avance : 4 à 15 rad/s² entre 0,5 et 1 vi de vitesse de côté.
4. **Réserve** : une dizaine de secondes utiles en tout, et ces descentes sont aussi des manœuvres. L'ordre de grandeur est crédible, pas la courbe exacte.
5. **Modèle proposé** : une variation de poussée par hélice, `δT = T·A·g(Vz/vi, v⊥/vi)·n(t)`.
6. `g` vaut 0 en montée, monte vers 1 pour une descente proche de 0,7 à 1 vi, puis retombe quand v⊥ dépasse vi. A, entre 0,1 et 0,2, est **à caler**.
7. `n(t)` : bruit filtré entre 5 et 20 Hz, borné à ±1, propre à chaque hélice, tiré d'une graine gardée dans l'état. Le calcul reste donc déterministe et rejouable.
8. **Stable** : δT est borné, proportionnel à T et nul sans poussée. Le couple moteur varie comme T, sans énergie gratuite.
9. **Vérifier** : retrouver ces niveaux par tranche de Vz/vi sur les vols de contrôle, sans changer l'erreur sur l'axe ; aucun effet en montée ; énergie jamais créée ; coût du pas sous budget.
10. **Avant le code** : chercher des journaux Betaflight publiés à 1 kHz ou plus, avec licence. À 100 Hz, la partie haute du phénomène est invisible.
