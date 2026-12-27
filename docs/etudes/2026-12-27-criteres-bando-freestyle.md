# Critères d'une bonne carte bando pour le freestyle

Étude du 27/12/2026, pour un 5 pouces. Trois recherches croisées : vrais spots, autres simulateurs, notre générateur. Aucun vol d'essai.

Étiquettes : **publié** (source lue), **calculé** (non calé en rotation), **supposé** (à régler en vol). Les pages web ont été lues en partie par un outil qui résume.

## Critères, du plus au moins important

| # | Critère | Seuil proposé | Valeur | Contrôle |
|---|---|---|---|---|
| 1 | Collision fidèle à l'image, fluidité | 5 cm d'écart au plus ; 60 images/s ; 5 000 objets visibles au plus | règles du projet ; plaintes de joueurs [S1, S2] | programme + mesure |
| 2 | Lignes en boucle, sans demi-tour forcé | 3 boucles au moins ; 2 sorties par grand volume | principe publié [P1, S3], nombres supposés | programme |
| 3 | Hauteur à plonger | un bord à 21 m ou plus, une tour de 30 à 40 m, pied libre sur 15 m | calculé, seuils supposés | programme |
| 4 | Étages reliés par des trous | 2 puits de 3 dalles alignées ; 4 boucles fenêtre, trou, fenêtre | éléments publiés [P2], nombres supposés | programme |
| 5 | Ouvertures de plusieurs tailles | 2,4 m facile (50 %), 1,8 m moyen (35 %), 1,25 m difficile (15 %) ; 0,9 m rare, de face, hors des lignes principales | supposé, marges calculées | programme |
| 6 | Sortie dégagée après un passage | 6 m libres dans l'axe | déduit : 0,5 s à 40 km/h, ou virage de 5,9 m à 10 m/s et 60° | programme |
| 7 | Points d'intérêt rapprochés | 2 à 4 s de vol entre deux | supposé | programme + vol |
| 8 | Ouvertures lisibles tôt | visibles 1,5 s avant, soit 15 m à 10 m/s | publié en course simulée [S4], déduit pour le freestyle | images + vol |
| 9 | Objets isolés à contourner | 4 au moins, avec 4 à 5 m libres autour | supposé | programme |
| 10 | Repères uniques | un par zone : tour, cheminée, façade colorée | publié : aveu d'un studio [S5] | images |
| 11 | Espace autour et ciel libre | 26 m sur deux côtés ; 12 m au-dessus du toit, sans câble | calculé : demi-tour à 15 m/s ; boucle de 5 m de rayon | programme |
| 12 | Bâtiment crédible | poteaux tous les 4,6 à 6,4 m ; étages de 3,5 à 4,9 m ; halle d'environ 7 m | publié, usines américaines [H1, H2] | programme |
| 13 | Dangers placés, pas semés | câbles rares et contrastés, jamais sur une ligne facile ; pas de cul-de-sac étroit | supposé | programme + vol |
| 14 | Départ sûr | sol plat, volume libre, sortie en face | un avis de joueur, fonctions ajoutées ailleurs [S2, S6] | programme |

Un programme prouve qu'un passage existe, pas qu'il est agréable : l'enchaînement et le plaisir demandent un essai humain.

## Marge dans les ouvertures (critère 5)
Rayon hélices comprises, calculé depuis `physics.toml` : 0,174 m pour le 5 pouces du jeu, 0,172 m pour le drone de référence. Retenu : 0,18 m, plus les 5 cm de tolérance entre image et collision. Mur de 0,2 m, drone à plat et centré.

| Niveau | Côté | Marge de face | Marge à 45° |
|---|---|---|---|
| Facile | 2,40 m | 0,97 m | 0,55 m |
| Moyen | 1,80 m | 0,67 m | 0,34 m |
| Difficile | 1,25 m | 0,40 m | 0,14 m |
| Rare | 0,90 m | 0,22 m | 0,02 m |

À 0,90 m, il ne reste rien de biais : passage de face seulement.

## Désaccords tranchés
- **Tailles d'ouverture** : 2,1 / 1,5 / 0,9 m selon l'étude des spots, 2,4 / 1,8 / 1,25 m selon nos calculs. Les secondes sont retenues : à 45°, 1,25 m ne laisse déjà que 0,14 m de marge. Aucune taille publiée par des pilotes de bando.
- **Hauteur à plonger** : 15 m ou 21 m. 21 m retenu : depuis 10,5 m, le redressement doit commencer dès 7 m/s.
- **Hauteur perdue en split-S** : de 1,5 à 30 m selon les pages d'un même blog. Non utilisée.

## Ce que le générateur permet
Déjà possible : 10 étages, étages de 3 à 8 m, plusieurs bâtiments, puits par retouche `remove`, ouvertures par `replace`, poutres par `add`, tour carrée creuse (essai : 40 m, 10 dalles alignées).

Manques, à demander sans les contourner :
1. taille des ouvertures réglable, avec une part par taille (fenêtre 2,4 × 1,6 m et porte 2,0 × 2,3 m fixes aujourd'hui) ;
2. puits alignés sur plusieurs dalles, à un endroit choisi ;
3. formes : cylindre large (cheminée ronde, château d'eau), pan incliné, toit effondré ;
4. étages de hauteurs différentes dans un même bâtiment (halle et bureaux) ;
5. contrôle propre au vol libre : `check` refuse une carte sans parcours.

## Cartes actuelles
Calculé sur la forme seule, avec un générateur 1.2.0 peut-être ancien.

| | bando | grand-bando |
|---|---|---|
| Toit | 10,5 m | 21 m |
| Boucles autour d'une dalle | 0 | 7 |
| Puits de 3 dalles, hors escalier | 0 | 2 |
| Objets | 476 | 4 682 |

`bando` est trop bas. `grand-bando` est la meilleure base, mais presque au budget, avec un seul volume.

## Première carte proposée
Un bâtiment principal d'environ 8 × 5 travées de 6 m et 6 étages (21 m), une tour creuse de 30 à 40 m, un petit bâtiment bas, espacés de 8 à 20 m. Deux puits alignés, des ouvertures de trois tailles, quatre poutres isolées, 26 m libres sur deux côtés.

## Sources
- [P1] <https://www.fpvbible.com/freestyle/overview/>
- [P2] <https://webiano.digital/knowledge-base/drones/fpv-flying/bando/>
- [H1] <https://tile.loc.gov/storage-services/master/pnp/habshaer/nj/nj1600/nj1697/data/nj1697data.pdf>
- [H2] <https://tile.loc.gov/storage-services/master/pnp/habshaer/md/md1400/md1498/data/md1498data.pdf>
- [S1] <https://steamcommunity.com/app/3491280/reviews/>
- [S2] <https://steamcommunity.com/app/1682970/reviews/>. 96 avis lus sur 5 jeux : pas un échantillon représentatif.
- [S3] <https://blog.activision.com/more-games/archives/tony-hawks-pro-skater-5-create-a-park-hands-on> (jeu de skate)
- [S4] <https://arxiv.org/abs/2103.04672v1> (résumé)
- [S5] <https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1836506165554191>
- [S6] <https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1833968530900390>
