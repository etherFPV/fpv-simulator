# Moments de rotation : séparer les causes

Suite de `2026-12-27-erreur-de-rotation.md`. Plan : `docs/superpowers/plans/2026-12-27-realisme-rotations.md`, lots 1 à 4.

**Rappel** : 78, 91 et 74 % sont des **erreurs** résiduelles, pas des réussites. 100 % équivaut à prédire zéro.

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
| **B.** Gill et D'Andrea, jeu S1 | Non lue | **Refusé** aux programmes par l'éditeur (erreur 403) ; aucune autre copie officielle trouvée. À demander aux auteurs, avec l'accord de l'utilisateur | |

Le rapport A donne plus que prévu : le **tangage** de l'hélice seule, avec l'incertitude de chaque point. Hélice seule, châssis seul et drone complet existent pour trois drones : 3DR SOLO, SUI Endurance et DAx8 (huit hélices). Les Phantom 3 et Iris+ n'ont pas d'hélice seule en soufflerie.

### Repères et calcul, écrits avant de calculer
Les premières lignes de quelques tableaux avaient été vues, pour connaître leur format.
- **Repère du rapport** : Fx vers l'arrière, Fz vers le haut, My positif quand le nez monte. Tangage positif : nez en l'air.
- **Points de mesure** : drone complet et châssis au centre des hélices, **dans leur plan** ; hélice seule à son moyeu. La force d'une hélice dans son plan ne crée donc aucun moment au centre, et les poussées égales s'annulent par symétrie. Aucune correction de hauteur.
- **Points gardés** : vent de face (lacet 0), régimes égaux, moment complet supérieur à deux fois son incertitude.
- **Hélice seule** : même vitesse nominale, même angle à 0,5° près, régime interpolé sans sortir de la plage mesurée ; moment ramené à la densité et à la vitesse du point complet (`ρ·V`). **Châssis** : angle interpolé, ramené à la même pression.
- **Gêne** : tout ce qui reste. Elle contient les hélices entre elles **et** l'effet du châssis sur les hélices et de leur souffle sur lui : cette mesure ne les sépare pas.
- **Incertitude** : à 95 %, celle du rapport ; `n` hélices identiques comptent `n` fois la même erreur. Elle n'est pas réduite par le nombre de points, car une dérive du zéro touche toute une série.
