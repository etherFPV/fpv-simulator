# Suite du réalisme : quelles données pour kM et la rotation ?

28/12/2026. Lecture et recherche seulement. **Statut : proposé, à approuver.**
Avant : `2026-12-28-realisme-boucle-fermee.md`. Les vols TII ont donné tout ce qu'ils pouvaient : commandes à 100 Hz, aucun régime mesuré.

**Question** : quelles données publiées, sous quelle licence, trancheraient sur kM (moment qui cabre le drone selon sa vitesse) et sur la réponse en rotation ?

## Réponse
- **Réponse en rotation : rien d'utile à faire maintenant.** Aucune source trouvée ne réunit 400 Hz, régimes par moteur, vitesse vraie, vol rapide et licence claire.
- **kM : une seule suite utile, le jeu S1 de Gill et D'Andrea.** Son site refuse les programmes ; une personne peut l'ouvrir dans son navigateur. Sans ce fichier, rien à faire non plus.

## Cinq sources comparées
| Source | Cadence | Par moteur | Vitesse vraie et plage | Licence | kM ? | Rotation ? |
|---|---|---|---|---|---|---|
| **1. Gill et D'Andrea**, [Drones 2019](https://doi.org/10.3390/drones3040077), jeu S1 : 19 hélices de 6 à 12 pouces, soufflerie | Mesures stables | Une hélice, régime de 150 à 600 rad/s | Soufflerie, 0 à 18 m/s, −10 à 90° | Article CC BY 4.0 [Vérifié] ; fichier S1 à lire à l'ouverture | **Oui, hélice seule** | Non |
| **2. NASA**, [essai](https://ntrs.nasa.gov/citations/20210014010) et [formules](https://ntrs.nasa.gov/citations/20210024634) : 16 pouces, 3 pales repliables | Mesures stables | Une hélice, 1 500 à 6 000 tr/min | Soufflerie, 0 à 21,6 m/s, 0 à 180° | « Public use permitted » [Vérifié] | En partie : une seule taille, pales qui battent | Non |
| **3. AI-IO**, [Shanghai, 2026](https://github.com/SJTU-ViSYS-team/AI-IO) : 3,5 pouces, 44 min | **99 Hz** au plus [Vérifié dans les 22 index] | **Régimes mesurés** ; pas de commande moteur | Capture, 14 m/s | MIT sur le dépôt qui publie les données ; rien de propre aux données | **Non : hélices carénées** | Non |
| **4. NeuroBEM**, [Zurich](https://rpg.ifi.uzh.ch/neuro_bem/Readme.html) | 400 Hz | Régimes mesurés | Capture, vols rapides | **Aucune trouvée** ; site muet le 28/12 | Techniquement oui | Techniquement la meilleure |
| **5. Tarot XS690**, [2026](https://doi.org/10.21227/vq24-cz98) : 2,93 kg, 14 pouces, vols d'identification | Non dite | Non dit | Pas de capture citée, 7,8 m/s | CC BY 4.0 [Vérifié] | Non | Oui, mais pour ce drone-là |

Écartées : Blackbird (190 Hz, 7 m/s, licence des données floue), banc nano-drone (45 g, 100 Hz, 3 m/s, sans licence), Delft « hélices abîmées » (CC BY 4.0, cercles et stationnaire, châssis caréné). TII et le rapport NASA de 2018 ont déjà servi.

## Ce que chacune trancherait, et à quel prix
Seuils **supposés**. Coût : travail de l'agent, sauf mention.

| Source | Question tranchée | Seuil | Coût |
|---|---|---|---|
| 1. S1 | Le moment d'une hélice seule baisse-t-il quand l'air la traverse ? Notre kM/kf de 2,8 est-il plausible ? | Voir plus bas | Un téléchargement par l'utilisateur, puis une petite étude |
| 2. NASA | Même question, sur une hélice | **Aucun honnête** : les formules ont été lues avant d'en fixer un | Fait, voir ci-dessous |
| 3. AI-IO | Rien pour nos drones ouverts. Pourrait servir au petit drone caréné du jeu | À fixer si ce sujet s'ouvre | Archive de 363 Mo |
| 4. NeuroBEM | kM et rotation d'un autre drone, **en local** | Inutile : aucun chiffre publiable, donc aucune correction justifiable dans le dépôt | Une étude complète, sans effet |
| 5. Tarot | La méthode retrouve-t-elle une inertie connue ? | Inertie à 10 % près | Une étude ; n'apprend rien sur nos fiches |

**Indice de la NASA, sans verdict** [Calculé à partir de la formule publiée, 0 à 60°, Reynolds de 100 000] : le moment baisse à peu près en ligne droite et s'annulerait vers une avance axiale de 0,9 ; kM/kf vaut environ 0,7 au départ. Le rapport de 2018 donnait 1,5 à 2,0 pour trois hélices. Les quatre sont **sous les 2,8 de notre fiche**, constante. C'est le même sens que l'indice des vols TII. Mais ces hélices sont 2 à 3 fois plus grandes que les nôtres, et une hélice seule n'est pas un drone : l'assemblage ajoute 34 à 42 % du moment.

## Suite recommandée : S1, seulement si l'utilisateur veut bien le télécharger
1. L'utilisateur ouvre la page de l'article et enregistre le fichier « Supplementary Dataset S1 ». Facultatif ; aucune mesure ne lui est demandée, aucun message n'est envoyé aux auteurs.
2. Lire la licence du fichier. Si elle interdit l'usage ou manque, s'arrêter et l'écrire.
3. Lire les colonnes et les incertitudes, **pas les résultats**, puis enregistrer le protocole. Hélices gardées : 8 pouces au plus ; s'il y en a moins de quatre, les 19.
4. Mesurer une seule fois :

| Question | Oui | Non |
|---|---|---|
| Le moment baisse avec l'avance axiale (de J = 0,1 à 0,4) | Baisse de plus de 20 %, incertitude comprise, sur 3 hélices sur 4 | Constant à 20 % près sur 3 hélices sur 4 |
| kM/kf de 2,8 plausible pour une hélice seule | Entre la plus faible et la plus forte des hélices gardées | En dehors |

Entre les deux, ou plage de J non couverte : **non tranché**.

**Portée** : même un « oui » net ne suffit pas à changer kM dans le jeu. Il donnerait une forme publiée pour l'hélice seule ; la part de l'assemblage resterait « supposée », et aucun vol libre de droits ne la contrôlerait. Le drone reste « non calé » dans tous les cas.

## Quand rouvrir la rotation
Dès qu'un jeu publié réunit : gyro **et** régimes ou commandes par moteur à 400 Hz au moins, vitesse par capture ou GPS précis, 15 m/s au moins, hélices ouvertes de 4 à 7 pouces, réglages du contrôleur joints, licence claire. Une licence ajoutée à NeuroBEM y suffirait presque. D'ici là, le temps est mieux employé ailleurs dans le jeu.

## Accès
- **Refus respectés** : MDPI (S1) et HAL (Leng et autres, même sujet) refusent les programmes ; aucun contournement. Le dépôt de l'ETH n'a pas répondu ; son catalogue n'annonce que l'article, sans les données.
- Cadences d'AI-IO : nombre de messages divisé par la durée, dans les `metadata.yaml`. Empreinte SHA-256 de l'archive : `499f7d6946914fd01a3f2da9f051d91a81c2f9655cea558a40cfb2dab169845d`.
- Formules NASA : empreinte `d868994f076d8a9bdfcc4831697b1d30cff9c4bf1fc2d28828d1e75560873c17`, tableaux 4 et 5.
- Plages du jeu S1 : reprises du plan `2026-12-27-realisme-rotations.md`, non revérifiées ici.
