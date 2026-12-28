# Réalisme en boucle fermée : plan

**But** : juger le vol avec Betaflight dans la boucle, comme le pilote le sent, plutôt que la physique seule.
**État** : écrit le 28/12/2026, rien n'est lancé. Seuils enregistrés avant toute mesure. Ils sont **[supposés]** et ne bougent pas ensuite.
**Suite de** : `docs/etudes/2026-12-27-separation-des-causes.md`. La loi kM(J), déjà rejetée, n'est pas reprise.

## Ce que l'on a, et ce qui manque
D'après la notice et les réglages publiés avec les vols TII (CC BY 4.0) :

| Élément | État |
|---|---|
| Commandes du pilote ou de l'ordinateur | **Publiées** : fichiers `channels_…csv`, voies de 1000 à 2000. Pas encore extraites ici |
| Version du contrôleur | **Publiée** : Betaflight 4.3.1. Celle du jeu est la 2026.12.2, aux réglages adaptés |
| Réglages | Publiés, mais **douteux pour les pilotés** : profil actif à 462 °/s, alors que le roulis tient 740 à 760 °/s sur le grand circuit |
| Échelle des ordres autonomes | **Contradiction** : contrôleur publié à 360 °/s pleine voie, profil à 462 |
| Filtre RPM, notch dynamique, compensation de tension | Actifs en vrai, **absents** de SITL |
| Régimes moteur, bruit du gyro avant filtrage | **Non publiés** |
| Cadence et retard des voies notées | **Inconnus** |

**Conséquence** : la réponse en rotation dépend du contrôleur. La comparer sans l'avoir reproduit ne serait **pas honnête**. D'où la porte ci-dessous. L'écart avant/arrière lent en dépend beaucoup moins : tout contrôleur qui tient la rotation demande presque la même différence.

## Règles
- 24 vols de **calage** seulement. Extraire les voies de ces vols et d'aucun autre ; `--control` interdit.
- Aucun réglage de la physique dans ce plan. Rien n'est ajusté pour améliorer un score.
- Résultat par montage. Montage 3 : hélices inversées dans le modèle et dans le mélangeur.
- Au plus deux tâches longues à la fois ; Betaflight tourne en temps réel.

## Tâche 1 : porte. Retrouve-t-on le contrôleur réel ?
SITL reçoit le **gyro réel** et les **voies réelles** ; sa sortie est comparée aux commandes moteur notées. Notre physique n'intervient pas.
- [x] Extraire les voies ; noter licence, empreinte, cadence, trous.
- [x] Vérifier que SITL 4.3.1 se compile et accepte nos paquets, dans un dossier et un processus séparés (GPL). Sinon, version du jeu, et le dire.
- [x] Essai sur un vol fabriqué par notre boucle : la sortie est retrouvée à 5 % près ; un gain P changé de 30 % fait échouer.
- [x] Mesurer par axe : erreur entre 3 et 15 Hz (100 % équivaut à prédire zéro) et retard.

**Porte ouverte pour un montage** si l'erreur est de 30 % au plus et le retard de 5 ms au plus, en roulis **et** en tangage, sur trois vols sur quatre au moins. **Fermée** : pas de tâche 3 pour ce montage ; écrire « comparaison non honnête, contrôleur inconnu ». Ne pas chercher les gains qui l'ouvriraient.

**Résultat, 28/12/2026 : fermée pour les quatre montages.** Tâche 3 sans objet. Étude : `docs/etudes/2026-12-28-boucle-fermee.md`.

## Tâche 2 : écart de commande avant/arrière, sous 2 Hz
Le vol réel impose vitesse et attitude ; la rotation du modèle est libre et Betaflight la tient sur la rotation mesurée. On compare `(avant − arrière)` et `(gauche − droite)` aux commandes notées, au-dessus de 4 m/s.
- [x] Essai : vol fabriqué, écart retrouvé à 5 % près. Contrôle : gains P et I changés de 30 %, l'écart doit bouger de moins de 10 %. Sinon, cette mesure dépend aussi du contrôleur et passe derrière la porte.
- [x] Centrage réajusté par montage, vol jugé laissé dehors. Références : commandes toujours égales, et modèle sans kM.

| Verdict | Condition, par montage et par axe |
|---|---|
| Bon | Erreur de 50 % au plus de la variation réelle, **et** biais de 0,02 de commande au plus dans chaque tranche (4 à 8, 8 à 12, plus de 12 m/s) |
| Mauvais | Pire que des commandes égales (plus de 100 %) |
| Non tranché | Entre les deux, ou moins de 10 s de vol dans la tranche |

**Attente** : cabrage trop fort à grande vitesse, donc moteurs arrière trop chargés. À confirmer ou réfuter.

**Résultat, 28/12/2026 : non tranché.** Première mesure sans verdict, essai fabriqué raté (4 à 15 % au lieu de 5 %). Causes trouvées, méthode corrigée enregistrée, puis seconde et dernière mesure : l'essai passe au montage 1 (avant/arrière) et au montage 2, non tranchés tous les deux. Contrôle des gains réussi, sauf gauche/droite du montage 1.

## Tâche 3 : réponse en rotation, seulement si la porte est ouverte
Fenêtres de 1 s, après 2 s de mise en route où Betaflight reçoit le gyro réel. Ensuite, rotation et attitude du modèle libres ; vitesse imposée. On compare la réponse voie → rotation, de 1 à 15 Hz, là où la cohérence réelle atteint 0,8.
- [ ] Essai : vol fabriqué retrouvé à 5 % ; inertie changée de 40 % : dire si la boucle la **cache**. Si oui, l'écrire : une bonne réponse ne prouve alors rien sur l'inertie.
- [ ] **Bon** : gain à 20 % près et phase à 20° près sur toute la bande, sur trois vols sur quatre. **Mauvais** : gain faux de plus de 40 % ou phase de plus de 40°. Sinon, non tranché.
- [ ] Lacet : affiché, sans verdict (inertie supposée).

**Sans objet, 28/12/2026** : porte fermée, cases laissées vides.

## Tâche 4 : retard inexpliqué du montage 2, 8 à 14 ms
Constat : l'ajustement donne −4 ms à ce montage, ce qu'aucun moteur ne peut faire, alors que le roulis rapide préfère environ +10 ms. Trois explications : horloge des commandes, moteur plus lent, filtre non modélisé.
- [x] Retard de 0 à 20 ms par pas de 1 ms. Choisi sur 7 vols, jugé sur le 8ᵉ, huit fois. Roulis, 3 à 15 Hz : phase et erreur entre modèle et mesure.
- [x] Même essai avec un moteur plus lent, à la place du retard : un retard pur garde l'amplitude et sa phase croît avec la fréquence ; un moteur lent réduit aussi l'amplitude.
- [x] La tâche 1 mesure à part le délai gyro → commande : elle dit si l'horloge est en cause.

**Retenu** si l'erreur de roulis baisse de 5 % au moins en relatif sur 7 vols laissés dehors sur 8, si la phase y reste à 10° près, si les huit valeurs tiennent en 3 ms, et si tangage et axe n'empirent pas de plus de 2 points. Sinon, **non tranché**. Un retard retenu sert à lire ces vols ; il n'entre **pas** dans le drone du jeu, sauf si un moteur plus lent est prouvé.

**Résultat, 28/12/2026 : non tranché**, 0 vol sur 8. La tâche 1 ne départage pas l'horloge, porte fermée.

## Fin
- [x] Étude publiée, quel que soit le résultat. Aucun changement de physique ici : toute correction demande son propre plan.
- [x] Même réussi, le drone reste « non calé » en rotation : un seul drone, une salle, vols déjà utilisés.

## Risques
1. Une boucle fermée pardonne les erreurs de physique : lire toujours les tâches 2 et 3 ensemble.
2. Porte fermée partout, surtout sur les pilotés : probable. Seules les tâches 2 et 4 donnent alors un résultat.
3. Commandes notées à 100 Hz : la bande de 3 à 15 Hz est déjà touchée par le repliement ; refaire avec les commandes reconstruites et donner les deux.
