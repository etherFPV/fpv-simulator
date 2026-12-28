# Plan : serveur MCP de l'atelier, et trois défauts

Conception : `docs/superpowers/specs/2026-12-27-atelier-de-drones-design.md`, section 10 (approuvée ; décision 10). Suite de `2026-12-27-atelier-etapes-1-a-5.md`.

## A. Serveur `drone-hangar mcp`
- [x] **A1, crate `mcp-stdio`** : le serveur de `drone-map`, sorti tel quel de `map-cli` pour servir aux deux. Entrée et sortie standard, aucun port. Un programme par appel, tué à l'annulation, au délai ou avec le serveur ; 1 Mio par demande, 16 Mio par réponse, mémoire bornée, 4 appels en cours et 32 en attente ; journal des appels sans suivre un lien. Les essais de `drone-map` ne changent pas : ils prouvent que rien n'a bougé. Preuve [Vérifié] : l'arrêt à la mort du serveur retiré de `mcp-stdio`, `no_work_outlives_a_killed_server` échoue ; la limite de mémoire retirée, `time_and_memory_are_bounded` et `a_batch_stopped_by_a_limit_writes_nothing` échouent. `map-cli/tests/mcp.rs` n'a pas une ligne changée.
- [x] **A2, sept outils** de la conception :

| Outil | Précision |
|---|---|
| `drone_catalog` | `parts`, `models`, `drones`, par pages. `fits` : un emplacement d'un drone, chaque pièce est essayée à blanc et dit ce qui la refuserait |
| `drone_create` | depuis un modèle, ou copie d'une révision |
| `drone_get` | `report`, `sheet`, `provenance`, `history`, `diff` |
| `drone_edit` | pièces, position, rotation ; toutes ou aucune ; `dry_run` |
| `drone_compare` | deux montages, mêmes écarts que `drone-hangar compare` |
| `drone_validate` | vol automatique de la dernière révision ; `passed` et mesures du vol |
| `drone_publish` | n'écrit rien : rend la commande `drone-hangar publish` à donner à l'utilisateur |

- [x] **A3, `drone-hangar publish ID VERSION --base-rev N`** : copie les fichiers produits dans `published/<id>/<version>`, seulement si cette révision a réussi son vol. Une version ne change jamais.

Règles : un champ inconnu est refusé ; ni chemin, ni URL, ni commande dans les arguments ; les textes d'auteurs sont sous `free_text` ; refus avec `code`, `path`, `message`, `fix`, `retryable`. Le programme de vol se donne au lancement du serveur (`--headless`), jamais par un outil. Déroulé du vol : 16 Kio de fin par partie [Supposé], avec une ligne s'il est coupé. Serveur lancé hors du dépôt : `drone_validate` répond `WRONG_FOLDER`. Un seul vol automatique à la fois par dossier de travail : il prend deux simulations en temps réel. Les fiches de pièces ne se modifient pas.

Essais, sans agent réel : noms et champs figés ; parcours entier dans les deux versions du protocole ; lot refusé ou à blanc, rien d'écrit ; chemins piégés ; dossier remplacé par un lien ; textes hostiles ; deux serveurs sur la même révision ; annulation, délai, serveur tué : aucun vol ne reste.

## B. Trois défauts
- [x] **B1, processus laissés** : `drone-hangar` tué laissait voler ses deux simulations. Après l'isolation, qui efface ce réglage, `setpriv --pdeathsig KILL` tue le vol avec son parent ; un parent déjà mort est vu au départ. Betaflight suit déjà `drone-headless`. `isoler.sh` ne change pas : ses autres usages non plus.
- [x] **B2, courant avec une charge décentrée** : le calcul supposait quatre moteurs à fond. En vol, Betaflight garde le drone droit et ralentit les moteurs du côté léger. Nouveau calcul, seulement pour ce que le vol compare : couples de roulis, tangage et lacet nuls, moteur le plus chargé à fond. Le courant maximal et les contrôles de l'ESC et de la batterie gardent quatre moteurs à fond : c'est le pire cas.
- [x] **B3, traînée × 20 non vue** : vitesse de montée après 1 s de plein gaz, comparée au calcul.

Tolérance de B3, fixée le 28/12/2026 avant tout calcul et tout vol, par raisonnement seul [Supposé] : **15 %**. Le calcul ignore la mise en régime (50 ms perdues sur 1 s, 5 %), la chute lente de la batterie (2 à 3 % de tension, 3 % de vitesse) et l'inclinaison (3 % au plus). Traînée × 20 : la vitesse limite d'un 5 pouces tombe vers 14 m/s, au lieu de plus de 30. Les quatre autres tolérances ne changent pas.

Restent non vus : `kh` × 5 et les gains trop forts.
- [x] Vols réels : drone sain, traînée × 20, poussée × 0,6, résistance × 4, une seule série.

Résultats [Mesuré, 28/12/2026, machine chargée, un vol par drone] : écart au calcul, à batterie pleine. En gras, refusé.

| Drone | Commande (10 %) | Régime (8 %) | Courant (20 %) | Tension (4 %) | Montée (15 %) |
|---|---|---|---|---|---|
| sain, par `drone_validate` | +0,2 % | −1,0 % | −5,7 % | −2,6 % | −8,2 % |
| traînée × 20 | +0,2 % | −1,0 % | −6,0 % | −2,4 % | **−65,1 %** |
| poussée × 0,6 | **+33,9 %** | −2,7 % | −7,0 % | **−4,0 %** | **−40,9 %** |
| résistance × 4 | **+45,1 %** | **−32,3 %** | **−49,2 %** | **+5,2 %** | **−52,8 %** |

- Courant du drone sain : −14,1 % avant B2. La tension s'écarte un peu plus : −0,9 % avant.
- La traînée × 20 n'est vue que par la montée.
- `drone-hangar` tué net pendant un vrai vol : aucun `drone-headless` ni Betaflight ne reste.
- L'essai de B3 contre le noyau a trouvé une erreur du calcul avant les vols : au-delà de 15 m/s, la recherche du régime décrochait. Corrigé dans le calcul, tolérance inchangée.

## C. Après relecture
- [x] **C1, drone sain mais lourd refusé** : à 1,45 kg, tension −6,1 % (4 permis) et montée −17,7 % (15 permis). Cause [Vérifié] : la batterie s'use avant la mesure (il reste 77 % de charge à 1,45 kg), alors que le calcul la supposait pleine. Dans le noyau, à 87 % de charge et 1,45 kg : calculée pleine, tension −2,8 % et montée −8,3 % ; à la vraie charge, −0,1 % et −3,2 %. Le rapport donne maintenant le calcul à 100, 80, 50 et 20 % de charge (`at_charge`) : chute lente du stationnaire comprise, régime, courant et tension après 0,2 s en montant. Le vol lit la ligne de la charge qu'il lui reste. Hors du calcul, refusé. Tolérances inchangées. Le vol ne vérifie donc plus combien de courant a été pris avant, seulement ce qu'il mesure à cette charge.
- [x] Essais : 0,7, 1,0 et 1,45 kg acceptés, traînée × 20 refusée, contre le noyau puis en vol réel.
- [x] **C2, verrous** : `vol.lock` et `built.lock` s'ouvrent sans suivre un lien ni vider le fichier ; un lien donne `UNSAFE_FOLDER`.
- [x] **C3, départ de la mesure, batterie faible** : à 1,0 kg, un drone sain ratait « Stationnaire de 5 s » (0,33 m pour 0,30, quatre vols sur quatre). Cause [Mesuré] : la mesure commençait dès l'entrée dans les 0,3 m, pendant que l'arrivée finissait d'osciller en hauteur ; ensuite l'écart reste sous 0,09 m. La mesure attend maintenant 3 s, comme batterie pleine. Durée de 5 s et seuil de 0,3 m inchangés.

Vols réels [Mesuré, 28/12/2026], écart au calcul à la charge du moment. En gras, refusé.

| Drone | Charge | Commande (10 %) | Régime (8 %) | Courant (20 %) | Tension (4 %) | Montée (15 %) | Tenue à 25 % (0,3 m) |
|---|---|---|---|---|---|---|---|
| sain, 0,7 kg | 91 % | −0,1 % | −1,8 % | +2,8 % | −0,6 % | −3,4 % | 0,06 m |
| sain, 1,0 kg | 86 % | −0,2 % | −1,3 % | +1,7 % | −0,4 % | −4,5 % | 0,08 m |
| sain, 1,45 kg | 77 % | +0,2 % | −0,8 % | +0,8 % | −0,2 % | −5,2 % | 0,07 m |
| traînée × 20, 0,7 kg | 92 % | −0,1 % | −2,0 % | +4,4 % | −0,9 % | **−62,7 %** | |
| traînée × 20, 1,0 kg | 87 % | −0,2 % | −1,3 % | +2,3 % | −0,5 % | **−54,7 %** | |
| traînée × 20, 1,45 kg | 77 % | −0,1 % | −0,8 % | +1,2 % | −0,3 % | **−41,0 %** | |
| poussée × 0,6, 1,0 kg | 74 % | **+36,2 %** | −2,0 % | +1,2 % | −1,1 % | **−45,9 %** | |
| résistance × 4, 1,0 kg | 81 % | **+50,6 %** | **−31,3 %** | **−45,1 %** | **+8,4 %** | **−58,0 %** | |
| résistance × 6, 1,45 kg | | | | | | | **4,95 m** |

## D. Après la deuxième relecture
Lire la charge du moment (C1) cachait des erreurs : capacité moitié acceptée, un moteur à −15 % accepté, poussée −15 % acceptée de justesse (montée −14,1 % pour 15).

Nouvelle mesure, juste avant le plein gaz : stationnaire à 5 m, 5 s d'attente (deux constantes de la chute lente), au moins 5 % de la capacité déjà pris (60 s d'attente au plus), puis 3 s de moyennes. La charge se lit avec la capacité du rapport, plus avec celle de la fiche qui vole.

Seuils écrits le 28/12/2026 **avant tout vol**, par raisonnement seul [Supposé] :

| Contrôle | Seuil | Raison |
|---|---|---|
| Consommation : mAh pris pendant les 3 s, comparés au courant calculé | 10 % | En stationnaire établi, le calcul suit le noyau à 0,5 % ; Betaflight corrige sans cesse, un peu. Une poussée −15 % demande un régime +8,5 % et une puissance d'environ +25 % |
| Capacité : mAh pris depuis le départ, divisés par la charge perdue que donne la tension, comparés à la fiche | 15 % | À 5 % de charge perdue, 0,1 % d'erreur de tension fait environ 9 % d'erreur de capacité ; elle diminue ensuite. Capacité × 0,75 : −25 % |
| Régime de chaque moteur | 4 % | Poussée −15 % d'un moteur : +6 % sur le sien, ±2 % sur les autres, une fois le lacet rééquilibré. Drone sain : calcul exact à 0,5 % |
| Commande de chaque moteur | 8 % | Un KV −15 % ne change pas le régime, mais demande environ +15 % de commande |

Le calcul de chaque moteur tient compte du centre de gravité déclaré : un drone décalé a quatre régimes attendus différents.

- [x] **D1** : consommation et capacité. Capacité × 0,5 et × 0,75 refusées.
- [x] **D2** : quatre moteurs. −15 % sur un seul refusé ; drone sain au centre de gravité décalé accepté.
- [x] **D3** : poussée −15 %, seuil de montée inchangé : vue ou non par D1 et D2.
- [x] **D4** : un tube nommé `built.lock` ou `vol.lock` est refusé tout de suite.
- [x] Vols réels : sains à 0,7, 1,0 et 1,45 kg, sain décalé, et les drones faux.

Vols réels [Mesuré, 28/12/2026], seuils inchangés depuis leur écriture. En gras, refusé.

| Drone | Consommation (10 %) | Capacité (15 %) | Régime d'un moteur (4 %) | Commande d'un moteur (8 %) | Tension (4 %) | Montée (15 %) |
|---|---|---|---|---|---|---|
| sain, 0,7 kg | −0,2 % | +0,1 % | −0,1 % | −0,2 % | −0,6 % | −3,3 % |
| sain, 1,0 kg | −0,2 % | +0,1 % | −0,1 % | −0,2 % | −0,4 % | −4,2 % |
| sain, 1,45 kg | +0,1 % | 0,0 % | +0,1 % | +0,1 % | −0,3 % | −4,4 % |
| sain, 0,8 kg, charge en avant et à gauche | −0,1 % | 0,0 % | −0,1 % | −0,2 % | −0,5 % | −3,2 % |
| capacité × 0,75, 0,7 / 1,0 / 1,45 kg | +0,6 à +2,0 % | **−24,9 à −25,0 %** | ±0,1 % | +0,8 à +1,9 % | −1,4 à −1,9 % | −4,5 à −7,8 % |
| capacité × 0,5, 0,7 / 1,45 kg | +2,2 / +5,8 % | **−50,0 %** | −0,1 / +0,2 % | +2,4 / +5,8 % | −2,9 / **−5,0 %** | −6,5 / −13,9 % |
| poussée × 0,85, 0,7 / 1,0 / 1,45 kg | **+22,5 à +27,4 %** | −8,6 à −12,0 % | **+8,5 à +8,7 %** | **+9,4 à +10,8 %** | −0,6 à −0,8 % | −14,1 / **−18,3** / **−22,9 %** |
| un moteur, poussée × 0,85, trois masses et décalé | +3,6 à +6,6 % | −1,7 à −3,7 % | **+6,1 à +6,2 %** | +6,6 à +7,3 % | −1,6 à +1,3 % | −2,5 à −14,5 % |
| un moteur, KV × 0,85, 0,7 / 1,45 kg | 0,0 / −0,5 % | 0,0 / +0,4 % | ±0,1 % | **+13,2 / +12,2 %** | +2,1 / +2,8 % | −10,3 / −13,7 % |
| traînée × 20, 0,7 / 1,45 kg | −0,1 / 0,0 % | +0,1 % | 0,0 / +0,1 % | ±0,1 % | −0,9 / −0,3 % | **−62,7 / −40,7 %** |

- **D3** : la poussée −15 % est vue par la consommation et par les régimes, même quand la montée passe à −14,1 %.
- Un moteur faible n'est vu que par le stationnaire : à 1,45 kg, la montée passe encore, à −14,5 %.
- Limite : un défaut d'un seul moteur est vu à partir d'environ −10 % de poussée ou −10 % de KV ; en dessous, il passe. Estimé par proportion, non volé.
- Limite : le stationnaire juge la consommation pendant 3 s, pas pendant les montées et rotations, que le calcul ne prévoit pas. Les mAh de tout le vol servent à la capacité.

## Vérifications
`scripts/verifier.sh`, puis `scripts/vols.sh` avec des programmes à jour. `verifier.sh complet` : par le coordinateur.
