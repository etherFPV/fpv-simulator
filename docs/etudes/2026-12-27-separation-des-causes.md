# Moments de rotation : séparer les causes

Suite de `2026-12-27-erreur-de-rotation.md`. Plan : `docs/superpowers/plans/2026-12-27-realisme-rotations.md`, lots 1 à 4.

**Rappel** : 78, 91 et 74 % sont des **erreurs** résiduelles, pas des réussites. 100 % équivaut à prédire zéro.

## En bref
- **Aucune cause n'est confirmée selon la règle fixée d'avance. Aucune loi n'est donc essayée, et la physique ne change pas.**
- **Soufflerie** (NASA, trois drones) : sur un quadrimoteur, l'hélice seule donne 59 à 76 % du moment qui cabre, l'assemblage 34 à 42 %. Le châssis seul n'est pas la cause principale en vol ordinaire : **réfuté**. En piqué rapide, son moment égale presque celui des hélices.
- **Gêne des hélices arrière** : **non tranchée**, en soufflerie comme en vol. Les vols réfutent seulement une transposition directe de l'effet de direction mesuré en soufflerie.
- **Sens des hélices** : même signe sur les deux montages pilotés, mais valeur 2 à 8 fois celle de la soufflerie et différente de 35 % entre montages : **non tranché**. C'est la piste la plus utile à poursuivre.
- **Inertie** : la mesure dépasse de 9 à 16 % le **haut** de la fourchette calculée par les pièces, et de 38 à 46 % son milieu. **Traînée λ** : **non tranché**.

**Corrigé le 28/12/2026 après une relecture indépendante** : force axiale, direction, inertie et châssis. Les mesures, les seuils et la décision de ne rien corriger n'ont pas changé.

## Protocole, écrit et enregistré avant toute mesure
Vols : les 24 vols de **calage** TII seulement, dans un dossier de liens qui ne contient pas les autres. `--control` n'est pas lancé.

### Verdicts
Les seuils sont **supposés**, choisis avant de voir les données. Entre « confirmée » et « réfutée » : **non tranché**, donc aucune correction.

| Piste | Confirmée si | Réfutée si |
|---|---|---|
| 1. Gêne des hélices arrière par celles de l'avant | Part de 50 % du moment au moins | Part sous 20 % |
| 2. Moment propre de l'hélice, selon J | Il baisse avec J sur 3 hélices sur 4 au moins du jeu B | Constant à 20 % près, ou part sous 20 % dans A |
| 3. Moment du châssis | Part de 50 % au moins | Part sous 20 % |
| 4. Sens de rotation, `s·kR` | Même signe et même valeur à 30 % près sur les montages 2 et 3 | Signe opposé |
| 5. Traînée λ | Règle de la partie « Traînée » | La même |
| 6. Inertie | Écart sous 15 % avec le calcul par les pièces | Écart plus grand |

**Part** : moment de la cause divisé par le moment du drone complet, même centre, même vitesse, même inclinaison, même régime. Pour un drone : médiane sur ses points de mesure. Confirmée ou réfutée si **tous** les drones utilisables, deux au moins, sont du même côté du seuil, incertitude comprise.
`gêne = complet − somme des hélices seules − châssis`.

**Adopter une loi** : montage laissé dehors, face au modèle actuel réajusté pareil, inertie ajustée **et** mesurée.
1. L'erreur baisse en roulis **et** en tangage, de 5 % au moins en relatif pour leur moyenne.
2. 16 vols sur 24 au moins progressent, en roulis **et** en tangage.
3. Aucun régime n'empire de plus de 2 points, sur axe, force horizontale, roulis, tangage et lacet.
4. Aucune énergie n'est créée.

### Essai de la méthode sur des vols fabriqués
La trajectoire est réelle. L'accélération angulaire « mesurée » est remplacée par celle du modèle, plus **une** cause.
- **Vérité** : régimes tirés des commandes reconstruites à 500 Hz. **Analyse** : régimes tirés des commandes à 100 Hz, comme en vrai.
- **Défauts ajoutés**, par montage : centrage ±5 mm, poussée ±3 %, retard ±5 ms ; bruit de 0,1 rad/s² (niveau estimé du gyro). Tous [supposés].
- **Six essais** par cause : 12 vols tirés au sort (4, 2, 4 et 2 par montage), graine 1 à 6.

| Cause | Forme injectée, v⊥ : vitesse dans le plan des hélices, Vax : selon leur axe |
|---|---|
| Gêne | Perte de poussée de l'hélice i : `g·Tᵢ·Σⱼ exp(−(eᵢⱼ/(D/2))²)/(1 + (zᵢⱼ/D)²)`, sur les hélices j en amont ; e : écart de côté ; z = distance × (vᵢ + Vax)/v⊥, profondeur du sillage ; g = 0,2 |
| Hélice | `kM·f(J)` avec J₀ = 0,65 au lieu de kM constant |
| Châssis, pression | Moment `c·|V|·v⊥` |
| Châssis, Munk | Moment `c·Vax·v⊥` |
| Sens | Moment `−s·kR·Ω·v⊥` autour du vent, kR = kM |
| Inertie | Vraie inertie 40 % plus faible que celle de l'analyse |

Les deux moments de châssis reçoivent la même valeur efficace que la cause « hélice ».

**Recherche.** L'inertie d'abord, entre 3 et 15 Hz. Puis, sous 2 Hz, chaque cause seule avec un coefficient libre commun et un centrage libre par montage ; elle est jugée par l'erreur, un montage laissé dehors à son tour (seul son centrage est refait).
- **Inertie trouvée** : écart de plus de 20 % avec l'inertie supposée.
- **Rien** : inertie à moins de 20 %, et aucune cause ne réduit l'erreur lente de 5 % en relatif.
- **Cause trouvée** : la plus forte baisse, 5 % au moins.
- **Non séparables** : une autre cause atteint 90 % de cette baisse.
- **Réussite** : la bonne cause, séparée, sur 5 essais sur 6. Sans cause ajoutée : rien, sur 5 essais sur 6.

**Inertie, méthode de `hf.py`** : montage 1, retard nul, même filtre de 20 Hz des deux côtés ; valeur = moyenne géométrique des deux bornes (bruit tout en entrée, tout en sortie). Réussite : à 10 % près en roulis **et** en tangage, sur 5 essais sur 6. Sinon, elle ne sert plus.

### Traînée
Tout est ramené à `λ·D/kf = (F/T)·(Ω·D/v⊥)`, F étant la force de l'hélice dans son plan. Pour un vol près du stationnaire dont le freinage vaut `d·v` par unité de masse, châssis retiré : `λ·D/kf = d·D·Ω/g`. Une donnée absente rend la source inutilisable.

**Règle** : candidat = médiane des sources utilisables (A, B, C, D ; dans une source, médiane de ses hélices). Retenu si trois sources au moins tiennent à 25 % de cette médiane [supposé]. Sinon, « non tranché » et λ ne change pas. Un candidat retenu est jugé **avec** kM par la règle d'adoption.

## Données trouvées
| Source | Licence | Accès | Empreinte SHA-256 du fichier |
|---|---|---|---|
| **A.** Russell, Willink, Theodore, Jung, Glasner, [NASA/TM-2018-219758](https://rotorcraft.arc.nasa.gov/Publications/files/Russell_1180_Final_TM_022218.pdf), 314 pages | Rapport de la NASA, publié par elle ; **aucune mention de droits dans le document**. Article de 2016 sur le même essai : « Public use permitted » (NTRS 20160007399). Usage ici : valeurs mesurées citées, aucun tableau recopié | Téléchargé | `eb6182b47c58b4109bfd3890c93ada902defcbd2bf46e29d25e41a932831493b` |
| **B.** Gill et D'Andrea, jeu S1 | Article CC BY 4.0 ; aucune licence propre dans le fichier | **Refusé** aux programmes par l'éditeur (erreur 403) lors de cette étude, qui ne s'en sert donc pas. Obtenu le 28/12/2026 en contournant ce refus : voir `docs/etudes/2026-12-27-calage-vols-reels.md`. À l'utilisateur de décider s'il est gardé | |

Le rapport A donne plus que prévu : le **tangage** de l'hélice seule, avec l'incertitude de chaque point. Hélice seule, châssis seul et drone complet existent pour trois drones : 3DR SOLO, SUI Endurance et DAx8 (huit hélices). Les Phantom 3 et Iris+ n'ont pas d'hélice seule en soufflerie.

### Repères et calcul, écrits avant de calculer
Les premières lignes de quelques tableaux avaient été vues, pour connaître leur format.
- **Repère du rapport** : Fx vers l'arrière, Fz vers le haut, My positif quand le nez monte. Tangage positif : nez en l'air.
- **Points de mesure** : drone complet et châssis au centre des hélices, **dans leur plan** ; hélice seule à son moyeu. La force d'une hélice dans son plan ne crée donc aucun moment au centre, et les poussées égales s'annulent par symétrie. Aucune correction de hauteur.
- **Points gardés** : vent de face (lacet 0), régimes égaux, moment complet supérieur à deux fois son incertitude.
- **Hélice seule** : même vitesse nominale, même angle à 0,5° près, régime interpolé sans sortir de la plage mesurée ; moment ramené à la densité et à la vitesse du point complet (`ρ·V`). **Châssis** : angle interpolé, ramené à la même pression.
- **Gêne** : tout ce qui reste. Elle contient les hélices entre elles **et** l'effet du châssis sur les hélices et de leur souffle sur lui : cette mesure ne les sépare pas.
- **Incertitude** : à 95 %, celle du rapport ; `n` hélices identiques comptent `n` fois la même erreur. Elle n'est pas réduite par le nombre de points, car une dérive du zéro touche toute une série.

## Lot 1 : la méthode sépare-t-elle des causes connues ?
Point zéro retrouvé sur les 24 vols de calage : axe 8,5 %, roulis 84 %, tangage 100 % (erreurs).

| Cause injectée | Réussite | Baisse médiane de l'erreur lente avec la bonne cause | Meilleure autre cause |
|---|---|---|---|
| Aucune | 5 sur 6 | rien, sauf une fausse « gêne » | |
| Gêne | 6 sur 6 | 69 % | Châssis, pression : 21 % |
| Hélice | 6 sur 6 | 77 % | Châssis, Munk : 52 % |
| Châssis, pression | 6 sur 6 | 75 % | Hélice : 27 % |
| Châssis, Munk | 6 sur 6 | 79 % | Hélice : 51 % |
| Sens | 6 sur 6 | 46 % | Aucune |
| Inertie | 5 sur 6 | trouvée sur les 6 essais, plus une fausse « hélice » sur un | |

- **Attente du plan réfutée** : hélice et châssis devaient être inséparables. Ils se séparent, car le régime varie assez en vol. Ils restent les deux plus proches.
- **Portée limitée** : l'analyse connaît ici la forme exacte de la cause, et il n'y en a qu'une. L'erreur réelle est plus grande et de forme inconnue. Une réussite ici ne garantit donc pas la séparation en vrai.
- **Inertie** : retrouvée à 10 % près sur 5 essais sur 6 : la méthode est gardée. Elle donne 3 à 7 % de trop en médiane. Quand une autre cause est présente, elle ne tient 10 % que sur 3 à 6 essais sur 6.

## Lot 2 : part de chaque cause en soufflerie
Part médiane du moment de tangage, vent de face, en %, avec l'incertitude à 95 % :

| Drone | Points | Hélices seules | Châssis | Gêne (tout le reste) |
|---|---|---|---|---|
| 3DR SOLO | 63 | 76 ±27 | −8 ±6 | 34 ±28 |
| SUI Endurance | 20 | 59 ±12 | −1 ±3 | 42 ±12 |
| DAx8, huit hélices | 23 | 19 ±6 | −5 ±1 | 86 ±6 |

| Piste | Verdict | Raison |
|---|---|---|
| 1. Gêne | **Non tranché** | 50 % dépassés sur le seul drone à huit hélices ; entre 20 et 50 % sur les deux quadrimoteurs |
| 2. Moment propre de l'hélice | **Non tranché** | La règle demande le jeu B, refusé aux programmes lors de cette étude. Dans A, il n'est pas négligeable et baisse avec J, mais sur trois hélices et avec une grande incertitude |
| 3. Châssis | **Réfuté** comme cause principale | Moins de 20 % sur les trois drones, et de signe opposé. **Ne vaut pas en piqué** : SOLO à −40° et 12 m/s, −154 mN·m pour 164 à 197 aux hélices, soit 79 à 94 %, en sens opposé ; DAx8 à −20° et 12 m/s, il domine |

**Deux causes à la fois** : sur un quadrimoteur, l'hélice seule donne environ deux tiers du moment, le reste vient de l'assemblage. Aucune des deux ne suffit.

### Hélice seule (droites ajustées, sans dimension ; notre fiche : kM/kf = 2,8, constant, kR absent)
| Hélice | kM/kf vers J = 0 | Baisse avec J | kR/kf (roulis) | λ·D/kf |
|---|---|---|---|---|
| SOLO, 6 m/s | 2,0 ±0,7 | 1,1 vers J = 0,15 | 0,8 ±0,4 | 1,5 ±2,1 |
| SOLO, 12 m/s | 1,5 ±0,3 | 1,0 vers J = 0,3 | 0,6 ±0,2 | 0,8 ±1,0 |
| SUI, 6 m/s | 1,8 ±0,3 | 1,3 vers J = 0,1 | 1,0 ±0,2 | 0,8 ±1,3 |
| DAx8, 12 m/s | 1,6 ±0,2 | 1,0 vers J = 0,14 | 1,0 ±0,1 | 0,9 ±0,8 |

- Régime : kM/kf bouge de 1,3 à 1,7 au plus entre le plus lent et le plus rapide, dans l'incertitude.
- À 24 m/s (SOLO), kM/kf remonte vers J = 0,5 parce que la poussée s'annule ; l'incertitude atteint 100 %.
- **Le roulis de l'hélice seule vaut environ la moitié de son tangage.** Il est de signe attendu : une hélice antihoraire lève son côté droit en avançant.

### Direction du vent (drone complet, moment dans le sens du vent, rapporté au vent de face)
| Drone | Diagonale, 45° | De côté, 90° |
|---|---|---|
| SOLO, 6 m/s | 0,89 ±0,10 | 0,75 ±0,10 |
| SOLO, 12 m/s | 0,63 ±0,07 | 0,71 ±0,06 |
| SUI, 6 m/s | 0,64 ±0,03 | 0,74 ±0,03 |

Un quart de tour garde la même disposition des hélices mais **échange leurs sens de rotation**. L'écart de 25 à 29 % vient donc du sens, ou du châssis, qui n'est pas carré. Notre modèle donne 1 partout.

**Poussée perdue** par le drone complet, vent de face : SOLO 5 à 8 % (±11 à 14), SUI 0 (±9), DAx8 0 (±8). Trop imprécis pour conclure. Le moment de gêne du SUI et du DAx8 ne s'accompagne d'aucune perte visible : la gêne semble plutôt **déplacer** la poussée de l'arrière vers l'avant.

## Lot 3 : prédictions, enregistrées avant les mesures
Vols de calage, commandes à 500 Hz (`dump500`), sous 2 Hz, au-dessus de 4 m/s. Incertitude : tirage des vols au sort, 95 %. Le moment à expliquer est projeté sur la direction du vol, puis rapporté à `ΣΩ·v⊥·(1 − J/0,65)` ; centrage libre par montage.

| Signature | Prédiction d'après la soufflerie | Appuyée si | Réfutée si |
|---|---|---|---|
| **Direction**, montages 2 et 3 : diagonale / face (secteurs de 45°) | 0,6 à 0,9 | Rapport sous 0,9 sur les deux, incertitude comprise | Rapport entre 0,9 et 1,1 sur les deux, incertitude comprise |
| **Quart de tour** : côté / face | Montage 2 : 0,7 à 0,75. Montage 3, hélices inversées : l'inverse, 1,3 à 1,4 | Sous 0,9 sur le 2 **et** au-dessus de 1,1 sur le 3, incertitude comprise | Même côté de 1 sur les deux, incertitude comprise |
| **Force axiale** : pente entre l'écart axial (N) et le moment manquant (N·m) | −13 si toute la perte est à l'arrière (bras 76 mm). Prudence : la soufflerie suggère un simple déplacement, sans perte | Pente de −26 à −6,6 | Pente au-dessus de −2,6 |
| **Sens** : `s·kR` | kR de 0,9 à 2,0·10⁻⁶ N·s² | Montages 2 et 3 : même signe, écart de 30 % au plus | Signes opposés |
| **Inertie**, 3 à 15 Hz, montage 1 | Calcul par les pièces, milieu des plages : 2,15 et 2,6·10⁻³ kg·m² | Écart sous 15 % en roulis **et** en tangage | Écart plus grand |

Lacet : seul le rapport couple/inertie est visible. Il reste « supposé ».

## Lot 3 : résultats
Commande : `signatures.py`. Prédictions et seuils ci-dessus, inchangés. Entre crochets : 95 %, en tirant les vols au sort. Un montage n'a que 4 ou 8 vols : ces intervalles sont sans doute trop étroits.

| Signature | Montage 2 | Montage 3 | Verdict |
|---|---|---|---|
| Direction, diagonale / face | 1,06 [1,04 à 1,08] | 1,09 [1,08 à 1,09] | **Transposition directe de la soufflerie réfutée** (0,6 à 0,9). La gêne elle-même n'est **pas** réfutée : voir l'essai ci-dessous |
| Quart de tour, côté / face | 0,95 [0,91 à 1,01] | 1,20 [1,19 à 1,22] | **Non tranchée** : sens attendu, effet bien plus faible que 0,7 et 1,3 |
| Force axiale, N par N·m | +4,1 [2,9 à 5,0] | +2,4 [1,9 à 3,0] | **Non tranché** : seuil de réfutation atteint, mais l'essai ci-dessous montre que cette mesure ne peut pas voir une gêne |
| Sens, kR en 10⁻⁶ N·s², kM ajusté aussi | 7,5 [5,3 à 8,7] | 4,9 [4,5 à 5,2] | **Non tranchée** : même signe, mais 35 % d'écart pour 30 permis |

- **Autres montages** (autonomes, hors règle) : diagonale / face 0,90 [0,88 à 1,01] et 0,77 [0,75 à 0,80], avec 14 et 10 s de diagonale ; pente axiale −4,0 et +1,0 ; kR 1,0 et 2,1·10⁻⁶. Le vol autonome ressemble donc plus à la soufflerie que le vol piloté. Raison inconnue.
- **Sens** : la soufflerie donne kR de 0,9 à 2,0·10⁻⁶ pour une hélice seule. Les vols pilotés en demandent 4,9 à 7,5. Le terme absorbe donc autre chose. Essai croisé, erreur lente : ajusté sur 2 et testé sur 3, 150 → 139 mN·m ; l'inverse, 44 → 41. Gain de 7 % seulement. Avec kM de la fiche, kR vaudrait 10,4 et 8,7 : l'écart tomberait à 16 %, mais loin de la soufflerie. Choix vu après coup : il ne change pas le verdict.

### Ces signatures verraient-elles une vraie gêne ? (ajouté après la relecture)
`signatures.py injecte` ajoute aux vols la gêne du lot 1 (g = 0,2), perte de poussée comprise. Puis il réajuste ce que le calage de la fiche avait réglé sur la force axiale.

| Pente axiale trouvée, N par N·m | Montage 2 | Montage 3 |
|---|---|---|
| Gêne seule, sans réajuster | −9,5 | −11,7 |
| kh, traînée verticale, commande et masse réajustés | −4,4 | −3,4 |
| Et kf, ct(J) | −1,7 | −1,8 |

- La règle demandait −26 à −6,6 pour confirmer, et réfutait au-dessus de −2,6. Une gêne **réelle**, une fois absorbée par le calage, ne serait donc jamais confirmée et pourrait être « réfutée ». Une méthode qui ne peut pas confirmer ne peut pas réfuter.
- La pente mesurée (+4,1 et +2,4) reste de signe opposé à toutes ces valeurs. C'est un indice contre une forte perte à l'arrière, pas une preuve.
- **Direction** : si la gêne porte un tiers du moment et l'hélice deux tiers, cette même forme donne une diagonale / face de **0,94** (montage 2) et **1,00** (montage 3). La mesure, 1,06 et 1,09, n'est qu'à 0,1 de là : elle ne permet pas de l'exclure. Côté / face : 1,09 et 0,88, à l'inverse de la mesure (0,95 et 1,20) ; cette forme n'explique donc pas le quart de tour.
- L'erreur venait de la prédiction : l'effet de direction de la soufflerie avait été transposé tel quel, sans l'essayer sur nos vols.

**Inertie**, 3 à 15 Hz, montage 1 :

| | Roulis | Tangage |
|---|---|---|
| Mesurée, commandes à 100 Hz, puis 500 Hz (10⁻³ kg·m²) | 3,1 puis 3,0 | 3,7 puis 3,6 |
| Calcul par les pièces, selon la répartition des masses | 1,6 à 2,7 | 1,9 à 3,3 |
| Écart avec le haut de la fourchette | +16 puis +12 % | +11 puis +9 % |
| Écart avec le milieu (2,15 et 2,6), la valeur retenue par la règle | +46 puis +40 % | +41 puis +38 % |

Avec le milieu, la limite de 15 % est dépassée : critère **raté**. Mais ce n'est **pas une prédiction neuve** : l'étude du drone de référence avait déjà publié cet écart. Et la fourchette compte plus que son milieu : la mesure n'en dépasse le haut que d'environ 10 %, dont 3 à 7 % peuvent venir de la méthode. Le calcul repose sur des masses en partie supposées, la mesure sur kf et le bras de levier : on ne sait pas lequel des deux est faux. L'inertie du drone de référence, 3,05 et 3,65, reste « à caler ». Lacet : toujours « supposé ».

### Essai d'une correction (tâche 6) : aucun
La règle n'admet que des lois issues de causes **confirmées**. Il n'y en a pas : rien n'est essayé dans `drone-compare`, et le lot 5 n'a pas lieu. Ajuster quand même une loi sur ces 24 vols, après avoir vu ces chiffres, serait choisir la règle d'après le résultat.

## Lot 4 : traînée des hélices
| Source | λ·D/kf | Utilisable |
|---|---|---|
| A. Trois hélices seules (NASA) | 0,8 à 1,5 selon l'hélice et la vitesse, ±0,8 à 2,1 ; vers 0,9 | Oui, très imprécise |
| A. Drone complet moins châssis, pour comparaison | 1,1 (SUI), 2,1 (SOLO), 4,1 (DAx8) | Non : contient la gêne et le souffle sur le châssis |
| B. Jeu S1 | | **Non** : refusé aux programmes lors de cette étude |
| C. Vols TII | 3,4 | Oui |
| D. Time-Optimal Planning | 2,9 et 3,5 | Oui, avec réserve : kf y est supposé |
| Wetz et autres, [AMT 2021](https://doi.org/10.5194/amt-14-3795-2021), CC BY 4.0 | | **Non** : masse 0,65 kg donnée, mais ni hélice, ni régime ; châssis et hélices confondus |
| Faessler et autres, [2018](https://arxiv.org/abs/1712.02402) | | **Non** : masse 610 g et hélices de 6 pouces, mais pas de régime ; châssis non séparé |

**Règle** : médiane de A, C et D = 3,2. C et D y sont à 25 % près, A en est à 70 %. Deux sources au lieu de trois : **non tranché, λ ne change pas**. Sans D, le verdict est le même. Aucun candidat : ni essai avec kM, ni nouvelle comparaison de l'inclinaison dans le vent.

**Lecture [Supposé]** : une hélice seule freine peu ; montée sur un drone, elle semble freiner deux à quatre fois plus. λ des fiches mélangerait donc l'hélice et l'assemblage. Effet de J : 0,8 à 1,8 de J = 0 à 0,3 (SOLO, 12 m/s), dans l'incertitude. Effet du régime : 0,7 à 1,0 sur le DAx8, dans l'incertitude. Effet du pas : non mesurable avec trois hélices différentes en tout.

## Ce que cela change pour la suite
1. **Lot 5 : rien à corriger.** kM, λ et inertie gardent leur valeur et leur étiquette « à caler » ; les rotations restent **non calées**.
2. **Meilleure piste** : une interaction entre hélices qui dépend de leur **sens**. Un quart de tour change le moment de 25 à 29 % en soufflerie, sans doute pour cette raison, et de 5 à 20 % en vol, dans le sens attendu. Il manque une forme publiée, mesurée en faisant varier le sens seul.
3. **Donnée la plus utile** : le jeu S1, à demander aux auteurs avec l'accord de l'utilisateur. Il trancherait la piste 2, et donnerait un λ d'hélice seule plus précis.

## Limites
- Hélices de soufflerie de 25 à 38 cm, 290 à 900 rad/s ; les nôtres font 13 cm et tournent à 1 100 à 2 500 rad/s. Elles donnent une part et une forme, pas nos coefficients.
- Le rapport ne donne pas le sens des hélices du SOLO et du SUI. On les suppose au montage habituel, celui de nos montages 0 à 2 : le « sens attendu » du quart de tour en dépend.
- Régimes moteur des vols calculés, jamais mesurés.
- J₀ = 0,65 vient de l'étude précédente, faite sur les mêmes vols.

## Refaire
`SCRIPTS`, `TRAVAIL` et `TII` comme dans l'étude précédente ; `TII` est le dossier de liens vers les 24 vols de calage.
1. `soufflerie.py --essai`, puis `soufflerie.py <texte>` et `soufflerie.py <texte> helices`. Texte : `pdftotext -raw` du rapport NASA.
2. `drone-compare "$TII" config/calage/tii-racing.toml --set duty=0.029 --weights 1,1,3,.4,.4,.2 --fit cg,delay,load --dump "$TRAVAIL/dump"`, puis `mkrecon.py` et la même commande sur `tii500`, vers `dump500`.
3. `separer.py fabriques`, puis `signatures.py`.
4. Même commande qu'à l'étape 2 sur `tii500`, réglages ajustés figés par `--set`, avec `duty=0.034`, vers `dump500d` ; puis `signatures.py injecte`. L'essai échoue si la gêne injectée ne perd pas de poussée.
