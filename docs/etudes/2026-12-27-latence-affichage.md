# Délai entre la simulation et l'image

Mesuré le 27/12/2026 par `scripts/unreal.sh latence` : Radeon 890M, 1080p plein écran, 60 Hz, terrain de test, drone en vol stationnaire, 2,3 s par réglage.

Temps entre la lecture de la pose du drone et la remise de l'image à la carte graphique :

| Réglage | Images/s | Médiane | p99 |
|---|---|---|---|
| Unreal d'origine | 98 | 20,6 ms | 22,3 ms |
| `r.GTSyncType=1` | 98 | 13,0 ms | 14,1 ms |
| **`r.OneFrameThreadLag=0`** : choisi | 99 | **3,6 ms** | 8,2 ms |
| Origine, avec VSync | 60 | 34,3 ms | 35,1 ms |
| `r.OneFrameThreadLag=0`, avec VSync | 60 | 3,6 ms | 5,0 ms |

À ajouter : 2 ms de retard voulu, pour un mouvement fluide, et environ 10 ms de calcul de la carte graphique. Total estimé : environ 15 ms.

**Non mesurés** : attente dans le pilote graphique et balayage de l'écran, jusqu'à 17 ms à 60 Hz ; délai de la radio ou de la manette. VSync peut ajouter une attente invisible ici : il reste coupé.

**À refaire avec un vrai décor** : sans image d'avance, le jeu et le rendu travaillent l'un après l'autre. Sur une scène lourde, les images par seconde pourraient baisser.
