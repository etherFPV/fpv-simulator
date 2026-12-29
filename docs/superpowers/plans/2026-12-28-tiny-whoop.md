# Petits drones carénés : suite (étapes W2, W5 et raccords)

**But** : un petit drone de 65 mm dont la poussée et la consommation viennent d'un banc publié, qui encaisse les murs, et que l'on fait courir dans la maison depuis le menu.
**Conception** : « Cartes d'intérieur et petits drones carénés », approuvée le 27/12/2026, sections 6 à 10. Suite de `2026-12-27-interieur-etapes-1-et-3a.md` et `2026-12-28-cartes-maison.md`.
**Remplace** l'étape W2 du plan de l'atelier pour le drone générique. Les fiches de vrais modèles restent dans cette étape W2 et dans le catalogue local.
Étiquettes : [P] publié, page ou article relu le 28/12/2026 ; [C] calculé à part pour ce plan, à refaire par le code ; [S] supposé. S1, S13, S14 : sources de la conception.

## Ce qui existe déjà
| Sujet | État |
|---|---|
| Drone `whoop-65-1s` au catalogue, choix dans le menu, caméra lue dans la fiche | fait |
| Carénages : trois boîtes par anneau ; l'anneau touche avant l'hélice, 16 directions | fait et essayé |
| 200 chutes, 600 chocs (pied de chaise, coin, étagère) | fait et essayé |
| Betaflight : réglages d'usine, angle limité à 60° ; stationnaire et rotations réussis | fait |
| Carte « Première pièce » | au catalogue |
| Carte `maps/interieur/maison.json` : 5 pièces, 9 passages, contrôlée, volée hors d'Unreal | au catalogue ; dans Unreal, vue et volée en partie |
| Seuils de contrôle des cartes `whoop65` | fait |
| Poussée, couple, résistances, inertie | **supposés ; poussée 18 à 36 % trop forte** face au banc voisin |
| Seuil de choc du jeu : 2 m/s pour tous | un petit drone y rebondit sans mal |
| Remise à l'endroit, effet de sol | absents au départ de ce plan |

## Drone livré
**Un seul, le même identifiant : « Petit drone caréné 65 mm »**, fiche révisée (`drone_rev = 2`). Le 75 mm attend : aucun banc trouvé pour son hélice à deux pales.

Aucun nom de marque ou de modèle, logo, photo, ni fichier 3D de fabricant dans le dépôt : la fiche porte des valeurs arrondies. Les noms réels et leurs bancs vont dans le catalogue local.

| Valeur | Fiche actuelle | Prévue | Origine |
|---|---|---|---|
| Masse en vol | 25,7 g | inchangée | [P] 17,25 g à vide (S1) + 8,4 g de batterie (S13) = 25,65 g |
| Diamètre d'hélice | 31 mm | inchangé | [P] S1 |
| Vitesse du moteur | 23 000 tr/min/V | inchangée | [P] S1 |
| Courant à vide | 0,45 A | inchangé | [P] moteur voisin : 0,45 à 0,47 A sous 2 V (S14) |
| Poussée `kf` | 5,5e-9 | vers 4,3e-9 | [C] ajusté sur 12 lignes de banc d'un moteur voisin (S14) |
| Couple `kq` | 1,9e-11 | vers 2,4e-11 | [C] même ajustement |
| Résistance du moteur | 0,15 Ω | inchangée | [S] le banc ne la sépare pas de `kf` |
| Résistance de batterie | 30 mΩ | 40 à 80 mΩ | [S] fourchette de la conception ; aucune mesure publiée en chiffres |
| Capacité | 300 mAh | inchangée | [P] 316 à 345 mAh mesurés pour des batteries vendues 300 (S13) : on reste prudent |
| Inertie, rotor, traînée, carénage | — | inchangées | [S] |
| Rebond 0,3, frottement 0,5 | — | inchangés | [S], communs à tous les drones |

Même avec des sources, **la fiche reste étiquetée `suppose`** : le banc est celui d'un autre moteur, et une fiche générique ne prétend décrire aucun produit.

### Ce que le calcul préalable montre [C]
- Le banc donne le courant et la poussée, mais ni le régime ni les gaz. De 0,02 à 0,2 Ω, l'ajustement est presque aussi bon : `kf` va de 3,5 à 4,7e-9. **Un accord avec ce banc ne prouve donc pas `kf`.**
- **Piège** : les 35 % de stationnaire publiés sont une position de manche. Avec le ralenti publié de 7 %, cela fait 39,5 % de commande moteur [S : même réglage pendant la mesure]. C'est la commande moteur qui se compare. Calcul : 42 à 44,5 % selon les résistances, pour 44,5 permis à l'étape 1. Le critère est donc serré, et il peut être manqué.

## Étape 1 : fiche révisée
Fichiers : `physics.toml` du drone, `extension.toml` (nouvelle version), essai dans `drone-calc`. Le banc et ses lignes vont dans le catalogue local.
- [x] Ajuster avec `drone-calc/tests/whoop.rs`, et non avec le calcul de ce plan : l'ajustement de l'atelier demande un régime, absent de ce banc. Le banc est lu dans `~/.local/share/drone-simul/bancs/moteur-31mm.toml`. Résistance du moteur fixée à 0,15 Ω avant l'ajustement, batterie à 60 mΩ, milieu de la fourchette.
- [x] Changer poussée, couple, résistance de batterie et provenance, puis l'empreinte, aussi dans la liste des drones livrés (`DRONES`, `drone-runtime/src/game.rs`) : sinon ses temps ne seraient plus classés. Mettre à jour le commentaire en tête de fiche.
- [x] Vérifier que l'ancienne fiche se lit encore dans les vieux journaux. Les records, eux, sont déjà rangés par empreinte de fiche : les anciens restent à part.
- [x] Refaire le contrôle de la pièce et de la maison avec la nouvelle fiche.

| Critère, fixé avant les vols | Limite | Origine de la limite |
|---|---|---|
| Poussée et courant, dernière ligne du banc, à 3,7 V | 15 % | conception §10 |
| Commande moteur au stationnaire, batterie pleine | 39,5 % ± 5 points | conception §10, corrigée du ralenti |
| Version à 27 000 tr/min/V, **jamais utilisée pour ajuster** | 30 % de manche, soit 34,9 % ± 5 points | conception §10 |
| Durée, manche à 50 puis 60 %, sur place, jusqu'à 20 % de charge | 4 min 30 entre les deux durées calculées | S1 |
| Vrai Betaflight : stationnaire ; six rotations | 0,3 m ; 5 % | conception §10 |
| 5 pouces | fiche et vol identiques au bit près | règle du projet |

**Résultats du 28/12/2026** : `kf` 4,2e-9, `kq` 2,3e-11, batterie 60 mΩ.

| Critère | Mesuré | Tenu |
|---|---|---|
| Banc | poussée de -12,8 à +9,4 %, courant de -6,1 à +11,7 % | oui |
| Commande au stationnaire | 43,2 % (39,5 ± 5) | oui |
| Version à 27 000 | 36,5 % (34,9 ± 5) | oui |
| Durée | 181 à 247 s, pour 270 s publiées ; l'ancienne fiche : 193 à 266 s | **non** |
| Vrai Betaflight | 0,10 m ; rotations à 1,2 % au plus | oui |
| 5 pouces | fiche inchangée | oui |

Piste pour la durée, non vérifiée : le courant à mi-gaz, que le banc ne donne pas. Aussi : maison volée 3 fois 3 tours à l'allure 1, sans choc, 0,18 m d'écart au plus. L'essai « monte de plus de 10 m sur Terre » (`mars.rs`) n'est plus tenu par ce drone (9,6 m) : il pousse à fond sans Betaflight et se retourne en 0,9 s ; seuil gardé, écart inscrit dans l'essai. Cause mesurée, normale : la montée est instable, car le vent relatif agrandit tout penché par le moment des hélices (`km`). Penchés de 0,001 rad au départ, les trois drones se retournent (0,52 s, 0,72 s et 0,61 s pour le petit) ; sans `km`, aucun ; parfaitement droits, aucun. L'appui au sol laisse 1e-7 rad au petit et au 5 pouces de référence, zéro à l'autre. La fiche, symétrique, n'est pas en cause.

Critère manqué : écrit dans la fiche et ici ; ni la limite, ni une résistance choisie après coup ne le rattrape.

## Étape 2 : chocs et remise à l'endroit
Fichiers : `drone-rules`, `drone-runtime`, `drone-cabi`, puis `Plugins/`. Une seule branche ouverte à la fois sur ces deux derniers.
- [x] Seuil de choc compté : 4 m/s pour un drone de 6 cm de rayon au plus [S, conception §8] ; 2 m/s sinon. Essai : à 3 m/s, compté pour le 5 pouces et pas pour le petit drone.
- [x] Remise à l'endroit, sans bouton de plus : petit drone sur le dos (plus de 60° [S]), interrupteur baissé, immobile une demi-seconde. Aujourd'hui, ce geste le renvoie au départ en course. Le jeu le pose à plat au même endroit, même batterie, moteurs coupés ; 2 s ajoutées au tour en cours [S]. Sans la place : retour au départ, et la raison s'affiche. Jamais tant qu'il est armé ou que l'interrupteur est levé. Une phrase à chaque fois : « Remis à l'endroit : ce n'est pas une simulation », et « +2 s » en course.
- [x] Pas dans une leçon, une poursuite ni une course contre l'ordinateur, dont l'horloge ne connaît pas la pénalité : tout y reste comme avant.
- [x] Essais : sur le dos au sol, réussi ; sous une étagère trop basse, retour au départ avec la raison ; rejeu identique dans les deux cas ; le tour garde ses 2 s ; un gros drone sur le dos revient au départ.
- [x] Avec le vrai Betaflight, dans la maison (`drone-headless retourne`, ajouté à `scripts/vols.sh`) : tonneau, chute sur le dos à 6 m/s, resté armé 3 s sans aide, désarmé, remis à l'endroit à 1 cm près, réarmé en moins de 1 s, tenu à 1 m du sol à 0,14 m près ; rejeu identique. Cassé de quatre façons, il échoue à chaque fois : jamais demandé, permis armé, posé à 30 cm, Betaflight non prévenu de la rotation.
- [x] Dégâts : toujours aucun pour ce drone. Aucune énergie de rupture publiée ; le menu continue de le dire.
- [ ] Alertes de batterie : les 3,5 et 3,3 V du jeu sont ceux d'un gros drone ; S1 donne 3,2 et 3,0 V. Ne changer qu'après l'étape 1, par la fiche, avec 3,5 et 3,3 V par défaut.

## Étape 3 : maison dans le jeu
Fichiers : `extensions/etherfpv.base`, `scripts/unreal.sh`. Les cartes appartiennent à l'équipe des cartes : elle publie, cette branche essaie.
- [x] Publier « Maison » au catalogue, avec sa trace, volée par la fiche de l'étape 1.
- [x] Une carte dit pour quel drone elle est faite (`drone` dans `extension.toml`) : `piece` et `maison` nomment le petit drone.
- [x] Encore armé sur le dos depuis une demi-seconde, le pilote lit « Désarme pour te remettre à l'endroit », une fois par chute.
- [x] Menu : choisir une carte d'intérieur prend le petit drone ; un autre reste permis, avec un avertissement ; dehors, le pilote retrouve le sien. Compilé, essayé et vu à l'écran.
- [x] Contre-la-montre et course refusés, sur une carte faite pour un drone, à un drone plus grand que lui et de plus de 6 cm de rayon ; vol libre permis, averti. Le moteur refuse au départ, et la question d'avant le vol le dit au menu. Essais vus échouer.
- [x] Refus au menu, drone du joueur gardé d'un lancement à l'autre, phrases de remise à l'endroit en deux langues : compilés, essais réussis. Refus vu à l'écran.
- [x] Drone d'un autre monde sur une carte d'intérieur : le menu conseille le drone de la carte.
- [x] Course dans la maison : l'ordinateur 3 touchait la première porte à chaque départ. Le jeu envoie toujours une météo, et le pilote croyait devoir contrer un vent : il dépassait le départ de 1,9 m. Il ne le fait plus dans une maison fermée. Dehors, rien ne change, même par temps calme. Essais `tests/race.rs`, vus échouer.
- [x] Carte d'intérieur retirée avec son extension : le pilote retrouve son drone, et non le petit.

Reporté au groupe 7 :
- [x] Plafond trop blanc près d'une lampe ; fenêtres grises et plates. Fait le 29/12/2026 : le plafonnier éclaire vers le bas, une lumière douce fait le reste ; vitres claires, avec châssis. Clartés réglées à l'œil [Supposé].
- [ ] « Drone trop grand » dit en français seulement si le joueur part avant la fin de la lecture des records (`session.rs`). Attendre `menus-justes`, qui traduit les refus selon leur code.

| Critère, fixé avant les vols | Limite |
|---|---|
| Hors d'Unreal, 10 vols de 3 tours, pilote en Acro, allure 1 | 0 choc ; 0,25 m d'écart au tracé au plus [S] (0,18 m mesuré avec l'ancienne fiche) |
| Dans Unreal, 1 vol de 3 tours | 27 passages dans l'ordre, 0 choc |
| Fluidité, 60 s en 1080p sur la 890M, machine calme | p99 à 16,6 ms au plus |

Hors d'Unreal, le 28/12/2026 : 10 vols sur 10 sans choc, 0,17 à 0,20 m d'écart au plus. Les deux critères d'Unreal restent à mesurer : le vol de démonstration va tout droit d'un portique à l'autre et ne finit pas le tour.

## Étape 4 : air près du sol
Change le noyau : la conception (§8) demande un accord avant de commencer.
- **Sol** : loi de Sanchez-Cuevas, essayée sur un quadrimoteur de 27 g à hélices nues de 46 mm : bon accord entre 1 et 3 rayons (R² = 0,956) [P, 1]. Pour notre drone [C] : +10 % de poussée posé au sol (hauteur d'un rayon, 1,5 cm), +4 % à 3 cm, +1,5 % à 6 cm. Relire la formule dans l'article d'origine avant de la coder.
- **Plafond : non simulé.** Le châssis touche quand les hélices en sont à 2,5 cm, soit 1,6 rayon : il reste environ 1 % [C]. La conception craignait un drone « collé au plafond » ; notre géométrie l'exclut à plat.
- **Murs : non simulés.** Moins de 5 %, à quelques millimètres [P, 1]. Le souffle renvoyé dans un couloir est réel, mais aucune donnée ne le décrit.
- **Traînée des carénages** : laissée dans la traînée d'hélice, [S].

**Correction de la conception** (§6.4) : les « 9 % de gaz en moins à 3 cm » viennent d'un drone à hélices de 9,8 cm de rayon, pas d'un micro-drone [P, 2]. À ne pas utiliser à cette hauteur pour le nôtre.

- [ ] Un facteur de poussée par hélice, selon la distance au sol le long de son axe ; bornes : 1 au moins, et la valeur à un rayon au plus. Une table est aussi du sol.
- [ ] Coupé par défaut dans la fiche : empreintes et vols du 5 pouces identiques au bit près. Activé pour le petit drone seulement.

| Critère, fixé avant les vols | Limite |
|---|---|
| Loi codée contre formule publiée, de 1 à 4 rayons | 0,1 % |
| Passage du bord d'une table à 1 m/s | pas de saut de poussée de plus de 2 % par pas de 1 ms [S] |
| Coût par pas, au p99 | 0,02 ms de plus au maximum [S] |
| Atterrissage avec le vrai Betaflight, 10 fois | posé, sans rebond de plus de 5 cm [S] |

Limite à écrire : mesures faites **sans carénage** ; leur emploi ici est une hypothèse.

## Betaflight
- Réglages d'usine de Betaflight, angle limité à 60° [P, S1]. Le ralenti reste celui d'usine ; les 7 % publiés visent un vrai moteur.
- Les réglages du fabricant ne sont visibles qu'en image : ni copiés, ni devinés. Un réglage fini ne se cherche pas sur une fiche non calée.
- Filtre de régime et compensation de batterie : sans effet dans la simulation. Le vrai drone perd donc moins de réponse que le nôtre en fin de batterie. À écrire dans les limites.

## Ce que le joueur lit
- Au menu et en vol : « Petit drone caréné 65 mm (non calé) ». L'étiquette reste après l'étape 1 : **aucun vol réel publié ne permet de la retirer**.
- Fiche du drone : « Poussée et consommation estimées d'après un banc publié d'un moteur voisin. Comportement en vol jamais comparé à un vrai drone. »
- Limites : pas de dégâts, pas de souffle renvoyé par les murs, réponse en fin de batterie approchée.
- « Projet indépendant, sans lien avec un fabricant. »

## Ordre
Étape 1, puis 2 et 3 en parallèle (fichiers différents), puis 4 si elle est acceptée. Chaque étape se livre seule : essais vus en échec, `scripts/verifier.sh complet`, relecture, demande en brouillon. Aucune mesure n'est demandée à l'utilisateur.

## Hors de ce plan
Drones de 75 et 80 mm, mode tortue de Betaflight, pièce « anneau » exacte, dégâts propres, forme 3D dessinée, bureau et escaliers (étape W4).

## Décisions prises (28/12/2026)
| Question | Réponse |
|---|---|
| Fiche | révisée, pas de second drone |
| Stationnaire | commande moteur, 39,5 % ± 5 points, figé |
| Effet de sol | accepté, en dernier, coupé pour tous les autres drones (décision 74) |
| Choc à 4 m/s, pénalité de 2 s | gardés, « supposé » |
| Remise à l'endroit | sans bouton : le joueur désarme, le jeu redresse ; écart accepté avec la conception, qui prévoyait une commande |
| Version de l'API C | 27 depuis l'étape 3 : drone conseillé dans `DsContent`, drone trop grand dans `DsOutlook` |

## Sources
1. Carter, Bouchard, Quinn, « Influence of the Ground, Ceiling, and Sidewall on Micro-Quadrotors », AIAA Journal 59(4), 2021, DOI 10.2514/1.J059787.
2. Gao, Di Franco, Carter, Quinn, Bezzo, « Exploiting Ground and Ceiling Effects on Autonomous UAV Motion Planning », ICUAS 2019, p. 768-777.
