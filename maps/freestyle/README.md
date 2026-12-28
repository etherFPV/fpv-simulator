# Cartes de freestyle

## bando-freestyle
Publiée en 1.0.0 dans l'extension `extensions/etherfpv.plein-air`, avec les ambiances « couvert » et « soir ».

**Volée sans affichage seulement, jamais dans Unreal ni par un pilote.** Décollage, tour entier par les 12 ouvertures et trous de dalle prévus, retour au départ, sans posé : 36 vols sur 36 sans choc le 28/12/2026 (24 à 100 % de la vitesse estimée, 12 à 70 %), drone non calé, écart au tracé 0,85 m au plus. Le décor est celui du paquet publié : `drone-headless parcours maps/freestyle/bando-freestyle-course.json --dans etherfpv.plein-air/bando-freestyle`. Déclarée en vol libre : `drone-map check` (règles 1.0.0, `5inch-6s`) ne signale aucun problème pour le départ, le relief et les câbles. Il ne juge pas l'intérêt du vol.

 Bâtiment abandonné en ruine pour un 5 pouces, sans parcours imposé, 160 × 125 m.

- **Usine** : 8 × 5 travées de 6 m, 6 étages, toit à 21 m. Angle sud-est effondré en terrasses, petit angle sud-ouest et haut de la façade nord tombés, 22 brèches et 13 murs cassés à mi-hauteur.
- **Tour** creuse carrée, 35 m : plongée par le sommet brisé, sortie en bas à partir du premier étage.
- **Halle** basse, 7 m : toit en partie tombé, grandes portes.
- **Autour** : portique de levage, réservoir sur pieds, deux poteaux, deux pans de mur percés.
- **Départ** : à l'ouest, face à une ouverture de 2,4 m, 24 m libres devant.

- **Rez-de-chaussée** : dalle de béton dans les trois bâtiments, ajoutée le 28/12/2026. Tour entier volé à nouveau avec elle : 6 vols sur 6 sans choc, à 100 % de la vitesse estimée.

### Mesures, sur la forme seule
| Critère | Voulu | Obtenu |
|---|---|---|
| Puits de 3 dalles ou plus | 2 | 3, dont un de 6 dalles ouvert sur le ciel |
| Boucles fenêtre, trou, fenêtre | 4 | 25 |
| Objets isolés à contourner | 4 | 6 |
| Objets | 5 000 au plus | 1 202, et 33 segments de câble |
| Ouvertures difficiles, 1,2 à 1,5 m | 15 % (supposé) | **environ 2 %** : à compléter quand le générateur saura régler les tailles |

Critères, origine des valeurs et sources : `docs/etudes/2026-12-27-criteres-bando-freestyle.md`. Les seuils y sont publiés, calculés ou **supposés**.

### Retouches, par nom
| Nom | Raison |
|---|---|
| `effondre`, `moignon` | Angles effondrés, de haut en bas, avec tout ce qui reposait dessus ; restes de poteaux |
| `breche` | Murs ouverts jusqu'en haut, de 2,6 à 4,9 m de large |
| `mur-casse` | Murs brisés à mi-hauteur : on passe au-dessus |
| `fenetre-2m40`, `-1m80`, `-1m25`, `-0m90` | Quatre tailles de fenêtre, percées dans des murs pleins |
| `tour-sommet`, `tour-pied` | Sommet brisé, pied ouvert sur les quatre côtés |
| `halle-toit`, `halle-porte` | Toit tombé, grandes ouvertures |
| `levage`, `reservoir`, `poteau`, `pan-de-mur` | Objets isolés à contourner ou à traverser |
| `grand-trou` | Dalle du premier étage tombée sur deux travées, avec ses tuyaux : le trou du parcours |
| `gravats`, `dalle-tombee` | Huit gros morceaux et dix grandes dalles couchées, pas de tas de petits objets |

Le tirage 133 a été choisi parmi 160 : il donne les puits et les boucles sans retouche.

### Manques du générateur
Bords de murs cassés irréguliers, dalles inclinées, tailles d'ouverture réglables, tour ronde.

## bando-freestyle-course
Même décor, avec un parcours de 11 portiques, profil expert. `drone-map check` (règles 1.0.0, `5inch-6s` non calé) : aucun problème ; 573 m et 38 s par tour, estimés.

**À 100 % de la vitesse estimée : 34 vols du tour entier sans choc sur 36, drone non calé.** Un premier essai en a réussi 12 sur 12 ; une relecture indépendante, machine chargée, 22 sur 24. Vols de `drone-headless parcours` avec Betaflight, un tour, 38,4 s, jamais dans Unreal ni par un pilote. Le pilote d'essai a changé le 28/12/2026, pas le contrôle : l'ancien, limité à 60° d'inclinaison, touchait la tour à 85 % et 100 %.

**Limite connue** : au trou de dalle, l'écart au tracé atteint 0,8 m pour 0,4 m de marge contrôlée, et le pilote d'essai y touche parfois : 2 vols sur 24 à la relecture, à 3,0 et 4,6 m/s. Le passage est à élargir avant que la carte entre dans le catalogue du jeu. Détail et anciens résultats dans `essais-tour/`.

Fenêtre ouest, rez-de-chaussée, sortie est, montée, **plongée de 30 m dans la tour**, halle, sous le réservoir, pan de mur percé, portique de levage, fenêtre du deuxième étage, **trou de dalle**, sortie nord par le premier étage.

### Trou de dalle, élargi le 28/12/2026
Avec le nouveau pilote d'essai, 2 vols sur 24 à 100 % ont touché le bord du trou, à 3,0 et 4,6 m/s (mesure de la demande 55). Cause : l'ancien tracé descendait dans une seule travée, et demandait une poussée vers le bas juste avant le trou. Le contrôle ne compte pas le temps qu'il faut au drone pour se retourner.

| | Avant | Maintenant |
|---|---|---|
| Longueur du trou | 5,2 m | 12 m |
| Poussée verticale la plus faible demandée au passage [calculé] | -0,5 g | +0,45 g |
| Obstacle le plus proche du centre du drone [calculé] | 0,67 m | 0,75 m |
| Tour estimé | 38,4 s | 38,4 s |

Critère fixé avant les vols : 24 vols sur 24 sans choc à 100 %, et un écart au tracé de 0,40 m au plus au passage du trou (marge du profil expert), mesuré entre 58 et 74 m au nord. **Il n'est pas tenu** : aucun choc, mais 6 vols sur 24 dépassent 0,40 m. La carte n'entre pas dans le catalogue.

**Hors de cette zone** : les plus grands écarts du tour ne sont pas au trou, mais à la sortie `p11-breche-nord`, vers 80 à 82 m au nord, avec ou sans dalle au rez-de-chaussée. Vu à la relecture du 28/12/2026 sur 24 vols, sans choc ; ce critère ne les compte pas.

Vols du 28/12/2026, `5inch-6s` non calé, un tour, par paires lancées ensemble :

| | Ancien tracé | Nouveau tracé |
|---|---|---|
| Vols sans choc | 21 sur 24 | 24 sur 24 |
| Écart au trou, médiane | 0,49 m | 0,27 m |
| Écart au trou, du meilleur au pire | 0,30 à 0,90 m | 0,07 à 0,58 m |
| Vols à 0,40 m ou moins | 7 | 18 |

L'écart de l'ancien tracé est sous-estimé : il n'est plus mesuré après le choc, dans ses trois vols en échec. Le nouveau s'écarte moins dans 22 paires sur 24.

**Où l'écart commence** : sur 12 vols enregistrés en plus, tous sans choc, le mouvement est le même jusqu'à 67 m au nord. Dans le pire vol, le drone se retourne alors sur le dos, accélère de 15 à 19 m/s et sort 0,5 m trop bas ; dans le meilleur, il reste incliné vers l'avant.

**Une reprise essayée, pas gardée** : deux points de passage au lieu d'un, `c09-trou` à 63 m au nord et 7,63 m de haut, puis un second à 69 m et 6,68 m. La poussée la plus faible demandée passait de 0,45 à 0,62 g [calculé]. Série neuve de 24 vols, même critère : aucun choc, mais 9 vols au-dessus de 0,40 m, de 0,07 à 0,58 m, médiane 0,22 m. L'explication essayée, une direction visée qui devient instable quand peu de force est demandée, n'est donc pas démontrée : demander un peu plus de force n'a pas suffi. Reste à trouver si la limite vient du tracé ou du pilote d'essai.

Les vols et la limite décrits plus haut datent de l'ancien trou.

Le décor est recopié : toute retouche de `bando-freestyle` est à reporter ici.
