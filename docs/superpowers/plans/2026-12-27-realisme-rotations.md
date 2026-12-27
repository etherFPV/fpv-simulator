# Réalisme des rotations et de la traînée : plan

**But** : trouver pourquoi les rotations sont mal prédites, puis corriger seulement ce qui est prouvé.

**Documents** : noyau de vol, sections 7, 11, 12 et 14 ; atelier de drones, section 8 ; études `erreur-de-rotation`, `calage-vols-reels`, `drone-de-reference`, `batterie-et-trainee` et `meteo-vol` (cette dernière sur la branche météo). Règles de test : `docs/tests.md`.
**Étude à produire** : `docs/etudes/2026-12-27-separation-des-causes.md`, protocole enregistré **avant** toute mesure.

## Point de départ
**78, 91 et 74 % sont des erreurs, pas des taux de réussite.** 100 % équivaut à prédire zéro : le modèle n'explique presque rien des accélérations de rotation.

| Fiche | Vols | Roulis | Tangage | Lacet |
|---|---|---|---|---|
| Comparaison (`config/calage/tii-racing.toml`) | 12 de contrôle | 78 % | 91 % | 74 % |
| La même | 24 de calage | 84 % | 100 % | 73 % |
| Drone de référence du jeu, inertie plus juste | 24 de calage | 123 % | 141 % | 112 % |

Déjà établi, à ne pas refaire :
- l'erreur est surtout lente (sous 2 Hz) ; l'inertie ajustée est gonflée pour la masquer ;
- en tangage, le moment manquant baisse quand l'avance J de l'hélice monte ;
- `kM·f(J)`, `kM·ct(J)` et la table complète sont **rejetés** par la règle fixée d'avance : aucune loi commune ne convient au roulis du montage 2 ;
- écartés comme cause unique : ordre des moteurs, signes, bruit du gyro, filtres, centrage seul.

## Pourquoi les vols TII ne suffisent pas
1. **Moment d'hélice et moment de châssis se confondent** : `kM·(1 − J/J₀)·Ω·v⊥` contient un terme en `Vax·v⊥`, sans régime. Aucun ajustement ne les sépare.
2. **Le sens des hélices et le montage se confondent** : seuls les vols pilotés du grand circuit (montage 3) ont les hélices inversées.
3. **Peu de vol de côté** [Mesuré, calage, au-dessus de 4 m/s] :

| Montage | Vers l'avant ou l'arrière | En diagonale | De côté |
|---|---|---|---|
| 0, autonomes | 31 s | 14 s | 1,5 s |
| 1, autonomes, grand circuit | 56 s | 10 s | 0,6 s |
| 2, pilotés | 281 s | 91 s | 39 s |
| 3, pilotés, grand circuit | 54 s | 79 s | 10 s |

La « réussite » en roulis des autonomes repose donc sur très peu de données. Il faut d'abord la **soufflerie**, qui mesure l'hélice seule, le châssis seul et le drone complet.

## Données
Licence relue à la source avant tout usage, puis notée dans l'étude avec l'empreinte SHA-256. Rien n'est copié dans le dépôt.

| Source | Apport | Licence | État au 27/12/2026 |
|---|---|---|---|
| **A.** Russell et autres, NASA Ames, [2016](https://ntrs.nasa.gov/citations/20160007399) et rapport TM-2018-219758 | Quatre quadrimoteurs et un octocoptère à 6 et 12 m/s : drone complet, châssis seul, et trois hélices seules. Le 3DR SOLO a presque notre espacement : 1,15 diamètre, contre 1,17 | « Public use permitted » pour l'article ; rapport à vérifier | Article lu. Il donne le **roulis** de l'hélice seule ; son **tangage** est à chercher dans le rapport |
| **B.** Gill et D'Andrea, ETH, [Drones 2019, 3, 77](https://doi.org/10.3390/drones3040077), jeu S1 | 19 hélices de 6 à 12 pouces, 0 à 18 m/s, 150 à 600 rad/s, de −10 à 90° : tangage, roulis, traînée | CC BY 4.0 pour l'article ; jeu S1 à vérifier | Téléchargement automatique refusé : chercher le dépôt de l'ETH |
| **C.** TII Racing, 24 vols de calage | Notre seul drone comparé | CC BY 4.0 | Sur place |
| **D.** Time-Optimal Planning, 4 vols | Traînée d'un autre drone | CC0 | Déjà utilisé |
| **E.** Blackbird | Régime moteur mesuré, 7 m/s au plus | MIT sur le dépôt ; données à confirmer | Serveur introuvable |
| **F.** NeuroBEM | Régime moteur mesuré, vols rapides | **Aucune trouvée** | Serveur muet ; mesure locale seulement |

**Limites** : A et B portent sur des hélices plus lentes que les nôtres (600 rad/s, contre 1 100 à 2 500). Elles donnent la **forme** et la **part** de chaque cause, pas nos coefficients.

**NeuroBEM** : garder la séparation de `travail/neurobem/`. Tant que la licence manque : aucun chiffre publié, aucun coefficient du jeu tiré de ces vols, aucune décision de fusion fondée dessus.

## Vols de contrôle TII
- Ils ont déjà été lus plusieurs fois et viennent des mêmes séances : ils **confirment**, ils ne prouvent pas.
- Travail fait dans un dossier de liens vers les 24 vols de calage : l'outil ne peut pas ouvrir les autres.
- `--control` n'est lancé qu'à la tâche 9, **une fois**, coefficients, code et commande enregistrés avant.

## Pistes, expériences et corrections
« Correction » : seulement si la piste est confirmée et que l'essai de la tâche 6 réussit.

| Piste | Expérience et donnée | Confirmée si | Réfutée si | Correction éventuelle |
|---|---|---|---|---|
| **1. Gêne des hélices arrière par celles de l'avant** | A : drone complet, moins hélices seules, moins châssis. C : vol droit contre vol en diagonale | Sa part atteint 50 % du moment | Part sous 20 % | Perte de poussée selon la position dans le vent |
| **2. Moment propre de l'hélice, kM** | A et B : hélice seule, moment selon J et vitesse de côté | Il baisse avec J sur au moins 3 hélices de B sur 4 | Il est constant à 20 % près, ou négligeable dans A | `kM·f(J)`, forme tirée de la soufflerie |
| **3. Moment du châssis** | A : châssis seul, hélices retirées | Part de 50 % au moins | Part sous 20 % | Centre de poussée ou moment en `V·v⊥` |
| **4. Sens de rotation** | A et B : roulis de l'hélice seule, de signe lié au sens. C : une seule valeur doit servir aux quatre montages | Même signe et même valeur à 30 % près sur les montages 2 et 3 | Signe opposé entre montages | Moment `s·kR·Ω·v⊥`, absent du modèle aujourd'hui |
| **5. Traînée λ des hélices** | A et B : traînée de l'hélice seule, en `λ·D/kf`. A : châssis à part | Voir tâche 7 | Voir tâche 7 | λ et CdA, jugés avec kM |
| **6. Inertie** | C, 3 à 15 Hz, après essai sur vol fabriqué | Écart sous 15 % avec le calcul par les pièces | Écart plus grand | Valeur des hautes fréquences, jamais d'un ajustement sur toute la bande |

### Ordres de grandeur, avant mesure [Calculé]
- **Piste 1, crédible** : à 6 m/s en stationnaire, notre kM vaut un écart de poussée de 20 % entre avant et arrière. L'article A trouve 5 % de portance perdue sur le SOLO complet à 6 m/s. Si toute la perte est à l'arrière, cela fait 10 %, environ la moitié du moment. Autre drone : un indice, pas une preuve.
- **Piste 4, sans doute faible seule** : les sens opposés s'annulent presque. Avec 52 à 55 % de la poussée sur une diagonale, il reste 2 à 5 % de l'effet de kM, à coefficient égal. Le sens peut agir autrement, par le sillage.
- **Piste 6, conséquence plus que cause** : une inertie fausse donnerait la même erreur à toutes les fréquences, ce qui n'est pas mesuré.

## Critères, fixés maintenant
Aucun ne bouge après une mesure. Un critère raté est écrit comme raté. Les seuils de 20, 30 et 50 % ci-dessus sont **supposés**, choisis avant de voir les données. Entre « confirmée » et « réfutée » : **non tranché**, donc aucune correction.

**Adopter un terme** (règle de l'étude précédente). Un montage est laissé dehors, 24 vols de calage, face au modèle actuel réajusté de la même façon, avec l'inertie ajustée **et** l'inertie mesurée :
1. l'erreur baisse en roulis **et** en tangage, de 5 % au moins en relatif pour leur moyenne ;
2. au moins 16 vols sur 24 progressent, en roulis **et** en tangage ;
3. aucun régime n'empire de plus de 2 points, sur axe, force horizontale, roulis, tangage et lacet ;
4. aucune énergie n'est créée.

**Réussite finale**, sur les 12 vols de contrôle : moins de 100 % sur chaque axe de **chaque** vol, et force axiale à 15 % au plus, meilleure que la loi simple.

## Version de la physique et anciens journaux
| Changement | `PHYSICS_VERSION` | Anciens journaux et records |
|---|---|---|
| Étude ou `drone-compare` seul | Inchangée | Aucun effet |
| Terme nouveau, champ facultatif de la fiche, nul par défaut | **Mineure** suivante | Journaux rejoués au bit près ; records gardés |
| Nouvelle valeur dans une fiche | Inchangée | `drone_rev` et `params_blake3` changent : nouveaux records pour ce drone. Un journal contient sa fiche : il se rejoue |
| Formule ou pas de calcul modifié pour une même fiche | **Majeure** | Records plus comparables. Un ancien journal peut diverger : le lecteur l'annonce avec sa version |

Choix de ce plan : terme facultatif neutre, donc version mineure. Météo et dégâts prennent déjà la 1.1.0 : attendre leur fusion et viser la 1.2.0. Un champ neutre reste hors de l'empreinte (`physics_hash`).

## Copie `travail/rotation`
Deux fiches modifiées, non enregistrées. **Ne pas les reprendre** :
- `config/calage/tii-racing.toml` : mêmes valeurs que `main`, avec un commentaire moins exact ;
- `config/drones/5inch-6s.toml` : révision 4 avec λ, kh et kM des vols TII, **rejetée** par l'étude de calage. L'ancien emplacement n'est plus celui du jeu.

La copie reste intacte. Le travail part d'une branche neuve depuis `main`.

---

## Lot 1 : protocole et outils, sans toucher à la physique
### Tâche 1 : protocole
- [x] Copie `travail/realisme`, branche `realisme-rotations`.
- [x] Étude créée avec les pistes, seuils, formules et données de ce plan. Enregistrée seule, avant toute mesure.
- [x] Dossier de liens vers les 24 vols de calage. `ls "$CALAGE"/mocap_* | wc -l` : attendu **24**, sans aucun vol 03, 04, 09, 10, 15 ou 16.
- [x] Point zéro : `drone-compare "$CALAGE" config/calage/tii-racing.toml --set duty=0.029 --weights 1,1,3,.4,.4,.2 --fit cg,delay,load`. Attendu : axe 8,5 %, roulis 84 %, tangage 100 %. Sinon, s'arrêter et trouver pourquoi.

### Tâche 2 : la méthode sépare-t-elle des causes connues ?
Vols fabriqués avec les trajectoires réelles et **une** cause injectée : gêne, moment d'hélice, moment de châssis, sens de rotation, inertie fausse de 40 %. Commandes notées à 100 Hz et bruit, comme en vrai. Script `essais/rotation/separer.py`.
- [x] `separer.py fabriques` : tableau cause injectée contre cause trouvée. Réussite pour une cause : 5 essais sur 6.
- [x] Vol fabriqué sans cause ajoutée : rien n'est trouvé.
- [x] Deux causes confondues sont écrites « non séparables par les vols » : seule la soufflerie peut alors trancher. Résultat attendu pour hélice et châssis.
- [x] Inertie : la méthode de `hf.py` retrouve l'inertie injectée à 10 % près. Sinon, elle ne sert plus.

**Fusion du lot 1** : `scripts/verifier.sh complet`, relecture. Aucun effet sur le jeu.

## Lot 2 : soufflerie, la mesure qui sépare
### Tâche 3 : données A et B
- [x] Rapport NASA : licence, tableaux ou courbes disponibles, tangage de l'hélice seule. Une courbe relevée à la main porte son erreur de lecture.
- [x] Jeu S1 : licence et accès. Refus maintenu : l'écrire, demander aux auteurs (accord de l'utilisateur avant tout envoi), continuer avec A.
- [x] Repères et points de mesure écrits avant calcul : un moment pris hors du moyeu contient la traînée fois la hauteur.

### Tâche 4 : part de chaque cause
`essais/rotation/soufflerie.py`, pour chaque drone, vitesse et inclinaison : `gêne = complet − somme des hélices seules − châssis`, au même centre et au même régime.
- [x] `soufflerie.py --essai` : cas fabriqué, parts retrouvées à 1 % près ; un signe inversé fait échouer.
- [x] Parts publiées avec leur incertitude, sur deux drones au moins. Verdict selon le tableau des pistes.
- [ ] Jeu B : `cM(J, μ)`, `cR(J, μ)` et `λ·D/kf` par hélice, avec l'effet du régime. **Bloqué** : jeu inaccessible ; mêmes valeurs tirées des trois hélices de A.
- [x] Si le tangage de l'hélice seule manque dans A **et** B : pistes 1 et 2 « non tranchées ». Passer à la tâche 7.

**Fusion du lot 2** : étude et scripts seulement.

## Lot 3 : vérification sur les vols de calage
### Tâche 5 : signatures prévues d'avance
Prédictions chiffrées d'après le lot 2, enregistrées avant de lancer.
- [x] **Direction** : une gêne change entre vol droit et diagonale, un moment d'hélice non. Montages 2 et 3 seulement, les autres n'ont pas assez de diagonale.
- [x] **Force axiale** : une gêne enlève aussi de la poussée. L'écart sur l'axe doit suivre le moment manquant ; sinon, elle n'est pas la cause.
- [x] **Sens** : `s·kR` ajusté sur le montage 2, testé sur le 3, puis l'inverse. Le montage 3 peut être un autre drone : un échec ne réfute que cette loi.
- [x] **Inertie** : 3 à 15 Hz, comparée au calcul par les pièces. Lacet : seul le rapport couple/inertie est visible ; il reste « supposé ».

### Tâche 6 : essai de la correction, dans `drone-compare` seulement
**Sans objet (28/12/2026)** : aucune cause confirmée aux tâches 4 et 5, donc aucune loi admise. Lot 5 non ouvert.
- [ ] Au plus **deux** lois, issues des causes confirmées, forme prise en soufflerie. Deux paramètres libres au plus par loi.
- [ ] Essais dans `tests/round_trip.rs` : `trial_wake_loss_is_neutral_at_zero`, `trial_spin_moment_changes_sign_with_the_propellers`, `the_fit_finds_an_injected_wake_loss`.
- [ ] `loro.sh libre …` et `loro.sh hf …`, puis `regle.py` : les quatre points de la règle, tous écrits.
- [x] Règle ratée : loi rejetée, étude fusionnée, **pas de lot 5**. C'est un résultat valable.

## Lot 4 : traînée, indépendant des lots 3 et 5
Rapport `λ·D/kf` aujourd'hui : 5,0 pour le 5 pouces, 3,4 pour le drone de référence, 2,9 à 3,5 sur les vols D. L'écart entre fiches est de 28 % sur λ, mais de **48 %** à taille d'hélice et poussée égales.

À 4 m/s, inclinaison publiée ou calculée : 2,4° (Wetz), 6,0° (référence), 9,1° (5 pouces), 12,5 ou 8,9° selon l'axe (Faessler). Drones différents : **désaccord non tranché**.

### Tâche 7 : trancher par des forces mesurées
- [x] Relire Wetz et Faessler : masse, hélice, régime, méthode. Tout ramener à `λ·D/kf`, châssis à part. Une donnée absente rend la source inutilisable : ne pas la deviner.
- [x] A et B : `λ·D/kf` par hélice ; effet du régime, de J et du pas.
- [x] **Règle** : candidat = médiane des sources utilisables (A, B, C, D). Retenu si trois sources au moins tiennent à 25 % de cette médiane [supposé]. Sinon, « non tranché » et λ ne change pas.
- [ ] **Sans objet, aucun candidat.** Candidat retenu : jugé **avec** kM par la règle d'adoption. λ seul avait dégradé le tangage de 120 à 131 %.
- [ ] **Sans objet, aucun candidat.** Prédiction contrôlée ensuite : `drone-headless vent --drone <physics.toml>` à 4, 6 et 8 m/s, toutes les sources affichées. Aucun réglage pour s'en approcher.

**Obstacle connu** : avec λ = 4,06·10⁻⁵, l'essai `agrees_with_an_independent_calculation` échoue (0,141 rad/s pour une limite de 0,08). La limite ne bouge pas. Il faut d'abord un calcul de rotation plus précis au même pas : version **majeure**, coût mesuré, lot à part.

## Lot 5 : correction dans la physique, seulement si la tâche 6 réussit
### Tâche 8 : terme et fiches
Après fusion de la météo et des dégâts. Fichiers : `drone-power/src/rotor.rs`, `drone-core/src/step.rs`, `drone-params`, fiche de référence.
- [ ] Essais vus en échec d'abord : `new_term_is_neutral_by_default`, `new_term_never_creates_energy`, `reversed_propellers_mirror_the_flight`, `rotor_stopped_has_no_moment`.
- [ ] `a_flight_without_contact_never_changes`, `a_fall_never_changes` et l'essai au bit près de la météo : verts **sans** recopier de valeur.
- [ ] Journal enregistré avant le changement : rejoué au bit près. Empreintes des fiches sans le terme : inchangées.
- [ ] `PHYSICS_VERSION` mineure ; coût d'un pas dans le budget (`scripts/verifier.sh mesures`).
- [ ] Fiche `reference-5inch-6s` : nouvelle valeur, `drone_rev` augmentée, provenance écrite. Vol avec Betaflight : stationnaire, six rotations, rejeu.
- [ ] `5inch-6s` et `whoop-65-1s` : aucune valeur transposée sans preuve propre. Ils restent « non calés ».

### Tâche 9 : lecture finale du contrôle, une fois
Sur la branche du lot 5, **avant** sa fusion.
- [ ] Commit, fiche et commande enregistrés dans l'étude, puis la commande de la tâche 1 sur le dossier complet, avec tous les réglages figés par `--set`, sans `--fit`, et `--control`.
- [ ] Les 12 vols et tous les régimes publiés, bons ou mauvais ; lecture ajoutée au compte des lectures.
- [ ] Critère raté : pas de second essai sur ces vols. La fiche de référence reprend ses anciennes valeurs avant la fusion ; le terme, inutile, est retiré.

## Lot 6 : vols neufs, en tâche de fond
### Tâche 10
- [ ] Chercher : capture de mouvement, régime ou commandes moteur, plus de 10 m/s, licence claire. Lire les listes et les en-têtes seulement. Tableau des jeux retenus et refusés, avec la raison.
- [ ] Blackbird et NeuroBEM : réessayer les serveurs, chercher une licence. Message aux auteurs préparé, envoyé **seulement par l'utilisateur ou avec son accord**.
- [ ] Jeu trouvé : séparation réglage et contrôle écrite avant d'ouvrir les mesures, puis lecteur pour `drone-compare`.

## Ce qui reste « non calé », même en cas de réussite
- **Le drone de référence** : un seul drone, une salle, contrôle déjà lu. « Calé en rotation » demande des vols neufs d'une autre séance.
- **Le 5 pouces et le Tiny Whoop** : comparés à aucun vol.
- **Le lacet** : inertie supposée, montage 3 inexpliqué (165 % d'erreur).
- **Vitesse de pointe, batterie, poussée à grande avance** : 151 km/h au lieu de 179 ; résistance non tranchée.
- **Chocs** : châssis rigide, frottement 0,5 et rebond 0,3. Aucune donnée ici ; à traiter dans un autre plan.
- **Descente dans son propre air** (propwash) : non modélisée.

## Points à surveiller
1. Une loi souple qui absorbe tout : deux paramètres au plus, un montage toujours dehors.
2. Une inertie qui masque l'erreur : toujours les deux inerties.
3. Des régimes moteur calculés, pas mesurés : une erreur de régime ressemble à une gêne.
4. Un exécutable périmé, erreur déjà commise : vérifier la première ligne « Code : » de chaque sortie.

## Ordre et décisions
Ordre : lot 1, lot 2, puis lots 3 et 4 en parallèle, enfin lot 5. Le lot 6 tourne en fond.

**Décisions de l'utilisateur**
1. Écrire aux auteurs de NeuroBEM, de Blackbird et du jeu S1 pour leur licence.
2. NeuroBEM sans réponse : le garder en mesure locale, ou l'abandonner.
3. Si λ est retenu : accepter une version majeure, qui rend les anciens records non comparables.
