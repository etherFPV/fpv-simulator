# Entrées de la tour : essais de vol

Cas où `drone-map check` accepte un tracé que le vol ne tient pas. Chaque fichier est le bloc `course` d'une carte : le mettre à la place de celui de `../bando-freestyle-course.json`, tout le reste est identique. Le tracé b est celui de cette carte.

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
