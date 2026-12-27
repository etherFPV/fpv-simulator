# Calage de la physique sur de vrais vols (étape 7)

**En bref** : sur 12 vols réels gardés pour le contrôle, l'erreur sur la force selon l'axe des hélices passe de 12,3 % à 8,6 %. Trois coefficients du drone du jeu changent : λ, kh et kM. Les rotations restent **non calées** : meilleures qu'avant, mais encore fausses, surtout sur les vols pilotés.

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
- Par montage (circuit simple ou grand, autonome ou piloté), ajustés sur les seuls vols de calage : centre de gravité, retard, masse à 5 % près. Même traitement avant et après.
- kf, kq, R_eff et I0 viennent du banc. λ, kh, kM, CdA vertical et l'inertie sont ajustés, avec un décalage de commande de 2,9 %.
- Un vol fabriqué par notre modèle, avec horloge décalée et repère basculé, est relu à moins de 1 % près. Cet essai a révélé une erreur de recalage de 1,6 ms, corrigée.

Refaire la mesure, avec les CSV des vols dans `<données>` :
```
drone-compare <données> config/calage/tii-racing.toml --set duty=0.029 \
  --weights 1,1,3,.4,.4,.2 --fit cg,delay,load --control
```
L'état « avant » est la révision 1 de cette fiche (commit 4cfdb69), avec `duty=0`.

## Résultat sur les 12 vols de contrôle
Erreur en %. Loi simple : `a·Σu + b·Σu²`, sans physique.

| Régime | Durée | Axe avant | **Axe après** | Loi simple | Sans kh ni kM | Roulis | Tangage | Lacet |
|---|---|---|---|---|---|---|---|---|
| Tout | 608 s | 12,3 | **8,6** | 16,3 | 11,3 | 129 → 76 | 141 → 79 | 85 → 74 |
| Stationnaire | 94 s | 14,8 | **3,7** | 4,5 | 5,0 | 275 → 197 | 138 → 162 | 164 → 139 |
| Vitesse, plus de 12 m/s | 40 s | 13,1 | **11,1** | 28,3 | 18,0 | 96 → 54 | 126 → 67 | 90 → 77 |
| Virage serré, plus de 3 g | 50 s | 10,7 | **8,3** | 15,1 | 11,1 | 145 → 84 | 150 → 78 | 101 → 85 |
| Plein gaz | 11 s | 9,2 | **8,1** | 13,2 | 9,2 | 275 → 162 | 278 → 120 | 154 → 118 |
| Bas régime | 4 s | 25,8 | **22,4** | 59,4 | 35,9 | 53 → 33 | 56 → 57 | 84 → 67 |

| Critère | Avant | Après |
|---|---|---|
| Axe : 15 % au plus et mieux que la loi simple, sur chaque vol | **Raté** : 11,5 à 13,7 %, mais battu par la loi simple sur 6 vols | **Atteint** : 5,9 à 10,1 %, meilleur sur les 12 |
| Angulaires sous 100 %, sur chaque vol | **Raté** | **Raté** : tangage de 108 à 212 % sur les 6 vols pilotés ; roulis 106 % (15p) ; lacet 151 et 171 % (15p, 16p) |
| Force horizontale (affichée) | 67 % | 64 % |
| Vitesse après 1 s, médiane (affichée) | 1,2 à 2,3 m/s | 0,13 à 0,50 m/s ; 1,6 à 2,0 sur 15p et 16p |
| Attitude après 0,2 s sans correction (affichée) | 3,9 à 64° | 2,1 à 29° ; rotation constante presque toujours meilleure (0,6 à 16°) |

### Rotations, vol par vol : critère non atteint
Le critère demandait moins de 100 % sur chaque axe de **chaque** vol. 6 vols sur 12 échouent, tous pilotés. Le seuil ne bouge pas : les rotations sont non calées. Erreur en %, avant → après.

| Vol de contrôle | Axe | Roulis | Tangage | Lacet | Angulaires sous 100 % |
|---|---|---|---|---|---|
| 03a-ellipse | 13,7 → 10,1 | 233 → 94 | 167 → 90 | 44 → 55 | oui |
| 03p-ellipse | 11,8 → 5,9 | 160 → 78 | 293 → 179 | 49 → 51 | **non** |
| 04a-ellipse | 12,5 → 8,9 | 245 → 96 | 180 → 95 | 47 → 57 | oui |
| 04p-ellipse | 12,0 → 6,2 | 199 → 93 | 346 → 212 | 48 → 53 | **non** |
| 09a-lemniscate | 13,4 → 6,8 | 97 → 48 | 115 → 88 | 38 → 53 | oui |
| 09p-lemniscate | 11,5 → 6,0 | 215 → 98 | 250 → 155 | 61 → 64 | **non** |
| 10a-lemniscate | 13,3 → 6,1 | 91 → 49 | 104 → 78 | 41 → 55 | oui |
| 10p-lemniscate | 12,5 → 7,8 | 221 → 97 | 284 → 179 | 70 → 72 | **non** |
| 15a-trackRATM | 12,8 → 8,5 | 60 → 43 | 86 → 67 | 89 → 77 | oui |
| 15p-trackRATM | 11,7 → 9,2 | 188 → 106 | 257 → 108 | 238 → 171 | **non** |
| 16a-trackRATM | 13,2 → 8,9 | 48 → 46 | 63 → 58 | 73 → 71 | oui |
| 16p-trackRATM | 12,1 → 10,1 | 171 → 96 | 254 → 109 | 212 → 151 | **non** |

**Lecture des règles.** Le plan ne dit pas à quelle grandeur s'applique « aucun régime n'empire ». Sur l'axe, grandeur qui a un seuil, tout progresse : 12 vols sur 12, tous les régimes. Étendue aux rotations, la règle n'est pas respectée : le tangage empire en stationnaire, et le lacet empire sur 8 vols sur 12, bien que sa moyenne baisse. L'inertie et le lacet ajustés ne sont donc **pas** reportés dans le jeu.

### Combien de fois le contrôle a été lu
| Version | Lectures | Détail |
|---|---|---|
| Avant (révision 1) | 2 | Centrage ajusté avec deux jeux de poids |
| Coefficients calés | 2 | Valeurs ajustées, puis arrondies avec centrage réajusté |
| Sans kh ni kM | 2 | Comme ci-dessus |
| kM multiplié par ct(j) | 1 | Rejeté |

La première lecture portait sur quatre versions figées d'avance ; elle a servi à garder les coefficients et à rejeter ct(j). La seconde n'a servi à aucun choix, mais les tableaux ci-dessus en viennent. Le plan prévoyait **une** lecture par changement : la seconde est un écart au plan.

Conséquences :
- L'axe est solide : 8,6 % aux deux lectures.
- Les rotations ne le sont pas : après calage, le tangage vaut 91 % puis 79 %, le roulis 78 % puis 76 %, selon le seul centrage. Avant calage, le tangage vaut 194 % puis 141 %. La première lecture est la moins favorable et reste la référence prudente. Roulis et tangage y dépassaient aussi 100 % sur 03a et 04a, soit 8 vols en échec.
- Ces 12 vols ne sont plus neufs. Un prochain changement, surtout sur les rotations, devra être confirmé sur d'autres vols ; sinon son résultat sera trop optimiste.

## Causes, par importance
1. **Trop de traînée et de moment de basculement** : λ et kM étaient trop forts de 47 et 62 %. L'étude passée ne portait que sur quatre vols.
2. **Constantes du moteur** : kf, kq et le décalage de commande expliquent l'essentiel de l'écart en stationnaire. Propre à ce drone.
3. **Portance de translation** : kh trop faible de 24 %. Sans kh ni kM, l'erreur en vitesse passe de 11 à 18 %.
4. **Moments presque statiques** : l'erreur angulaire se concentre sous 2 Hz. Le modèle prévoit des couples qui n'existent pas en vol d'avancement établi. Cause probable, non démontrée : l'air des hélices avant qui gêne celles de l'arrière.
5. **Commandes notées à 100 Hz seulement** : une partie du mouvement rapide est perdue. L'inertie ajustée en est sans doute gonflée.

## Termes essayés et rejetés
- **R_eff croissant avec le régime** : pas mieux, sur les vols de calage, qu'un simple décalage de commande ; le banc préfère une résistance constante.
- **kM multiplié par ct(j)** : roulis 78 → 67 % et tangage 91 → 80 % en moyenne. Rejeté : l'axe ne gagne rien (8,6 → 8,7 %), le tangage à plein gaz perd 4 points, le roulis de quatre vols pilotés empire de 16 à 39 points. Piste la plus sérieuse, à rejuger sur d'autres données.

## Ce qui passe au drone du jeu
Seuls des rapports sans dimension se transposent, entre hélices de forme voisine.

| Rapport | Avant | Après | 5 pouces du jeu | Contrôle indépendant |
|---|---|---|---|---|
| λ·D/kf | 5,0 | **3,4** | λ 6,0·10⁻⁵ → 4,06·10⁻⁵ | Vols CC0 : 2,9 en avant, 3,5 sur le côté (kf supposé 1,7·10⁻⁶) |
| kh·D²/kf | 58 | **76** | kh 5,5·10⁻³ → 7,2·10⁻³ | Aucun ; 68 à 89 selon l'ajustement |
| kM/kf | 4,6 | **2,8** | kM 7,0·10⁻⁶ → 4,3·10⁻⁶ | Aucun ; 2,7 à 3,7 selon l'ajustement |

**Non transposés** : masse, inertie, centrage, kf, kq, R_eff, I0, CdA et décalage de commande.

[Calculé] En palier, le drone du jeu s'incline moins et demande moins de régime :

| Vitesse | Inclinaison | Régime, rad/s | Moment qui cabre |
|---|---|---|---|
| 10 m/s | 24° → 18° | 1035 → 952 | 0,26 → 0,16 N·m |
| 20 m/s | 55° → 46° | 1563 → 1394 | 0,50 → 0,34 N·m |

## Limites
- Un seul drone et une seule salle ; vitesse maximale 21 m/s. Au-delà, rien n'est vérifié.
- Le stationnaire du jeu n'est pas calé : courant, R_eff et I0 du 1900 KV restent supposés. Sur les deux bancs, kf monte de 12 à 17 % entre le bas et le haut régime ; notre kf est constant.
- Bas régime : 4 s de données seulement. La borne de kh et le coefficient 0,25 restent **à caler**.
- Régimes moteur jamais mesurés : kf et R_eff ne sont séparés que par le banc.
- La masse ajustée du grand circuit piloté touche sa borne de +5 %.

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
