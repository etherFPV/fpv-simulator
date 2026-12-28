# Entrées de la tour : essais de vol

Tracés que `drone-map check` accepte. Chaque fichier est le bloc `course` d'une carte : le mettre à la place de celui de `../bando-freestyle-course.json`, tout le reste est identique. Le tracé b est celui de cette carte.

**Le pilote d'essai a changé le 28/12/2026 ; le contrôle, lui, n'a pas changé.** Les deux séries ci-dessous ne se comparent donc pas comme deux cartes différentes, mais comme deux pilotes.

## Cause des chocs dans la tour
L'ancien pilote volait en mode Angle, limité à 60°. À 100 %, le tracé demande jusqu'à 3,7 g vers le bas au sommet, puis 3,5 g de côté : il faut se retourner. L'écart naissait là, au-dessus de la tour, et atteignait 4 à 5 m dans la plongée. Le nouveau vole en mode Acro, s'incline en avance et compense la traînée.

## Nouveau pilote, 28/12/2026
`5inch-6s` non calé, Betaflight, un tour, six vols au plus en parallèle.

| Tracé | Allure | Vols sans choc | Temps par tour | Écart au tracé, du meilleur au pire vol |
|---|---|---|---|---|
| b, plongée seule | 1 | 12 sur 12 (ancien pilote : 0 sur 3) | | |
| b | 1 | 12 sur 12 | 38,4 s | 0,36 à 0,78 m |
| b | 0,85 | 6 sur 6 | 45,2 s | 0,32 à 0,66 m |
| b | 0,7 | 6 sur 6 | 54,9 s | 0,51 à 0,55 m |
| a | 1 | **5 sur 6** | 37,7 s | 0,44 à 0,88 m |
| c | 1 | 6 sur 6 | 38,3 s | 0,36 à 0,64 m |
| premier | 1 | 6 sur 6 | 37,1 s | 0,50 à 0,64 m |
| b, `reference-5inch-6s` | 1 | 3 sur 3 | 38,4 s | 0,47 à 0,63 m |

## Limite connue : le trou de dalle
Le contrôle accepte ce passage, et le pilote d'essai le rate parfois : 4 vols sur 60 à 100 % avec le 5 pouces, relecture indépendante comprise. Tracé a : `usine/e1/t4_1/dalle` à 4,8 m/s, puis 1 vol sur 6 à la relecture. Tracé b, celui de la carte livrée : 2 vols sur 24, `usine/e1/t4_2/dalle` à 3,0 et 4,6 m/s. D'autres réglages de ce pilote y ont aussi touché, jusqu'à 3 fois sur 12. L'écart au tracé dépasse souvent la marge contrôlée, 0,4 m en profil expert.

Avant le trou, la poussée demandée passe vers le bas pendant 0,3 s, 0,67 g au plus ; une demi-seconde après, il faut 3,4 g vers le haut. Le contrôle suppose que la poussée se retourne aussitôt.

**Le temps de pivot n'est pas la seule cause.** Un demi-tour prend 0,38 s environ. Dans un suivi simplifié du tracé, sans Betaflight, cette limite n'explique que 0,1 m d'écart au trou, contre 0,3 à 0,93 m en vol. Dans les vols, gaz à zéro, le drone ressent 3 à 5 g pendant les pivots : probablement Betaflight, qui accélère les moteurs pour tourner, et la poussée part du mauvais côté. La part du pilote d'essai n'est pas séparée.

Trois règles ont été essayées, aucune n'est gardée. Rotation limitée à 533 °/s et poussée jamais presque nulle : l'écart en vol n'a pas baissé (0,46 à 0,83 m et 0,55 à 0,75 m). Avertissement quand un retournement bref manque de place : il se tait à ce trou et alerte sur `maison`, qui se vole sans choc. Détail : `docs/superpowers/plans/2026-12-28-controle-pivot.md`.

Pour la revoir, plusieurs fois de suite, avec le tracé a : `scripts/isoler.sh rust/target/release/drone-headless parcours CARTE.json --allure 1`. `scripts/vols.sh` ne vole que la plongée : un essai qui échoue une fois sur trente ne prouve rien.

## Ancien pilote, mode Angle
Volés le 27/12/2026 par `drone-headless parcours` avec Betaflight, drone `5inch-6s` non calé, quatre vols au plus en parallèle. Le vol s'arrête au premier choc.

| Tracé | Allure | Tours | Passages | Choc | Temps par tour | Écart au tracé |
|---|---|---|---|---|---|---|
| premier | 0,4 | 1 | 12 sur 12 | aucun | 101,5 s | 0,25 m |
| premier | 0,7 | 1 | 2 sur 12 | `tour/e9/t0_0/ouest` à 4,0 m/s | | |
| premier | 1 | 1 | 2 sur 12 | `tour/e9/p0_0` à 7,2 m/s | | |
| a | 0,7 | 1 | 2 sur 12 | `tour/e9/t0_0/ouest` à 8,8 m/s | | |
| c | 0,7 | 1 | 2 sur 12 | `tour/e8/t0_0/ouest` à 2,7 m/s | | |
| b | 0,7 | 1 | 12 sur 12 | aucun | 61,2 s | 1,60 m |
| b | 0,7 | 1 | 12 sur 12 | aucun | 61,3 s | 1,64 m |
| b | 0,7 | 3 | 34 sur 34 | aucun | 61,3 s | 1,66 m |
| b | 0,85 | 1 | 2 sur 12 | `tour/e5/t0_0/dalle` à 12,3 m/s | | |
| b | 1 | 1 | 2 sur 12 | `tour/e4/t0_0/ouest` à 1,6 m/s | | |

Comparaison : `maps/base/bando.json`, allure 1, un tour : 6 sur 6, aucun choc, 16,9 s, 0,48 m.
