# Duel laser, plan

**But** : un joueur contre un drone de l'ordinateur, dans une arène fermée, sans réseau. Jeu sportif et fictif, comme un laser game. Règles et seuils : `2026-12-27-complement-duel-laser-design.md` et section 9 de `2026-12-27-multijoueur-ia-design.md` ; décisions 17 et 18.

**Attend** le lot C de `2026-12-28-poursuite-foret.md` (rayon, réapparition ailleurs), puis le lot S de `2026-12-28-course-ordinateur.md` (messages entre programmes) pour la partie entière.

Lu dans `groupe-2` 273bc4e. Rien n'a été compilé ni mesuré pour ce plan. **Hors sujet** : réseau, agent IA.

## Règles communes
- Le laser gêne, le choc casse : deux couches séparées. Sans duel, vol identique au bit près.
- Rust décide, Unreal affiche. `drone-rules` : ni horloge, ni fichier, ni allocation dans un pas.
- Aucun nom, son, musique, arme ni véhicule de film. Ni explosion, ni blessure : on dit « touche » et « hélice bridée ».
- Partie jamais classée. Le niveau de l'adversaire ne dépend jamais du score.
- Chaque essai est vu échouer une fois, en cassant la règle citée.

## Ce qui sert tel quel
- `drone-pilot` : un programme isolé par adversaire, qui meurt avec le jeu ; `a_killed_opponent_changes_nothing_for_the_player`.
- `Damage`, le journal daté, `Pilot` et les tables de gaz et de manches de `Track`.
- Caméra : place et inclinaison dans la fiche du drone.

## Écarts entre conception et code
| Conception | Code | Correction la plus petite |
|---|---|---|
| L'hôte calcule tout | Chaque drone vole dans son programme | **Arbitre unique dans le jeu**, sur l'horloge du joueur ; l'autre programme reçoit seulement « hélice k à x » |
| `L` appliqué après chaque `Damage::apply` | `apply` appelé à trois endroits de `Sim` : usure, remise à neuf, reprise | Une seule fonction qui fait les deux |
| `L` au point de reprise | Un mot libre y vaut zéro dans les anciens journaux | Écrire le nombre de touches : zéro veut dire « intact » |
| Jauge reprise au milieu | L'arbitre n'est pas dans `Sim`, et ne peut pas rejouer les poses de l'autre | Les touches et réparations sont au journal ; la jauge est rejouée par un essai, pas par le journal de vol |
| Vols enregistrés en secours (décision 47) | Un enregistrement ne vise pas | Sans temps réel : **duel indisponible**, raison affichée |
| Le pilote vise | `Track` ne tourne jamais le nez et suit un chemin fixe | Pilote de duel, lot P |
| Caméra imposée à 10° | 25° dans la fiche du 5 pouces | Valeur du mode, donnée à l'arbitre **et** à l'image |

## Lots
| Lot | Contenu | `drone-cabi` ou `Plugins/` | Attend |
|---|---|---|---|
| **L** | Hélice bridée dans `Sim` | non | **rien** |
| **R** | Arbitre : jauge, touches, stands, score | non | **rien** (vue simulée) |
| **P** | Pilote qui vise et poursuit, contre une cible calculée | non | lot C |
| **A** | Arène grise | non | **rien** ; accord de simu-card |
| **S** | Deux programmes, duels entiers sans Unreal | non | L, R, P, A et lot S de la course |
| **J** | Duel jouable | **oui** | S, lot J de la course |

L, R et A en parallèle. **P est le plus incertain : son premier essai décide de la suite.**

## Lot L : hélice bridée (`drone-runtime`)
- [x] `Sim` garde `L` par hélice : 1, 0,85, 0,65 ou 0,45. Il multiplie `kf`, `kq`, `lambda`, `kh` et `km`, après les dégâts.
- [x] `SimCommand::Laser { rotor, hits }`, écrite au journal : le nombre de touches, de 0 à 3, donne `L` ; toute autre valeur est refusée. Réapparition et `repair` n'y touchent pas.
- [x] Quatre mots de plus au point de reprise : ce nombre, où zéro veut dire « intact ».

| Essai | Seuil |
|---|---|
| `L` à 1 partout | vol identique au bit près |
| 0,45, réapparition, puis `repair` | toujours 0,45 ; échoue si une remise à neuf l'oublie |
| Pale à moitié partie et touche | poussée égale au produit des deux facteurs, à 0,1 % près |
| Rejeu, reprise, ancien journal | mêmes états au bit près ; hélices intactes pour l'ancien |
| Vrai Betaflight, une hélice à 0,45 puis deux, `#[ignore]` | stationnaire de 10 s, écart sous 0,5 m |

## Lot R : arbitre (`drone-rules/src/duel.rs`)
`Duel` reçoit à chaque pas du joueur, pour chaque place : position, axe de la caméra, armé, en contact, vitesse, et « la vue est libre ». Il rend touches, réparations, réapparitions et score. Deux places, pas plus.

- [x] **Tir** : angle entre l'axe de la caméra et le centre de gravité adverse sous 6° (débutant), 4° (normal) ou 3° (expert) ; 30 m au plus ; vue libre. Tir automatique.
- [x] **Jauge** : +1 ms par pas dans le cône, −1 ms sinon. À 300 ms : touche, jauge à zéro, 1,5 s de recharge.
- [x] **Hélice touchée** : tirée par l'empreinte de (graine, place visée, numéro de touche), parmi celles au-dessus de 0,45. Toutes à 0,45 : la touche compte, sans autre effet.
- [x] **Réapparition** : après une chute seulement, 5 s plus tard, au départ le plus loin de l'adversaire ; `L` conservé.
- [x] **Protection** : ni toucher, ni être touché, jusqu'à 2 s après le décollage, 10 s au plus une fois prêt. Les 3 minutes s'arrêtent ; fin de toute façon à 8 minutes.
- [x] **Stands** : deux ; 5 s posé, `L` à 1 ; une touche remet les 5 s à zéro ; libre de nouveau 20 s après.
- [x] **Fin** : 5 touches ou 3 minutes ; égalité : le moins de réapparitions, sinon match nul.
- [x] **Pose adverse ancienne** : au-delà de 50 ms, aucune jauge ne monte ; au-delà de 200 ms, le temps de partie s'arrête ; après 5 s, l'adversaire est perdu [supposé].
- [x] **Mode** : fichier de genre `duel` (`DuelMode`) avec carte, départs, stands, cônes, durée et caméra (0 à 10°). Le fichier livré viendra avec l'arène.

Précisions du code [supposé] : un drone désarmé ne tire pas ; le début de partie est protégé comme une réapparition ; un drone est « au départ » à moins de 2 m. Une partie s'arrête à cinq touches, donc « toutes les hélices à 0,45 » n'arrive jamais.

**Drone retourné** : sur le dos et immobile pendant 1 s, il compte comme tombé, même sans choc de plus de 2 m/s, pour le joueur aussi (`seat.rs`).

| Essai | Seuil |
|---|---|
| 299 ms, puis 300 ms dans le cône | rien ; touche |
| 3,9° et 4,1° ; 29,9 et 30,1 m ; vue bouchée | oui, non ; oui, non ; non |
| Deux touches au même pas | les deux comptent ; à 5 partout, règle d'égalité |
| Le joueur qui mène désarme ou s'écrase sans cesse | touché dès qu'il n'est plus protégé ; les 3 minutes n'avancent pas pendant ses protections |
| 1 000 tirages | chaque hélice entre 20 et 30 % ; échoue si l'heure sert de hasard |
| Mêmes entrées deux fois, et reprise d'une copie au milieu d'une jauge | mêmes touches, aux mêmes pas |
| Places échangées | résultats échangés ; échoue si l'ordre de calcul favorise une place |

## Lot P : pilote de duel (`drone-pilot`)
**Le point dur.** La caméra est fixée au drone : viser une cible impose le nez **et** l'inclinaison, donc l'accélération. À 10° de caméra, viser une cible à la même hauteur fait avancer, vers 4,4 m/s au plus. Le pilote ne peut pas viser et choisir sa route en même temps : il alterne.

[Calculé] À 10 m, le cône normal a 0,70 m de rayon, soit 1,4 m de large. Une cible qui le traverse à 5 m/s y reste 0,28 s : il faut la suivre, attendre ne suffit pas.

- [x] **P0, décisif** : vrai Betaflight, arène vide, cible calculée.

| Cible, à 10 m | Seuil |
|---|---|
| immobile | dans 4° pendant 0,3 s, 19 essais sur 20, en moins de 5 s |
| en ligne à 3 m/s, puis en huit à 5 m/s | une touche au moins toutes les 60 s, 18 essais sur 20 |

Seuils écrits avant l'essai [supposé]. Manqués après deux reprises : arrêter le lot, l'écrire, et proposer un cône ou une caméra différents avant d'aller plus loin.

**Mesuré le 28/12** (`scripts/viser.sh`, niveau moyen, même arbitre que la partie) : 20 touches sur 20 pour chaque cible, la première en moins de 0,5 s. Critère tenu : le lot continue. Ces vols s'arrêtaient à la première touche ; quatre autres par cible, laissés jusqu'au bout, donnent 5 touches en 7,6 s, demi-tours compris.

**Le risque est maintenant l'inverse** : en espace ouvert, même le niveau débutant (un vol par cible) gagne 5 à 0 en moins de 10 s. Retard et erreur du tableau ne suffisent pas à faire un adversaire jouable. À régler avec les décisions du pilote et l'arène, sur les seuils du lot S (2 à 9 touches par duel), jamais d'après le score.

- [x] **Commande** (`hands.rs`, `aim.rs`) : séparer dans `Track` le choix de la force voulue et la mise en attitude ; ajouter le nez voulu. Les vols de course gardent leurs manches au bit près.
**Trouvé en l'écrivant** : le pilote peut viser sans avancer, s'il se place sous la cible, de l'angle de sa caméra (1,76 m plus bas à 10 m, pour 10°). Un peu plus haut, il avance ; plus bas, il recule. La hauteur règle donc la distance pendant qu'il vise. Limite : il lui faut cette hauteur libre sous la cible, sinon il doit alterner comme prévu.

**Écrit avant de revoler (28/12), pour un pilote qui se trompe comme une personne.** Trois causes le rendaient trop fort : il connaissait la vitesse exacte de la cible, annulait donc son retard, et tournait aussi vite qu'il corrige son équilibre. Maintenant :
- il ne connaît que des places **vues** : dans l'image (120° de large) et sans rien devant ; la vitesse vient de deux places vues à 0,2 s d'écart ;
- son regard rejoint la cible peu à peu, à une vitesse de rotation limitée ; il n'anticipe qu'une part du mouvement ;
- l'erreur de visée reste lente, tirée de la graine. La stabilisation, elle, reste intacte.

| Niveau [supposé] | Réaction | Rattrapage | Rotation au plus | Mouvement anticipé | Erreur lente | Allure |
|---|---|---|---|---|---|---|
| Débutant | 0,5 s | 1,5 /s | 45 °/s | 30 % | 4° | 3 m/s |
| Moyen | 0,35 s | 2,5 /s | 90 °/s | 60 % | 2,5° | 5 m/s |
| Bon | 0,25 s | 4 /s | 150 °/s | 80 % | 1° | 7 m/s |

Source pour la réaction : 0,22 s en moyenne entre le regard et la commande, chez 21 pilotes expérimentés sur simulateur (Pfeiffer et Scaramuzza, 2021, arXiv 2103.04672) ; « bon » est juste au-dessus. Le rattrapage suit la forme du modèle de McRuer (gain, intégration, retard) ; ses valeurs, l'anticipation, la rotation, l'erreur et l'allure n'ont **aucune source** : supposées.

| Essai du viseur, vrai Betaflight | Seuil |
|---|---|
| Moyen, P0 | inchangé : 18 sur 20 en ligne et en huit, 19 sur 20 immobile |
| Débutant, ligne et huit | 4 touches par minute au plus, au milieu des vols |
| Les trois niveaux, ligne et huit | débutant < moyen < bon, en touches par minute |

**Mesuré le 28/12** (`scripts/viser.sh`, touches par minute au milieu des vols ; un duel s'arrête à 5 touches, donc les fortes cadences viennent de vols courts) :

| Niveau | Immobile | Ligne | Huit | Seuil |
|---|---|---|---|---|
| Débutant, 10 vols par cible | 10 sur 10 | 1 | 0 | tenu : 4 au plus |
| Moyen, 20 vols | 20 sur 20 | 17,8 (20 sur 20) | 12,6 (20 sur 20) | P0 tenu |
| Bon, 10 vols | 10 sur 10 | 32,8 | 31,8 | ordre des niveaux tenu |

Une correction avant ces séries, trouvée par calcul : l'anticipation comptait deux fois le mouvement quand le drone suivait déjà sa cible. Le débutant ne touche presque jamais une cible qui tourne ; entre lui et le moyen, l'écart est grand.

**Limite connue** : le pilote connaît sa propre place et, quand il voit la cible, sa distance exacte. Un joueur l'estime à l'œil.

- [x] **Aller quelque part** : points libres tous les 2 m, reliés si une boule de 0,8 m y passe sans rien toucher ; plus court chemin, ralenti avant chaque virage. Points calculés au lancement.
- [x] **Décisions**, 10 fois par seconde : *approcher* une place dégagée avec vue, à 8 à 15 m ; *viser* tant que la place devant lui est libre ; *fuir* derrière un obstacle après une touche reçue (le joueur ne sait pas qu'il est visé, lui non plus). *Réparer* au stand : dès que deux hélices ont deux touches ou plus.
- [x] **Il ne triche pas** : cible connue seulement si elle est vue, sinon dernière place vue ; mêmes cône, jauge et recharge que le joueur. Il connaît le décor, comme un joueur qui a déjà volé la carte.

| Essai | Seuil |
|---|---|
| Même graine, mêmes mesures (pilote seul, sans Betaflight) | mêmes manches ; autre graine, autres manches |
| Cible cachée derrière un mur, ou hors de l'image | le pilote vise la dernière place vue ; échoue s'il lit la vraie |
| Duels sur le bando, les deux drones comptés | un choc au plus par 10 min de vol |

## Lot A : arène grise
- [ ] Carte de vol libre ordinaire de 60 × 40 × 15 m : murs, filet plein, 8 à 12 obstacles, symétrique par demi-tour, départs à 50 m l'un de l'autre sans vue directe, deux stands.
- [ ] D'abord avec les couches et retouches actuelles, sans toucher à `map-core`. Si c'est impossible, l'écrire et attendre son tour : une seule branche ouverte y touche.

| Essai | Seuil |
|---|---|
| Symétrie | chaque obstacle a son double, à 1 cm près |
| Passages ; vues | 3 m au moins ; aucune ligne libre de plus de 30 m à hauteur de vol |
| Drone lancé contre chaque côté et le filet | reste dedans |

**Demandé à simu-card** (tailles de la conception ; [supposé] pour ce qui vient du pilote) :
1. Taille : 60 × 40 × 15 m, murs et filet pleins pour les collisions, sol compris.
2. Obstacles : 8 à 12, passages de 3 m au moins ; aucun couloir libre de plus de 30 m à hauteur de vol.
3. Départs : face à face, à 50 m l'un de l'autre, sans vue directe, 1,6 m libre autour [supposé].
4. Équité : la carte tournée d'un demi-tour est la même, à 1 cm près [supposé], obstacles, départs et stands compris.
5. Deux stands plats, un par moitié, 1 m de rayon, 2,5 m libres au-dessus [supposé].

## Lot S : duel entier, sans Unreal
**En attendant l'arène**, les duels se jouent sur le bando. Mêmes seuils ; un résultat y est une indication, l'essai qui compte se fera dans l'arène.

- [x] Sur les messages du lot S de la course : poses, état de l'adversaire, puis « hélice », « tir reçu » et « réapparition » ; la fermeture du tube dit la fin. Une file pleine perd des poses, jamais une touche. « Pause » et « reprise » suivent la pause du joueur.
- [x] `drone-headless duel REGLES.toml --niveau A --contre B --graine N` : deux pilotes, un arbitre.
- [x] `scripts/duels.sh`, commande à part : 3 duels ensemble au plus, environ 25 min par série de 20.

| Essai | Seuil |
|---|---|
| Moyen contre moyen, 20 duels | 2 à 9 touches par duel (2 à 8 jusqu'au 28/12, décision 81) ; aucun camp au-dessus de 65 % des touches |
| Bon contre débutant, 20 duels | 15 victoires au moins |
| Places échangées | mêmes seuils |
| Touche vue par l'arbitre, puis subie par l'autre programme | 20 ms au plus |

**Mesuré le 28/12 sur le bando**, 20 duels par ligne, tous finis :

| Duel | Touches | Gagnés par la place 0 | Hors de 2 à 8 touches |
|---|---|---|---|
| Moyen contre moyen | 63 à 84 (57 % au plus) | 6 | **5** |
| Bon contre débutant | 95 à 32 | 18 | 2 |
| Débutant contre bon | 47 à 90 | 4 (le bon : 16) | 2 |

- Tenus : part des touches, 15 victoires du bon à chaque place, délai (14 ms au plus), chocs (un drone compté dans les deux premières séries, les deux dans la troisième : 3 en une heure de vol environ).
- **Manqué** : cinq duels moyens finissent à 5 contre 4, neuf touches. Et tout va trop vite : souvent moins de 40 s, alors que le lot J vise une touche toutes les 15 à 60 s. Autour du hangar, presque rien ne coupe la vue. Aucun réglage changé pour cela : à rejuger dans l'arène, où les obstacles sont faits pour.
- La place 1 gagne 14 duels moyens sur 20 : le hasard le donne environ une fois sur neuf. À surveiller dans l'arène.
- Quatre duels de la deuxième série ont eu un silence de Betaflight, sur machine chargée.
- Un drone coincé contre un mur est resté deux minutes sans pouvoir repartir. Corrigé après ces séries : bloqué 3 s, le pilote se déclare tombé.

**Refus propre** : sans temps réel d'un côté ou de l'autre, sans réseau isolé, ou si Betaflight du joueur répond à moins de 9 pas sur 10 au décollage [supposé], le duel ne commence pas : « Duel indisponible : », puis la raison.

**Adversaire planté**, essai obligatoire avec le vrai Betaflight : tué en stationnaire, à 250 ms de jauge, pendant sa réapparition ; puis figé sans mourir.
- le joueur garde 0,99 réponse par paquet au moins, sa vitesse et sa place ;
- aucune touche n'arrive après la mort ; aucune hélice ne change ;
- le duel s'arrête en 5 s au plus, « Adversaire perdu, duel sans résultat », et le vol libre continue ;
- aucun processus ne reste.

**Fait**, revolé le 28/12, journaux gardés : `tests/planted.rs`, cinq essais avec deux vrais Betaflight : tué à l'abri du départ, tué à 250 ms de jauge, figé, Betaflight seul figé, sans temps réel. La mort pendant les 5 s d'attente d'une réapparition est essayée sur l'arbitre seul.

Échoue si l'arbitre attend une réponse, ou garde la dernière pose comme cible.

**Suite, 28/12 (branche `duel-suite`)**, avec le vrai Betaflight, chaque essai revolé puis vu échouer en cassant sa règle, journaux gardés :
- **Stand** : il s'y pose, attend 5 s, ses hélices reviennent à 1, il repart. Rare en 5 touches, car il faut deux hélices touchées deux fois. Un stand qui ne répare pas en 8 s est quitté pour l'autre.
- **Pause** : 40 s sans perdre l'adversaire, qui continue d'envoyer sa place ; temps, jauges et hélices ne changent pas.
- **Drone coincé** : cas provoqué (hélices sans effet), déclaré tombé après 3 s, il réapparaît et revole. Sans la règle, il ne repart jamais. Le blocage d'origine (graine 16) ne s'est pas reproduit en trois vols, journaux perdus aussi.

Dix duels moyens sur le bando, graines 1 à 10 :

| Version | Victoires (place 0 à place 1) | Touches | Durée | Hors de 2 à 8 touches | Drones ayant touché le décor |
|---|---|---|---|---|---|
| Avant | 5 à 5 | 29 à 34 | 20 à 71 s | 2 | non relevé ici |
| Coincé corrigé, **journaux perdus : ne prouve rien** | 6 à 4 | 45 à 28 (62 %) | 18 à 71 s | 3 | 0 |
| Avec stands et pause | 5 à 5 | 43 à 34 (56 %) | 21 à 109 s | 3 | 3 |

**Le critère des 8 touches reste manqué**, sans changement du critère ni du seuil. Dix duels ne montrent pas de différence nette entre versions. Machine chargée pendant ces vols ; aucun silence de Betaflight.

**Duel qui ne commençait pas**, trouvé à la relecture, corrigé. Essais réussis, chacun vu échouer avec l'ancienne règle, dont un vol où l'adversaire arrive 9 s après :
- Cause : la protection ne finissait que si l'arbitre avait vu le drone à moins de 2 m de son départ. L'arbitre ne regarde rien avant la première pose adverse ; un joueur déjà parti restait protégé sans fin.
- Un duel normal a fini à 0 à 0, 0 s jouée, après 8 minutes. Une place protégée tout ce temps n'a jamais été vue prête au départ : toute autre protection finit seule, en 10 s au plus. La pose adverse tardive l'explique, mais n'est **pas prouvée** pour ce duel. Une pose de plus de 200 ms pendant tout le décollage aurait le même effet, corrigé aussi.
- Règle : au début, un drone prêt compte où qu'il soit. Après une réapparition, on attend 20 s au plus de le voir au départ [supposé]. Si les deux drones ne sont pas en jeu après 60 s hors pause [supposé], le duel s'arrête et dit lequel manque.

**Rythme des images**, trouvé à la relecture, corrigé. L'arbitre jugeait à l'image les 8 derniers pas gardés : à 60 images par seconde, il en perdait un sur deux, et la jauge prenait deux fois plus de temps ; à 20, aucune touche en 40 s. Les duels ci-dessous lisaient toutes les 2 ms : ils n'en souffrent pas.
- L'arbitre est maintenant dans la boucle de simulation : chaque pas jugé une fois, 1 µs par pas (2 µs au pire centième, bando, machine chargée). Un fil à part parle à l'adversaire. Le jeu lit le résultat à son rythme.
- Essai avec le vrai Betaflight, lu toutes les 2, 16,7 et 50 ms : mêmes touches, même durée. Vu échouer avant la correction.
- Après le refus à 60 s, le vol continue : le joueur s'arme, monte et redescend. Vu échouer en laissant le refus mettre le vol en pause.

**Graine** : à graine égale, seul **l'arbitre** redonne le même résultat, si les deux drones ont exactement les mêmes poses aux mêmes pas. Deux duels volés avec la même graine diffèrent : Betaflight et l'adversaire tournent en temps réel, dans d'autres programmes.

**Vingt duels moyens dans l'arène grise**, 28/12, code 534ee7b (avant la réunion avec `main`), arène c066ff5, empreinte du paquet `b3:a1f54817f6e0…`, règles `essais/duel-arene.toml` :

| Mesure | Résultat |
|---|---|
| Duels finis | 20 sur 20, aucun à 0 s jouée, aucun silence de Betaflight |
| Victoires, touches | 9 à 11, 67 à 74 (52 % au plus) |
| Hors de 2 à 8 touches | **4, à 9 touches chacun : manqué** avec le critère d'alors ; 0 avec 2 à 9 |
| Durée de partie | 21 à 84 s, 32 s une fois sur deux |
| Avant que l'un des deux ait l'autre dans son image | 7 s une fois sur deux ; 24 et 53 s dans les deux plus lents |
| Chocs de plus de 2 m/s, réapparitions | aucun ; un seul contact avec le décor |

- Les obstacles gardent leur hauteur : les baisser raccourcirait encore des duels déjà courts.
- Une touche toutes les 5 s de partie en moyenne, pour 15 à 60 s visées avec un joueur (lot J).
- Sur le bando, un duel dans chaque sens : le bon bat le débutant 5 à 1, puis 5 à 0.

**Pourquoi 9 touches** : le compte est juste, c'est la limite qui est mal posée.
- [Vérifié] Dans les vingt journaux, le score est le nombre de touches écrites, et deux touches du même tireur sont à 1,8 s l'une de l'autre au moins : recharge et jauge comprises, rien n'est compté deux fois.
- Le duel s'arrête à 5 touches. Un duel fini à 5 contre 4 en compte donc 9 : la règle le permet, le critère le refuse. Les quatre duels hors critère sont tous à 5 contre 4.
- [Calculé] Entre deux pilotes de même force, un duel qui va à 5 touches finit à 5 contre 4 dans 27 % des cas (70 sur 256), soit 5 ou 6 sur vingt ; vu : 4. Le critère ne peut presque jamais être tenu par vingt duels équilibrés joués jusqu'à 5 touches.
- Il ne tiendrait que si les trois minutes arrêtaient souvent le duel avant : c'est sans doute ce qu'attendait la conception, avec des touches plus rares.
- **Décidé par l'utilisateur, 28/12 (décision 81)** : le critère devient 2 à 9 touches. Les séries d'avant gardent leur résultat : ces quatre duels étaient hors du critère d'alors.
- La série ci-dessus ne compte plus : elle date d'avant l'arbitre à chaque pas et d'avant le béton et le filet de l'arène. À refaire.

**Série qui compte**, vingt duels moyens, 28/12, code d2be5f7 (arbitre à chaque pas), arène en béton et filet, empreinte `b3:4e4a72a67a39…`, graines 1 à 20 :

| Mesure | Résultat |
|---|---|
| Touches par duel | 5 à 9 : **critère de 2 à 9 tenu** ; trois duels à 9 |
| Part du meilleur camp | 77 touches sur 145, **53 %, pour 65 permis : tenu** |
| Duels finis, victoires | 20 sur 20 ; 12 à 8 |
| Durée de partie | 22 à 97 s, 33 s une fois sur deux |
| Avant la première image de l'autre | 7,3 s une fois sur deux ; 24 et 53 s au pire |
| Touche subie par l'autre programme | 14 ms au plus, pour 20 permis |
| Chocs de plus de 2 m/s | un, à 2,9 m/s |
| Silences de Betaflight | un dans chacun des duels 18, 19 et 20, pendant des compilations sur la même machine ; les trois duels sont comptés |

**Règle du drone posé, et nouveau pilote**, 28/12, mode `duel-ordinateur` de l'arène, pilotes moyens, graines 1 à 20. « Seule » : `duel-jeu` 5a8c05b. « Pilote » : la même, réunie avec le pilote de `pilote-visee` (même code que 17a163e) (il tourne moins vite quand il corrige vers le bas) :

| Mesure | Seule | Pilote |
|---|---|---|
| Duels finis, victoires | 20 sur 20 ; 13 à 7 | 20 sur 20 ; 12 à 8 |
| Touches par duel | 6 à 9, 7 une fois sur deux : **tenu** | 5 à 9, 8 une fois sur deux : **tenu** |
| Touches par joueur, meilleur camp | 79 à 67, 54 % : **tenu** | 87 à 71, 55 % : **tenu** |
| Durée de partie | 26 à 130 s, 34,5 s une fois sur deux | 23 à 114 s, 37 s une fois sur deux |
| Chocs de plus de 2 m/s | 0 | 1 |
| Renversements, réapparitions, points d'inactivité | 0 | 0 |
| Touche subie par l'autre programme | 14 ms au plus | 14 ms au plus |
| Silences de Betaflight, joueur seul | 0 | 2 (graines 8 et 20), duels finis et comptés |
| Charge de la machine, 24 cœurs | 11 puis 17 en moyenne | 22 en moyenne, 32 au plus |

- Aucune différence qui dépasse le hasard : deux duels de même graine diffèrent déjà entre eux. Le nouveau pilote ne gêne pas le duel, et ne l'améliore pas de façon visible. Le pilote n'est jamais pénalisé par la règle du drone posé.
- Graines 18, 19 et 20 rejouées, un duel à la fois : « seule » 2 à 5, 3 à 5, 4 à 5 ; « pilote » 5 à 0, 5 à 0, 0 à 5. Aucun silence, aucun choc. Côté « pilote », un camp a 67 % des touches pour 65 permis : le script le refuse, mais trois duels ne suffisent pas pour ce critère, écrit pour vingt.

**Délai d'une touche** : 24 ms vus à la relecture, machine au repos, pour 20 permis. Seuil inchangé ; à mesurer de nouveau, avec le délai médian.

## Lot J : duel jouable (`drone-cabi`, `Plugins/`)
- [x] API C 26 : `load_mode` d'un duel, `add_opponent` avec son cône, `get_duel` (deux places, jauges, stands, direction du tir, résultat), événement 20. Unreal ne calcule aucun angle. Caméra à l'inclinaison du mode dans `get_vehicle`. Un duel impossible, ou un adversaire qui ne démarre pas, est dit en une phrase et le vol continue. Essai C avec le vrai Betaflight ; neuf règles cassées, neuf vues échouer.
- [x] Contenu de base 1.9.0 : arène et mode `duel-ordinateur`.
- [x] **Rester posé n'est plus un abri** (décision 84), règle de `drone-rules`, la même pour les deux places :
  - posé = contact, ou décor à moins de 0,5 m dessous, et moins de 0,5 m/s ; toit et obstacle compris ;
  - prévenu à 5 s ; à 10 s un point à l'autre, puis un toutes les 10 s ; aucune hélice bridée, le temps continue. Durées et seuils dans le fichier du mode, table `[idle]`, tous [supposé] ;
  - un saut de moins de 1 s arrête le compte sans l'effacer ; dès 1 s en vol, il repart de zéro. Aucun point n'est donc perdu en l'air ;
  - protection, réparation en cours, pause, silence de Betaflight et adversaire muet n'y comptent pas ;
  - points d'inactivité comptés à part des touches (`idle_points`). La fin à 5 réunit les deux ; à égalité, les vraies touches décident, puis les réapparitions. Le critère « 2 à 9 touches » ne compte que les touches.
  - Treize règles cassées une à une, treize vues échouer. **Reste** : la série de vingt duels à refaire avec cette règle, mêmes seuils ; dire si le pilote est pénalisé.
- Pourquoi le vrai adversaire touche peu un joueur posé : il patrouille au hasard et le départ est abrité ; sa caméra est relevée de 10° et il reste à 1,8 m du sol au moins, donc il ne vise le sol qu'en avançant, par passages courts [lu dans le code et une trace].
- [x] Compilée et essayée dans Unreal le 28/12/2026 (`DroneDuel.cpp`, essai `DroneSim.Duel`, captures relues). Image : réticule central, jauge autour, contour de l'adversaire **seulement** s'il est visible, direction du tir pendant 1 s, quatre hélices « bridées », stands, temps, score. Couleur **et** forme. Français et anglais.
  - Un tir manqué n'a pas d'événement : l'arc redescend, c'est tout. Faisceau, croix verte et phrase n'existent que pour une touche annoncée par Rust ; une touche subie montre un faisceau rouge et une flèche.
  - Baisser l'interrupteur après une chute demande le nouveau drone, comme dans les autres modes ; l'arbitre accepte ou non.
- [x] Relecture de la 125 : à la fin du duel, l'adversaire et son Betaflight s'arrêtent, et les hélices du joueur redeviennent normales ; `relaunch` refusé pendant un duel ; duel fermé en cours de partie sans programme oublié.
- [x] Relecture de 47ef435, chaque règle vue échouer :
  - joueur ou ordinateur arrêté contre le décor, penché de plus de 25° (Betaflight refuse alors d'armer) : tombé après 3 s, même sans choc ; il repart comme après une chute ;
  - le choc de l'ancien drone, tombé près du nouveau départ, n'est plus gardé par le nouveau ;
  - toute fin de duel débride les hélices du joueur : gagné, refusé en pleine partie ou quitté ;
  - la date de chaque silence de Betaflight est écrite dans le résultat, pour le joueur seul.
- [ ] Caméra à l'inclinaison et au champ du drone, réglages du pilote ignorés pendant un duel (compilé, essayé) ; reste à mesurer : même valeur que l'arbitre, vérifiée par une image : la cible au centre est à 0,5° près sur l'axe.
- [x] Compilé et essayé dans Unreal (essai `DroneUi.Duel`). Menu : niveau, cône, réglage des chocs (« Réaliste » par défaut). Raison claire si le duel est indisponible (autre carte, météo, drone). Revanche dans la pause, comme pour la course.
- [ ] Sons créés pour le projet ou CC0, origine écrite.
- [ ] Acceptation : duel automatique entier dans Unreal, règle de cadence du lot M de la course tenue, images relues.
  - Fait : `scripts/unreal.sh essai-duel`, deux duels entiers perdus 3 à 5 (touches 3 à 4, un point d'inactivité : le pilote d'essai se pose exprès), images relues. Corrigé d'après elles : faisceau qui couvrait le bas de l'écran, flèche rayée.
  - Reste : la cadence n'est pas mesurée. Corrigé ensuite : étiquettes hors du viseur et des phrases, adversaire en volume (corps, bras, moteurs, hélices, caméra blanche à l'avant), bouton de la revanche écrit à la fin, en course aussi.
- [ ] **Essai de l'utilisateur** : dix duels à la manette, en acro. Accepté si une touche arrive toutes les 15 à 60 s. Sinon, changer dans l'ordre : caméra jusqu'à 20°, cône, arène ; et l'écrire.

## Combien d'adversaires ?
Trois au plus sur la machine, pour tous les modes. Le duel, lui, garde deux places : **un seul** adversaire. Une mêlée à trois ou quatre changerait score, stands et équilibre : autre conception.

## Relectures
Une après L et R ; une après P0 ; une après S (d'abord : adversaire planté) ; une après J.

## Risques
| Risque | Réponse |
|---|---|
| Le pilote ne sait pas viser en acro | P0 avant tout le reste du pilote |
| Duel trop lent à 10° | Décision 17 : 20° permis après l'essai |
| Pose adverse un peu ancienne | Elle ne sert que jeune ; l'essai mesure son âge |
| L'arène demande `map-core` | Essais du pilote sur un décor de code ; accord de simu-card |

## Choix à valider
1. Un seul arbitre, dans le programme du jeu, sur l'horloge du joueur.
2. Adversaire planté : duel sans résultat, ni victoire ni défaite.
3. Sans droit au temps réel : duel indisponible, pas de vol enregistré.
4. Un seul adversaire en duel ; la limite de trois reste pour la course.
5. P0 peut arrêter le travail : seuils écrits ici, avant l'essai.
