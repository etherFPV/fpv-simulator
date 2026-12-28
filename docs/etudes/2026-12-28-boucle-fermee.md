# Réalisme en boucle fermée : le contrôleur réel dans la comparaison

Plan : `docs/superpowers/plans/2026-12-28-realisme-boucle-fermee.md`. Suite de `2026-12-27-separation-des-causes.md`.

## Protocole, écrit avant toute mesure
Vols : les 24 vols de **calage** TII (Bosello et al., 2024, CC BY 4.0). Les seuils sont ceux du plan. Ce qui suit précise seulement ce que le plan laissait ouvert.

### Voies publiées
Extraites pour ces 24 vols et aucun autre. Elles viennent de la même version 3.0.0 et de la même licence que les autres fichiers. Empreintes SHA-256 des 24 fichiers : `essais/boucle/voies.sha256`.

| Montage | Cadence | Trous de plus de 25 ms | Remarque |
|---|---|---|---|
| 0, autonome, petits circuits | 3,7 ms, irrégulière | 20, tous dans `07a` | Ordres de l'ordinateur ; délai jusqu'au contrôleur inconnu |
| 1, autonome, grand circuit | 6,3 ms | aucun | 26 à 34 % de lignes répétées ; roulis en butée à 2000 |
| 2, piloté, petits circuits | 10 ms | aucun | Interrupteurs conformes aux réglages publiés |
| 3, piloté, grand circuit | 10 ms | aucun | Interrupteur d'armement à 2000 : les réglages publiés n'arment que de 1300 à 1700 |

**Montage 3 : les réglages publiés ne sont donc pas ceux de ces vols.** La porte est mesurée quand même, sans rien changer aux réglages.

### Contrôleur
- Betaflight 4.3.1 officiel, compilé à part. Il refuse les paquets du jeu : 136 octets au lieu de 144, et les voies par MSP. L'outil `drone-loop` parle à une copie isolée ; rien de Betaflight n'est copié ici.
- Réglages : ceux du profil 0 publié, sans retouche ; rates : voir plus bas. Ralenti de 5,5 % (valeur par défaut), protocole de sortie analogique à la même échelle que DShot. Garde-fou de décollage coupé, car il n'a de sens qu'en boucle fermée. Lacet inversé au montage 3.
- Absents de SITL : filtre RPM, notch dynamique, compensation de tension. Cette dernière réduit la plage des moteurs de 15 % au plus, batterie pleine.
- **SITL avance au pas à pas.** D'origine, son horloge suit le temps réel : le même vol fabriqué était alors retrouvé à 35 % près seulement, selon la charge de la machine. Dans la copie isolée, le fichier de plateforme du simulateur est changé : le temps n'avance qu'avec nos mesures, et les voies arrivent dans le même paquet. Le contrôleur n'est pas touché. Deux passages donnent des fichiers identiques.

- **Étude non reproductible sans ce correctif.** Trois changements, dans un fichier commun et le fichier de plateforme du simulateur : les deux plantages ci-dessous, et l'horloge au pas à pas ci-dessus. Ils sont décrits en mots seulement : Betaflight est en GPL-3.0, aucun extrait n'entre dans ce dépôt.
- **SITL 4.3.1 plante tel que publié.** Deux lignes sont changées dans la copie isolée, sans effet sur la commande des moteurs : au démarrage, il règle une tâche avant de l'avoir créée ; et si deux trames de voies arrivent à moins de 1 ms, il divise par zéro. Une carte ARM rend alors 0 sans s'arrêter : la copie fait pareil. Ce résultat ne sert qu'à un mode anti-gravité inactif ici.

### Quel profil de rates ? Lu dans les voies, avant de mesurer la porte
Rapport entre rotation mesurée et voie, sous 1,5 Hz, ramené à fond de manche (`essais/boucle/echelle_voies.py`) :

| Montage | Roulis, tangage, °/s | Lacet, °/s | Profil publié qui correspond |
|---|---|---|---|
| 0 | 463 à 481 | 446 à 483 | **1** (462 attendus) |
| 1 | 1002 à 1038 | 526 | Aucun |
| 2 | 149 à 191 | 187 à 256 | **0** (160 près du centre, plus loin du centre) |
| 3 | 326 à 461, et 750 à 801 en pointe | 240 à 251 | Aucun : 0 plafonne à 533, 1 à 462 |

Le ralenti de 0,056 noté dans les vols confirme les 5,5 % supposés.

**Précision du protocole, ajoutée avant toute mesure de porte** : le montage 2 est jugé avec le profil 0, le montage 0 avec le profil 1. Le profil 1 est aussi mesuré au montage 2 et montré. Les montages 1 et 3 gardent le profil 1, actif dans les réglages publiés, tout en sachant qu'il n'est pas le leur. Aucun autre réglage ne change.

### Porte
- Gyro noté à 500 Hz, donné à 1 kHz par une courbe du troisième degré ; voies données à leur date, espacées de 3 ms au moins.
- **Retard** : décalage de −60 à 60 ms qui rend l'erreur la plus petite. **Erreur** : ce qui reste une fois ce retard retiré, de 3 à 15 Hz, en vol. C'est le choix le plus favorable à l'ouverture, puisque le retard est jugé à part.
- Verdict sur la sortie **brute** de SITL. L'erreur sans recalage et le rapport d'amplitude sont montrés, sans effet sur le verdict.

### Avant/arrière et gauche/droite, sous 2 Hz
- Ordre donné : rotation mesurée, avec des rates élargies à 1022 °/s pour ne pas buter. Moyenne des quatre commandes ramenée à celle du vol.
- Erreur : écart efficace, rapporté à la valeur efficace réelle ; des commandes égales donnent 100 %. Biais : moyenne de l'écart dans chaque tranche.
- Centrage, masse et retard ajustés sur les autres vols du même montage, comme dans l'étude précédente.

## Essai préalable : le vol fabriqué
Vitesse, attitude et voies d'un vrai vol ; rotation et commandes de notre modèle, donc contrôleur connu. Notés comme les vrais (gyro à 500 Hz, commandes à 100 Hz), puis relus par la chaîne de la porte.

| Vol | Même contrôleur : roulis, tangage, lacet | Gain P changé de 30 % |
|---|---|---|
| 01a | 1, 0, 0 % | 31, 27, 20 % |
| 08p | 3, 2, 1 % | 43, 33, 20 % |

**Réussi** : 5 % au plus demandés, et un gain changé se voit. Obtenu avant tout vol réel, après trois corrections de l'instrument : horloge au pas à pas, dates des voies, courbe du gyro.

## Porte, première mesure : nulle, l'instrument était faux
Erreur médiane après recalage, 3 à 15 Hz. Aucun vol ne passe.

| Montage | Roulis | Tangage | Lacet |
|---|---|---|---|
| 0 | 111 %, −2 ms | 114 %, +5 ms | 81 %, +3 ms |
| 1 | 80 %, +6 ms | 90 %, +8 ms | 93 %, +5 ms |
| 2, rates 0 | 116 %, +7 ms | 111 %, +6 ms | 108 %, −28 ms |
| 2, rates 1 | 191 %, −58 ms | 201 %, −57 ms | 182 %, −28 ms |
| 3 | 89 %, +32 ms | 123 %, −59 ms | 126 %, −28 ms |

**Ces chiffres ne jugent pas le contrôleur.** SITL a au moins un moteur en butée 39 à 99 % du temps, contre 0 à 13 % en vrai. Sans retour, son intégrale additionne sans fin le moindre écart lent entre ordre et gyro : 1 °/s suffit à la remplir en une vingtaine de secondes. Le vol fabriqué, sans défaut de gyro, ne pouvait pas le montrer.

### Correction de l'instrument, écrite avant la seconde mesure
- Un biais lent du gyro ramène la moyenne des commandes de SITL vers celle du vol, comme le ferait la vraie boucle. Deux passe-bas à 0,5 Hz : à 3 Hz, il en reste moins de 4 %.
- **Seuils, réglages et vols ne changent pas.** La correction est gardée quel que soit le résultat.
- Essai préalable plus dur : le gyro du vol fabriqué reçoit une erreur de 1 °/s sur chaque axe. La première méthode doit échouer, la seconde retrouver la sortie à 5 % près, et le gain P changé de 30 % échouer encore.
- Une première correction, ôter l'écart entre ordre et gyro sous 0,5 Hz, a échoué à cet essai (58 à 107 % sur 01a) : Betaflight gèle son intégrale en manœuvre forte. Elle est abandonnée sans avoir servi sur un vrai vol. La force du rappel est choisie sur les vols fabriqués seulement.

| Vol fabriqué, gyro faussé de 1 °/s | Première méthode | Avec rappel | Avec rappel, gain P changé de 30 % |
|---|---|---|---|
| 01a : roulis, tangage, lacet | 72, 50, 64 % | **4, 3, 3 %** | 29, 28, 20 % |
| 08p | 60, 60, 85 % | **4, 3, 2 %** | 43, 33, 20 % |

**Essai réussi.** Les butées de SITL retombent au niveau du vol.

## Porte, seconde mesure : fermée partout
Erreur médiane après recalage, 3 à 15 Hz ; 100 % équivaut à prédire zéro. Il fallait 30 % et 5 ms.

| Montage | Vols réussis | Roulis | Tangage | Lacet, sans verdict | Porte |
|---|---|---|---|---|---|
| 0, autonome, petits circuits | 0 sur 8 | 116 %, −2 ms | 131 %, +4 ms | 104 % | **Fermée** |
| 1, autonome, grand circuit | 0 sur 4 | 85 %, +6 ms | 97 %, +8 ms | 73 % | **Fermée** |
| 2, piloté, petits circuits | 0 sur 8 | 172 %, +7 ms | 151 %, +1 ms | 197 % | **Fermée** |
| 3, piloté, grand circuit | 0 sur 4 | 90 %, +32 ms | 147 %, +22 ms | 180 % | **Fermée** |

Avec les commandes reconstruites à 500 Hz : 115 et 125 %, 84 et 99 %, 185 et 152 %, 88 et 144 %. Même verdict. Le meilleur axe d'un vol est à 74 %, plus du double du seuil. Quand l'erreur approche 100 %, le retard trouvé ne veut plus rien dire.

**Comparaison non honnête, contrôleur inconnu.** La tâche 3 n'est donc lancée pour aucun montage, et aucun gain n'a été cherché pour ouvrir la porte.

### Ce que l'on peut en dire
- **Correction d'une erreur de cette étude** : le profil 0 n'est pas celui du montage 2. L'ordre qu'il donne s'écarte du gyro de 30 à 35 % en roulis et en tangage, contre 4 à 5 % pour le profil 1 au montage 0 (`essais/boucle/profils.py`). Le seul montage aux rates connus est le **0**. Pour les autres, les rates publiés sont faux, et cela suffit à fermer la porte.
- **Montage 0** : malgré les bons rates, SITL s'agite 1,6 à 2,1 fois trop en roulis et en tangage sur les lemniscates, où il ne bute presque pas (1 à 9 % du temps). SITL avec ces gains ne reproduit donc pas ces commandes ; cela ne prouve pas que les gains publiés soient faux. **Cause inconnue.** Pistes non départagées : autres gains en vol, filtre RPM et notch absents, compensation de tension, gyro noté déjà filtré ou bruité.
- **Limite** : SITL bute encore 28 à 34 % du temps sur les ellipses du montage 0, 37 % au montage 1, 60 à 98 % aux montages 2 et 3. Le rappel ne compense pas des rates faux. Les chiffres de ces montages disent « pas le bon contrôleur », rien de plus.
- **Non retenu** : une régression semblait montrer que les journaux eux-mêmes empêchent d'atteindre 30 %. Elle laisse autant d'inexpliqué sur un vol fabriqué, donc elle ne prouve rien.

## Tâche 2, première mesure : aucun verdict
**L'essai préalable ne passe pas.** Le plan demandait de retrouver l'écart d'un vol fabriqué à 5 % près. L'erreur est de :

| Vol fabriqué | Avant/arrière | Gauche/droite | Moyenne avant/arrière, connue puis retrouvée |
|---|---|---|---|
| 01a, 6 s utiles | **15 %** | **9 %** | −0,058, puis −0,053 |
| 08p, 47 s utiles | **6 %** | 4 % | −0,047, puis −0,047 |

Les moteurs en butée n'expliquent pas ce reste : loin d'elles, 01a donne 19 et 12 %. La cause n'était pas connue à ce stade. **Aucun « bon » ni « mauvais » n'est donc prononcé**, même là où les seuils seraient tenus. Faute d'ordre : cet essai a été fait après la première lecture des vrais vols, alors qu'il devait la précéder. Rien n'a été réglé entre les deux.

Contrôle, gains P et I changés de 30 %, six vols : l'écart bouge de 0,3 à 3,6 %, donc il dépend peu du contrôleur. Exception : gauche/droite du montage 1, 11,3 %, au-delà des 10 % permis. Cette ligne passe derrière la porte, qui est fermée.

Erreur en % de l'écart réel ; 100 % équivaut à des commandes égales. Biais : modèle moins réel ; négatif, les moteurs arrière du modèle sont trop chargés.

| Montage | Avant/arrière | Sans kM | Biais 4 à 8 m/s | 8 à 12 | Plus de 12 | Gauche/droite | Sans kM |
|---|---|---|---|---|---|---|---|
| 0 | 41 % | 57 % | +0,008 | 8 s, trop court | **−0,034** | 46 % | 55 % |
| 1 | 34 % | 60 % | +0,022 | +0,003 | −0,010 | 125 %, derrière la porte | 198 % |
| 2 | 23 % | 24 % | +0,001 | 7 s, trop court | aucun vol | 22 % | 22 % |
| 3 | 43 % | 32 % | −0,002 | −0,001 | −0,016 | 57 % | 86 % |

Ce que ces chiffres suggèrent, sans le prouver :
- **L'attente va dans le bon sens.** Aux trois montages rapides, le biais glisse vers l'arrière quand la vitesse monte. Il ne dépasse 0,02 au-delà de 12 m/s qu'au montage 0, sur 10 s de vol.
- **L'indice vise surtout le terme kM** : sans lui, au-delà de 12 m/s, le biais du montage 0 passe de −0,034 à −0,005. Mais ceux des montages 1 et 3 passent de −0,010 à +0,039 et de −0,016 à +0,012 : le retirer ne suffit pas.
- **kM** rapproche du réel aux montages 0 et 1, ne change rien au 2, éloigne au 3 en avant/arrière. Il n'est ni confirmé ni réfuté.
- Le centrage est réajusté par montage : il peut absorber une partie du défaut moyen.
- Rapportée à la seule variation autour de la moyenne, l'erreur avant/arrière est de 53 à 97 % : le modèle rend mieux le niveau moyen que ses variations.

### D'où venait l'erreur du vol fabriqué
Cherché sur vols fabriqués seulement. Quatre causes :

| Cause | Preuve | Correction |
|---|---|---|
| L'essai refaisait le recalage en comparant le gyro fabriqué à la capture du vrai vol, qui ne tourne pas pareil : bascule fausse de 3,3° et horloge de 4 ms sur 01a | Recalage gardé : avant/arrière de 01a passe de 15 à 10 % | Recalage du vrai vol gardé (`--journal`). Ne touche que l'essai |
| Rotation imposée quand la capture décroche ou au sol : choc artificiel, étalé par le filtre | 96 % de l'erreur avant/arrière de 08p tient en 5 s ; sans elles, 1 % | Instants à moins de 0,5 s écartés |
| Betaflight suit l'ordre avec 10 ms de retard | Avec un journal à 1 kHz filtré, 01a passe de 6,4 et 6,0 % à 3,4 et 4,4 % | Ordre avancé de 10 ms |
| Commandes notées à 100 Hz sans filtre : les secousses rapides se replient sous 2 Hz | Journal à 1 kHz et filtre : 01a passe de 11 à 6 % | **Aucune** : les vrais journaux ont ce format |

### Seconde mesure : règle écrite avant de la lancer
- Corrections ci-dessus, rien d'autre. Seuils, centrages et vols inchangés. **Une seule mesure, gardée quel que soit le résultat.**
- Un vol fabriqué par montage, au format réel, avec le même générateur. **Un verdict n'est donné que là où ce vol est retrouvé à 5 % près.** Ailleurs, les chiffres sont montrés sans verdict.

| Montage, vol fabriqué | Avant/arrière | Gauche/droite | Verdict permis |
|---|---|---|---|
| 0, 01a | 8,9 % | 8,7 % | Non |
| 1, 13a | **2,3 %** | 9,3 % | Avant/arrière seulement |
| 2, 08p | **0,9 %** | **2,0 %** | Oui |
| 3, 13p | 5,1 % | 7,3 % | Non |

Le contrôle des gains P et I est refait sur les mêmes six vols.

#### Résultat : non tranché partout où un verdict est permis
| Montage | Avant/arrière | Sans kM | Biais 4 à 8 m/s | 8 à 12 | Plus de 12 | Gauche/droite | Sans kM | Verdict |
|---|---|---|---|---|---|---|---|---|
| 0 | 41 % | 58 % | +0,008 | 8 s | −0,034 | 46 % | 54 % | Aucun, essai raté |
| 1 | 34 % | 59 % | **+0,022** | +0,004 | −0,010 | 123 % | 194 % | Avant/arrière **non tranché** : biais au-delà de 0,02 à basse vitesse. Gauche/droite : aucun |
| 2 | 23 % | 23 % | +0,001 | 7 s | 0 s | 22 % | 23 % | **Non tranché** sur les deux axes : trop peu de vol au-delà de 8 m/s |
| 3 | 42 % | 32 % | −0,002 | −0,001 | −0,017 | 57 % | 86 % | Aucun, essai raté |

- Les chiffres changent de 3 points au plus par rapport à la première mesure : l'erreur du vol fabriqué ne faussait presque pas les vrais vols.
- Gains P et I changés de 30 % : 0,3 à 4,1 %, sauf gauche/droite du montage 1, 12,8 %, au-delà des 10 % permis.
- **Montage 2, de 4 à 8 m/s, 436 s** : les critères du « bon » y sont tenus (23 et 22 % d'erreur, biais de 0,001). C'est la seule tranche assez longue, donc pas un verdict.
- **Montage 1** : le glissement vers l'arrière avec la vitesse, de +0,022 à −0,010, y est bien plus grand que l'erreur de l'instrument. Sans kM, il disparaît, mais l'erreur totale monte à 59 %. Cela reste un indice, sur un seul montage dont l'essai passe.

Pas de troisième mesure.

## Tâche 4 : le retard du montage 2 n'est pas confirmé
Huit tours, un vol laissé dehors à chaque fois ; centrage et masse ajustés sur les sept autres. Valeurs du vol laissé dehors, de 3 à 15 Hz. Outil : `essais/boucle/retard.py`.

**Ordre des mesures.** Une première version de l'outil est enregistrée à 01:58, avant toute mesure. Il est réécrit à 02:16, puis lancé ; les résultats à 100 Hz sont complets à 02:32, et la version réécrite n'est enregistrée qu'à 02:42. L'historique ne prouve donc pas l'ordre ; seule la date locale du fichier, inchangé depuis 02:16, l'indique. Ce qui a changé entre 01:58 et 02:16 : l'outil lance lui-même le modèle, vol par vol, avec le centrage des autres vols, et l'inertie du rotor essayée va de 1 à 5 fois. La bande et les seuils sont les mêmes.

| | Commandes à 100 Hz | Reconstruites à 500 Hz | Demandé |
|---|---|---|---|
| Retard choisi | 3 ms, huit fois | 3 à 4 ms | Huit valeurs en 3 ms : **oui** |
| Erreur de roulis, sans puis avec | 63 à 73 %, puis 63 à 72 % | 57 à 65 %, puis 57 à 64 % | Baisse relative de 5 % : **non, 0 à 3 %** |
| Phase du roulis, sans puis avec | −9 à 0°, puis −2 à +6° | −12 à −2°, puis −4 à +7° | 10° : oui |
| Tangage et axe entiers | +1 point au plus | +2 points au plus | +2 au plus : oui |
| Vols réussis | **0 sur 8** | **0 sur 8** | 7 sur 8 |

Moteur plus lent (inertie du rotor de 1 à 5 fois celle de la fiche) : le choix est toujours 1, donc aucun ralentissement.

**Non tranché** selon la règle, donc aucun retard n'est retenu. Fait utile : sans retard ajouté, la phase du roulis est déjà juste à 12° près. L'erreur de 57 à 73 % ne vient donc pas d'un décalage dans le temps.

Délai gyro → commande : la tâche 1 ne peut pas dire si l'horloge est en cause, puisque sa porte est fermée.

## Bilan
| Question | Réponse |
|---|---|
| Le contrôleur réel est-il reproduit ? | Non, pour aucun montage |
| Réponse en rotation (tâche 3) | Non mesurée, porte fermée |
| Écart avant/arrière et gauche/droite (tâche 2) | Non tranché aux montages 1 (avant/arrière) et 2 ; aucun verdict permis ailleurs |
| Trop de charge à l'arrière à grande vitesse ? | Indice, qui vise surtout kM ; pas de verdict |
| Retard de 8 à 14 ms du montage 2 | Non tranché, aucun retard retenu |

**Aucun changement de physique. Le drone reste « non calé » en rotation.**
