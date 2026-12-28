# Poursuite en forêt, plan

**But** : le joueur suit un drone de tête entre les arbres, contre l'ordinateur, sans réseau. Étape F3 de `2026-12-27-carte-poursuite-foret-design.md`, règles et seuils de `2026-12-27-complement-poursuite-foret-design.md`, décision 22.

**À faire avant le duel laser** : pas de second Betaflight, tracé et forêt déjà là ; deux de ses pièces (lot C) servent au duel.

Lu dans `groupe-2` 273bc4e. Rien n'a été compilé ni mesuré pour ce plan.

## Règles communes
- Rust décide, Unreal affiche. `drone-rules` : ni horloge, ni fichier, ni allocation dans un pas.
- Sans ce mode, rien ne change : mêmes états au bit près, mêmes journaux.
- Partie non classée. Aucune accélération cachée du drone de tête.
- Drone, feux, sons et textes du projet. Aucun nom, son, musique ni véhicule de film ; mots refusés : section 6 du complément.
- Chaque essai est vu échouer une fois, en cassant la règle citée. Avec Betaflight : `#[ignore]`.

## Ce qui sert tel quel
- `map_format::Trace` : approche, points, courbure, distance, vitesse ; `ContentCatalog::trace` contrôle carte et drone.
- `Track` (pilote Acro), `drone-headless parcours`, la carte `boucle-du-club` (196 m, déjà volée 4 fois sur 4).
- `Game` : temps de jeu, chocs, événements, rejeu ; `Session::ghost` : pose calculée au même instant que l'image.
- Dégâts réalistes.

## Écarts entre conception et code
| Conception | Code | Correction la plus petite |
|---|---|---|
| Limites standard et expert dans le tracé | Une seule vitesse, celle du profil de la carte | Les calculer depuis la courbure ; format inchangé |
| Places de reprise écrites à la publication | Absentes du tracé | Les calculer **au chargement**, depuis le tracé et le décor |
| Réapparition ailleurs qu'au départ | `Sim::reset` ne connaît que `config.start` | Commande `ResetTo(Pose)`, écrite au journal |
| Rayon dans le décor | Dans `map-check` seulement | `World::ray` dans `drone-core` |
| Chute : contact et moins de 0,1 m/s pendant 1 s | `Game` ne réagit qu'interrupteur baissé | Compteur propre à la poursuite |
| Pilote qui poursuit | `Track` : allure fixée au départ | `Track::set_pace` |
| Carte de forêt dans le jeu | Hors de `etherfpv.base`, sans tracé livré | Essais depuis le document ; livraison au lot J |

## Lots
| Lot | Contenu | `drone-cabi` ou `Plugins/` | Attend |
|---|---|---|---|
| **T** | Drone de tête | non | **rien** |
| **C** | Rayon, réapparition ailleurs | non | **rien** |
| **R** | Règles de la partie | non | T |
| **V** | Pilote qui poursuit, vols | non | C, R |
| **J** | Partie jouable | **oui** | V ; branche libre |
| **F** | Réglage en forêt | oui | J ; étape F2 pour le feuillage |

T et C en parallèle, une branche chacun.

## Lot T : drone de tête (`drone-rules/src/lead.rs`)
Une pose, sans physique : fonction pure du temps de jeu écoulé depuis son départ. Le nombre d'images ne peut donc rien y changer.

- [x] **Limite en virage** : la force ressentie reste sous `f` (2 g en standard, 5 g en expert). Avec `κ` la courbure, `κz` sa part verticale : `v² = (−g·κz + √(g²·κz² + |κ|²·(f²−1)·g²)) / |κ|²`. Contrôle : 11,5 m de rayon donnent 14 m/s en standard, 4,1 m en expert.
- [x] **Vitesse** : la plus petite entre celle du niveau et 70 % de cette limite ; puis 4 m/s² au plus, freinage anticipé.
- [x] **Place** : distance le long de l'approche puis de la boucle, calculée d'avance dans une table.
- [x] **Attitude** : le haut suit accélération plus gravité, le nez suit le tracé, moyenne sur 0,1 s.
- [x] **Départ** : immobile 10 m devant ; après un décollage ou une reprise, il part quand le joueur a avancé de 2 m le long du tracé, ou 10 s après le décollage [supposé] ; les 90 s partent avec lui.

Niveaux [supposé] : facile 8 m/s, standard, 3 reprises ; normal 11 m/s, standard, 1 ; expert : 110 % de la plus grande vitesse du tracé, 25 m/s au plus (14 au départ, voir lot V), expert, 0.

| Essai | Seuil | Échoue si |
|---|---|---|
| 3 tours, chaque niveau, `boucle-du-club` et `bando` | à 1 cm du tracé au plus ; vitesse et 4 m/s² jamais dépassées | le freinage n'est pas anticipé |
| Virages de 11,5 et 4,1 m de rayon | 14 m/s à 1 % près | le profil est ignoré |
| Poses lues à 30, 60 et 144 images/s | égales au bit près aux mêmes instants | la pose dépend de l'appel précédent |
| Vue depuis 10 m derrière, sur `boucle-du-club` (après C) | visible 60 % du temps au moins, jamais caché plus de 1,5 s. Mesuré : 100 %, **sans feuillage**, à refaire avec lui (lot F) | — ; manqué : l'écrire et revoir la carte, pas le seuil |

## Lot C : pièces communes avec le duel
- [x] `World::ray(depuis, vers) -> Option<distance>` : premier obstacle, câbles et sol plan compris, sans allocation.
- [x] `SimCommand::ResetTo(Pose)` : même suite que `Reset`, autre place. État devenu impossible : toujours le départ de la carte.
- [x] Journal : nouvel enregistrement ; un ancien journal se rejoue sans changement.

| Essai | Seuil |
|---|---|
| Même rayon dans `World` et dans `map-check`, 10 000 tirages sur `bando` | même distance à 1 mm près |
| Deux rayons par pas, plus grande carte | p99 sous 10 µs, dans `scripts/mesurer.sh` |
| `ResetTo`, vol, rejeu et reprise au milieu | mêmes états au bit près ; échoue si la place n'est pas au journal |
| Réapparition ailleurs avec le vrai Betaflight, `#[ignore]` | arme et décolle ensuite |

## Lot R : règles (`drone-rules/src/chase.rs`)
`Chase` vit dans `Game`, comme une leçon : `GameView::chase` le montre, le genre reste « vol libre » pour l'API C actuelle.

- [x] **Place du joueur** : cherchée de proche en proche sur les segments du tracé ; elle bouge au plus de 3 fois son déplacement. À plus de 5 m, elle se fige jusqu'au retour près de ce point.
- [x] **Écart** : distance le long du tracé, tours additionnés ; négatif devant le drone de tête.
- [x] **Victoire** : 20 s entre 0 et 15 m. Au-delà, retour à zéro ; devant ou hors du tracé, simple arrêt. Rien ne compte avant que le drone de tête atteigne sa première vitesse prévue.
- [x] **Défaite** : plus de 40 m pendant 5 s, 90 s de vol, ou chute sans reprise. Victoire et choc au même pas : victoire.
- [x] **Portiques** : dans l'ordre, comme en course. Un portique manqué arrête le compteur de victoire jusqu'à son passage [supposé].
- [x] **Chute** : après un choc, désarmé, ou en contact sous 0,1 m/s pendant 1 s ; ou demande du joueur.
- [x] **Reprise** : `Request::Again`, dernière place franchie, drone de tête 10 m devant, compteur à zéro. Les 90 s s'arrêtent de la chute au nouveau départ du drone de tête. Une place n'est prise que si tous les portiques qu'elle compte comme passés le sont.
- [x] **Places de reprise** (`drone-runtime`, au chargement) : une tous les 30 m environ, sol plat et libre sur 1 m, à 5 m du tracé au plus. Sol non convenable : omise. Le départ en est toujours une.
- [ ] **Mode** : fichier de genre `chase`, valeurs de la partie dedans. Carte sans tracé : mode refusé, raison donnée.

| Essai | Seuil |
|---|---|
| Joueur immobile au centre de la boucle | jamais de victoire ; défaite |
| Il quitte le tracé de plus de 5 m et coupe 30 m | aucun gain ; échoue si l'on prend le point le plus proche de tout le tracé |
| Il suit la boucle 1 m à l'intérieur, 3 tours | place à moins de 1,5 m de lui |
| Boucle en huit ; joueur à l'envers | aucun saut au croisement ; l'écart grandit |
| 14,9 m pendant 20 s ; 15,1 m ; 19,9 s seulement | victoire ; non ; non |
| 40,1 m pendant 4,9 s, puis 5 s | rien ; défaite |
| Pause de 10 s et silence de Betaflight | ni compteur, ni drone de tête n'avancent |
| Rejeu d'une partie avec une reprise | mêmes événements, mêmes dates ; aussi pour chaque partie volée avec Betaflight |

## Lot V : pilote qui poursuit
- [x] `Track::set_pace` : multiplie vitesse prévue et accélération le long du tracé (au carré), sans refaire le chemin. Allure constante : manches identiques au bit près à aujourd'hui.
- [x] Poursuivant : vise 8 m d'écart, corrige l'allure entre 0,3 et 1 ; il voit l'écart avec le retard de réaction du joueur. Ce retard ne touche jamais la stabilisation [supposé].
- [x] `drone-headless poursuite CARTE.json --niveau N --graine N` : partie entière, vrai Betaflight, drone `5inch-6s` non calé. Reprises et résultat affichés.
- [x] `scripts/poursuites.sh`, commande à part, 6 vols au plus ensemble.

- [x] Fautes d'un joueur (`drone-pilot/src/player.rs`), tirées de la graine et **communes aux trois niveaux** : seul le niveau change. `--niveau places` demande une reprise à chaque place, sans faute.

| Faute [supposé], fixée avant les vols | Valeur |
|---|---|
| Réaction | 0,25 à 0,6 s |
| Départ après le décollage | 0,2 à 1,5 s plus tard |
| Tremblement des manches et des gaz | 3 % de la course au plus, de 0,7 à 3 Hz |
| Virage trop large, 7 tours sur 10 | 0,5 à 2 m vers l'extérieur sur 20 m, 40 % de vitesse en moins ; entre deux portiques |

**Mesuré le 28/12, pilote sans faute, bando** : 20 victoires sur 20 à chaque niveau, écart médian 7,9 à 8,0 m. Les 20 vols étaient presque les mêmes (0,03 mm d'écart entre deux graines) : cela vaut une partie par niveau. Critère « expert moins souvent gagné » : **manqué**.

**Si l'expert reste aussi facile avec ces fautes** : durcir le drone de tête, jamais les fautes ni le critère. Un seul changement à la fois, écrit ici avec sa valeur avant de revoler : d'abord la vitesse, puis la distance de perte (40 m), puis le temps permis (90 s).

**Mesuré le 28/12, avec les fautes** (20 parties par case ; silences de Betaflight non relevés dans ces vols) :

| Victoires | Facile | Normal | Expert |
|---|---|---|---|
| Bando | 20 | 20 | **20 : critère manqué** |
| Forêt | 20 | 20 | 5 |

Cause : à 14 m/s, le tour de l'expert prend le temps prévu par le tracé en forêt (100 %), mais reste à 94 % au bando, dont le tracé va jusqu'à 15 m/s. Le poursuivant garde donc de quoi se rattraper.

**Changement 1, vitesse, écrit avant de revoler** : l'expert vole à la vitesse la plus grande du tracé de la carte, 25 m/s au plus. Forêt : 14 m/s, inchangé ; bando : 15 m/s (101 % calculés). La conception prévoyait déjà 14 et 25 m/s selon la carte. Monter la vitesse partout rendrait la forêt impossible à gagner (107 % à 15 m/s). Facile et normal inchangés. Accepté si l'expert se gagne moins souvent que le facile, mais au moins une fois sur chaque carte.

**Mesuré ensuite** : expert gagné 5 fois sur 20 au bando et 5 fois sur 20 en forêt, avec les mêmes graines. Critère tenu sur les deux cartes ; les distances et le temps permis ne changent pas. Série du bando refaite avec relevé des silences : encore 5 sur 20, dont 2 parties avec un silence, sans valeur.

**Défaut trouvé à la relecture** : en expert, les cinq mêmes graines gagnaient sur les deux cartes, et partir plus de 0,9 s en retard perdait toujours. Le résultat mesurait surtout le retard au départ, pas la poursuite.

**Changement 2, départ, écrit avant de revoler** : le drone de tête part à la ligne, 2 m après la place de départ, ou après 10 s (lot T). Le retard du joueur ne coûte donc plus rien. Le pilote d'essai peut aussi dépasser de 10 % la vitesse du tracé pour se rattraper [supposé], la même valeur aux trois niveaux : à 100 %, il ne pouvait que perdre du terrain sur l'expert. Critères inchangés : facile, 18 victoires sur 20 au moins ; expert, moins souvent gagné que le facile, et au moins une fois sur chaque carte. Chaque partie est aussi rejouée depuis son journal : mêmes événements, aux mêmes pas, même résultat.

**Mesuré avec le changement 2** : expert gagné 20 fois sur 20 sur les deux cartes (une partie de la forêt avec un silence de Betaflight, sans valeur). Critère **manqué** : la difficulté venait du retard au départ, et de la pointe du pilote.

**Changement 3, vitesse, écrit avant de revoler** : en expert, le drone de tête peut dépasser de 10 % la plus grande vitesse du tracé, 25 m/s au plus : 16,5 m/s au bando, 15,4 m/s en forêt. C'est la pointe du pilote d'essai : ce qu'il perd dans un virage trop large, il ne le regagne pas en ligne droite. Les virages restent à 70 % de la limite de 5 g. Facile et normal inchangés, mêmes critères.

**Mesuré avec le changement 3** (20 parties par case, chacune rejouée à l'identique depuis son journal) :

| Victoires | Facile | Normal | Expert |
|---|---|---|---|
| Bando | 20 | 20 | 10 |
| Forêt | 20 | 20 | 12, dont 4 parties perdues par chute |

Critère **tenu** sur les deux cartes. Le retard au départ ne décide plus : les dix graines les plus rapides et les dix plus lentes gagnent autant (5 et 5, puis 6 et 6). En forêt, 3 parties expert et 4 faciles ont eu un silence de Betaflight, sur machine chargée : sans valeur seules ; sans elles, l'expert gagne 11 fois sur 17.

**Contrôle des graines corrigé** : il comparait un résumé arrondi à 10 cm, et disait « pareilles » des parties faciles qui diffèrent. Il compare maintenant la marge à chaque portique, au centimètre. Contre-épreuve : quatre vols de même graine donnent la même signature. Seuil inchangé, la moitié au moins : 14 à 20 parties différentes sur 20.

**Limites relevées à la relecture (28/12)** :
- les 22 victoires de l'expert (10 et 12) viennent toutes de la première poursuite : aucun joueur distancé ne s'est rattrapé. En expert, une seule faute décide donc souvent de la partie ;
- en forêt, trois des quatre chutes de l'expert touchent le même arbre (`bois/29_27`) : elles disent autant sur cet arbre que sur le niveau ;
- un centimètre d'écart à un portique suffit pour que le contrôle des graines dise « différentes » : il prouve que les vols ne sont pas copiés, pas que les parties se jouent autrement ;
- une partie où personne ne décolle attend sans fin : le temps permis ne part qu'après le décollage.

**À proposer plus tard, non codé** : un drone de tête qui ralentit un peu quand il est loin devant, pour qu'un retard puisse se rattraper. Son allure dépendrait alors du joueur, ce qu'elle ne fait pas aujourd'hui : règle et critère à écrire avant.

**La difficulté pour une personne n'est pas établie.** Ces victoires sont celles d'un pilote automatique aux fautes supposées : elles classent les niveaux entre eux, rien de plus. Seules les parties du lot F le diront.

| Essai, bando puis `boucle-du-club` | Seuil |
|---|---|
| Deux graines | deux vols différents ; `poursuites.sh` échoue si moins de la moitié des parties diffèrent |
| 20 parties par niveau, mêmes graines | facile : 18 victoires au moins ; expert : moins qu'en facile |
| Frôlement, puis hélice perdue | le vol continue ; chute reconnue, reprise |
| Chaque place de reprise | décollage sans contact, en vol moins de 5 s après la demande |

Seuil manqué : corriger le pilote, durcir le drone de tête (un changement à la fois, écrit ici avant de revoler), ou écrire la limite. Le seuil ne bouge pas.

## Lot J : partie jouable (`drone-cabi`, `Plugins/`)
- [ ] API, prochain numéro libre : lancer le mode, état (`écart`, zone, temps tenu, temps restant, reprises, résultat), pose du drone de tête avec le même retard que l'image, demande de reprise.
- [ ] Drone de tête : quadrimoteur du projet, deux feux arrière, transparent à moins de 3 m, sans collision.
- [ ] Écran : jauge à trois zones, couleur **et** signe ; repère si le drone est caché plus de 0,5 s, sauf en expert (`World::ray`). Reprises et résultat en clair.
- [ ] Menu : carte avec tracé seulement, niveau, « Encore ». Avertir si le drone est trop lent pour le niveau.
- [ ] Livrer carte de forêt et tracés dans `etherfpv.base`, une fois le tracé du lot T de la course scellé.
- [ ] Acceptation : partie automatique entière dans Unreal, images relues ; textes, noms de fichiers et sons sans aucun mot refusé ; origine de chaque son écrite.

**Première version jouable : fin de J, sur le bando.**

## Lot F : réglage
- [ ] Dix parties de l'utilisateur en normal : accepté s'il en gagne 3 à 7. Sinon, changer la vitesse avant les distances, et l'écrire.
- [ ] Avec le feuillage de F2 : refaire l'essai de vue.

## « Un adversaire planté ne touche pas le joueur »
Le drone de tête n'est pas un programme et n'a pas de Betaflight : il ne peut ni planter, ni s'écraser. Un tracé abîmé est refusé **avant** le départ. Essai : tracé tronqué ou d'une autre carte, le mode est refusé et le vol libre reste possible.

La limite de trois adversaires n'est donc pas entamée ; des concurrents dans la même poursuite ne sont pas prévus.

## Relectures
Une après T, C et R ; une après V ; une après J.

## Risques
| Risque | Réponse |
|---|---|
| Drone de tête trop facile à tenir en ligne | Essai jouable ; vitesse d'abord |
| Trop souvent caché entre les troncs | Essai de vue dès C, avant toute image |
| Le tracé n'a de vitesses que pour un drone | La limite de virage ne dépend pas du drone ; avertissement s'il est trop lent |

## Choix à valider
1. Poursuite avant duel.
2. Places de reprise calculées au chargement, et non à la publication : ni format, ni `map-cli` modifiés. Contre : une carte ne les montre pas à son auteur.
3. Limites de virage calculées depuis la courbure, au lieu d'être écrites dans le tracé.
4. Un seul drone de tête, aucun concurrent.
5. Portique manqué : le compteur de victoire attend.
