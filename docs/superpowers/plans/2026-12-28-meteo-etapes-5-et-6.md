# Météo, étapes 5 et 6 : vent selon la carte, pluie, neige, nuit

**But** : un bâtiment abrite, une forêt freine, et le pilote voit la pluie, la neige et la nuit. Sans décor ou par temps calme, le vol reste identique au bit près.

**Document** : conception `2026-12-27-meteo-design.md`, sections 7, 8 et 10, approuvée le 27/12/2026. Suite de `2026-12-27-meteo-etape-1.md`. Essais : `docs/tests.md`.

Étiquettes : **[Mesuré]** ici ; **[Lu]** dans une source ; **[Calculé]** ; **[Estimé]** sans mesure ; **[Supposé]**.

## Lots

| Lot | Contenu | `Plugins/` | Attend |
|---|---|---|---|
| **V1** | Données de soufflerie, champ de vent autour des bâtiments, forêt | non | rien |
| **V2** | Vent de la carte dans la simulation, journal, records, budget de temps | non ; touche `drone-runtime` et `drone-cabi` | V1 ; branche `mondes-mars-vol` fusionnée (mêmes fichiers) |
| **V3** | Marges de vent dans le contrôle des parcours | non ; touche `map-check`, `map-cli` | V1 ; aucune autre branche ouverte sur `map-cli` |
| **P1** | Champs pluie et neige du scénario, carte des toits | non | V2 (mêmes fichiers) |
| **P0** | Maquette de coût à l'image | **oui** | `jeu-chemins` fusionnée |
| **P2** | Pluie, neige, gouttes | **oui** | P0, P1 |
| **N** | Nuit | **oui** | P0 ; table des ambiances du plan `2026-12-27-aspect-cartes.md` |
| **Z** | Météo changeante, batterie froide | en partie | tous les autres |

En parallèle : V1 avec P0. Une branche, une copie et une relecture par lot.

## Ce que le code impose

| Constat [Lu] | Conséquence |
|---|---|
| `Weather::wind` ne connaît que la hauteur au-dessus du départ et un `shelter` unique | Ajouter un champ facultatif ; absent, aucun calcul ne change |
| Le mode `fixed` garde une seule direction pendant tout le vol | Une seule direction à calculer, et non 8 |
| `drone-cabi` lit déjà le `.dscol` dans un thread de chargement | Le calcul peut s'y faire, sans figer le jeu |
| Un paquet `.dsmap` contient cinq fichiers fixes et refuse tout autre | `wind.bin` obligerait à changer le format et à republier les cartes |
| `.dscol` ne dit pas ce qui est un bâtiment ou un arbre | Reconnaître les formes ; le bois est le matériau de rang 16 |
| Un paquet contient des murs fins, des fenêtres et des ruines ouvertes, pas des blocs pleins | L'abri dépend de la part de façade fermée |
| Le vent affiché vient de `sample_wind`, donc de la physique | Manche à air et drapeaux suivront sans changement |

## Valeurs et sources

| Valeur | Origine | État |
|---|---|---|
| Longueur de la poche derrière un bâtiment : `Lr/H = 1,8·(W/H) / ((L/H)^0,3·(1 + 0,24·W/H))` ; cube : 1,45 H | Röckle 1990, cité par [1] ; aussi [2], annexe A | Vérifié, source secondaire |
| Vent inversé dans la poche : `−(1 − D/d)²` fois le vent au toit ; derrière, jusqu'à 3 Lr : `1 − (d/D)^1,5` | [1] et [2], annexe B | Vérifié |
| Devant le bâtiment : `1,5·(W/H)/(1 + 0,8·W/H)` fois H, vent multiplié par `0,4·(z/H)^0,16` | [3] | Vérifié |
| Limite : vent trop fort au-dessus du toit et le long des côtés | [2], cas AIJ A | Vérifié |
| Correction pour conserver l'air | [2] | Méthode vérifiée |
| Forêt, 575 arbres/ha, élaguée à 6 m, haute de 16,7 m : vent à 2 m égal à 0,40 fois celui à 23 m ; 0,25 à 10 m | [4] | Vérifié |
| Même forêt, à 2 m : écarts types divisés par le vent local de 0,80, 0,86 et 0,30 (long, travers, vertical) | [4] | Vérifié |
| Profil exponentiel dans un feuillage : **faux** si le dessous est dégagé | [5] | Vérifié : non employé |
| Effet de lisière encore sensible à 9 hauteurs d'arbre ; zone d'adaptation de plus de 10 à 15 | [6], résumé seul | Vérifié |
| Freinage de troncs nus : `exp(−½·Cd·a·x)`, x étant la distance parcourue sous les arbres, a la surface de troncs par m³ | Bilan de quantité de mouvement, sans apport d'air par le haut | [Calculé] ; `Cd = 1,2` [Supposé] |
| Turbulence dans un sillage : intensité verticale de 0,3 au plus contre le bâtiment, 0,06 au loin, pour 0,7 du vent perdu ; soit 0,42 fois le vent perdu | [10], d'après des essais en soufflerie | Valeurs lues ; facteur [Calculé] ; mêmes facteurs dans les deux autres axes [Supposé] |
| Visibilité sous la pluie : `13,0·R^−0,58` km (R en mm/h) | [7], site de Juriquilla ; l'autre site donne `19,5·R^−0,77` | Vérifié ; choix du site [Supposé] |
| Pluie faible jusqu'à 2,5 mm/h, modérée jusqu'à 7,6, forte au-delà | Manuel fédéral américain FMH-1, extrait lu | Vérifié par extrait |
| Neige faible : visibilité de 1 km ou plus ; modérée : 0,5 à 1 km ; forte : moins de 0,5 km | Glossaire de l'AMS, extrait lu | Vérifié par extrait |
| Chute d'une goutte de D mm : `9,65 − 10,3·e^(−0,6·D)` m/s, soit 6,5 à 2 mm | Atlas 1973, cité par [8] ; coefficient mal imprimé dans [8] (« 1030 ») | À revérifier avant P2 |
| Chute d'un flocon : 0,4 à 1,2 m/s | Locatelli et Hobbs 1974, par extrait | À revérifier avant P2 |
| Fin du crépuscule civil : soleil à −6°, 3,4 lux ; pleine lune : 0,05 à 0,3 lux | Tables publiques, extraits lus | Source secondaire |
| Poussée perdue sous la pluie | Cherchée, rien de chiffré trouvé pour un multirotor | **Aucun effet en vol**, écrit à l'écran |

Sources : 1. [AMS 74015](https://ams.confex.com/ams/pdfpapers/74015.pdf). 2. [URock 2023a, GMD 16, 5703](https://gmd.copernicus.org/articles/16/5703/2023/gmd-16-5703-2023.pdf). 3. [Bagal 2004, AMS 74016](https://ams.confex.com/ams/pdfpapers/74016.pdf). 4. [Lee et Black 1993](https://resources.environment.yale.edu/xlee-downloads/files/douglasfir1.pdf). 5. [Stull, Practical Meteorology, 17.11](https://geo.libretexts.org/Bookshelves/Meteorology_and_Climate_Science/Practical_Meteorology_(Stull)/17%3A_Regional_Winds/17.11%3A_Canopy_Flows). 6. [Dupont et autres, forêt de pins](https://ams.confex.com/ams/19Ag19BLT9Urban/webprogram/Paper173112.html). 7. [Atmósfera 39, 53491](https://www.scielo.org.mx/pdf/atm/v39/0187-6236-atm-39-53491.pdf). 8. [arXiv 1707.05225](https://arxiv.org/pdf/1707.05225). 9. [Singh, Pardyjak et Brown, AMS 104607](https://ams.confex.com/ams/pdfpapers/104607.pdf) : vitesses de soufflerie derrière un cube plein, mesures de Snyder et Lawson 1994. 10. [Modèle AERMOD, PMC6145471](https://pmc.ncbi.nlm.nih.gov/articles/PMC6145471/). 11. [Wu, Meneveau et Mittal, arXiv 1908.10473](https://arxiv.org/abs/1908.10473), figure 16.

Données ouvertes le 28/12/2026, refus compris, et points relevés : `docs/etudes/2026-12-28-vent-obstacles.md`.

---

# Partie 1 : Rust seul

## Lot V1 : le champ de vent

Fichiers neufs dans `rust/crates/weather/src` : `grid.rs` (décor vers cases), `wake.rs` (sillages), `solve.rs` (conservation de l'air), `obstacles.rs` (lecture en vol). Dépendance ajoutée : `dscol`. Toujours ni fichier, ni horloge, ni thread.

```rust
/// Vent autour des obstacles, pour une direction et une rugosité. Proportionnel au vent à 10 m.
pub struct WindMap { /* cases de 2 m ; vent, turbulence, faces ouvertes */ }
impl WindMap {
    /// Rien si aucun bâtiment ne gêne le vent. `cell_m` : 2 m, sauf pour V1.5.
    pub fn new(scene: &Scene, scenario: &Scenario, ground_z_m: f64, cell_m: f64)
        -> Result<Option<Self>, WindMapError>;
    /// Vent pour 1 m/s à 10 m, et facteurs de turbulence (long, travers, vertical).
    pub fn at(&self, p: DVec3) -> Option<(DVec3, DVec3)>; // None : hors de la grille
}
pub enum WindMapError { TooLarge }
```

**Méthode**
1. Grille de 2 m sur les bâtiments, plus 3 Lr sous le vent et 10 m ailleurs, haute de deux fois l'obstacle le plus haut. 2 millions de cases au plus [Supposé] ; au-delà, repli sur `shelter`, et l'interface le dit.
2. Chaque face entre deux cases garde sa part ouverte, mesurée par 9 rayons. Un mur fin compte donc, une fenêtre aussi.
3. Bâtiments : objets qui se touchent, de plus de 2 m de haut [Supposé]. Longueur, largeur et hauteur sont prises dans l'axe du vent. L'effet est multiplié par la part de façade fermée [Supposé], non comparé.
4. Troncs (bois, plus hauts que larges) : freinage selon la distance parcourue sous les arbres, jamais sous 0,40 fois le vent libre à 1,38 hauteur d'arbre, comme dans [4]. Turbulence de [4] à proportion du freinage. Les troncs ne forment pas de bâtiment. Une suite de tronc (matières 21 à 26) est jointe au tronc de même pied : hauteur de l'arbre entier, largeur moyenne sur cette hauteur. Un filet (matière 20) ne compte ni pour le vent ni pour la pluie [Supposé].
5. Conservation de l'air : itérations en nombre fixe, seulement `+ − × ÷` et racine carrée dans cette étape.

**Tâches**
- [x] V1.1 Données de comparaison. Le cube avec ouvertures prévu d'abord n'est pas téléchargeable d'ici (refus du dépôt). Source retenue : [9], 75 points relus sur les figures. Étiquettes dans le code, ici et dans le contenu du jeu : sillage « comparé à un cube plein », ouvertures « [supposé], non comparé ».
- [x] V1.2 Essais d'abord, puis grille et faces ouvertes.
- [x] V1.3 Sillages, puis conservation de l'air.
- [x] V1.4 Forêt : 0,40 à 2 m dans la forêt de [4]. Le plancher vient de la même source : l'accord n'est **pas** une preuve indépendante. Derrière la forêt, retour du vent en 5 hauteurs d'arbre [Supposé].
- [x] V1.5 Résultat : 76 % des 25 points gardés ; 2 m gardé. **Formule publiée bien recopiée, proche d'un cube en soufflerie**, et non prédiction validée : recopier le profil mesuré à 1 H donne 56 % et une erreur plus faible (0,138 contre 0,156), donc passe aussi. Le seuil est large ; voir l'étude. Comparaison à la soufflerie avec des cases de 1 m et de 2 m, à l'échelle réelle. Garder 2 m, sauf si 1 m seul passe.

**Critères, écrits avant les essais**

| Essai | Seuil |
|---|---|
| Décor vide | même vent qu'aujourd'hui, au bit près : le champ n'est pas créé |
| Pièce fermée, vent de 15 m/s | exactement 0 à l'intérieur |
| Air conservé, faces des cases d'air | écart restant ≤ 1 % du flux d'entrée d'une case |
| Cube plein de 10 m | vent inversé derrière, au ras du sol ; longueur de la poche à 25 % de 1,45 H |
| Mur percé, même mur plein | plus de vent derrière le mur percé |
| Soufflerie [9], composante dans l'axe, les 25 points gardés pour juger (x = 1,5 H), chaque profil divisé par sa valeur au bord comme dans la source | au moins 50 % des points à 25 % près ou à 0,08 fois la référence [Supposé] ; erreur quadratique au plus moitié de celle du vent sans obstacle |
| Forêt de [4], refaite avec ses troncs, à plus de 9 hauteurs de la lisière | 0,40 ± 0,10 à 2 m |
| Passage d'une case à l'autre, et bord de la grille | saut ≤ 0,05 m/s par cm, à 10 m/s de vent. Défaut trouvé en relecture près des arêtes, corrigé. **Critère manqué au cube** : 0,061, voir V1.7 |
| Deux calculs | mêmes octets |
| Temps, `bando-freestyle` (160 × 125 m) | ≤ 1 s sur un cœur ; ≤ 50 Mo |

Tolérances de 25 % et 0,08 : celles citées pour un cas de la norme VDI 3783-9 par un éditeur de logiciel ; la norme n'a pas été lue. Le seuil de 50 % est le nôtre. S'il échoue, le vent autour des bâtiments reste livré « non calé », avec l'écart écrit : aucun réglage pour le faire passer.

Coût de calcul attendu : la conception donne 1,1 s pour 524 000 cases et une direction [Calculé]. `bando-freestyle` en demande environ 150 000, soit 0,3 s [Estimé].

**Limites à écrire dans la crate** : pas de tourbillon qui se détache, terrain traité comme plat, rafale non déformée par l'obstacle, vent trop fort au ras des toits, feuillage absent.

### V1.6 Calcul sous 1 s, écart écrit avant d'essayer

Mesuré, machine chargée : « Bando freestyle » 1,1 à 2,0 s, dont environ neuf dixièmes dans la conservation de l'air. Le modèle ne change plus : seul le travail inutile est retiré. Tout est comparé au calcul du commit 13363c3, pour 1 m/s à 10 m, sur les cartes « Bando freestyle », « Grand bando » et « Boucle du club ».

| Contrôle | Écart permis |
|---|---|
| Vent lu tous les 3 m environ dans l'ancienne grille ; hors de la nouvelle, le vent libre compte | 0,01 pour 99,9 % des points, 0,05 au pire |
| Chacune des 75 vitesses derrière le cube | 0,005 |
| Air conservé | 1 %, inchangé |

Un gain qui dépasse un de ces écarts est abandonné, sans toucher aux écarts. Les 25 vitesses gardées ne servent pas à choisir.

- [x] Essai 1 : même calcul, une case sur deux dans chaque rangée, divisions faites une fois. Pire écart 0,0055, 99,9 % sous 0,0031 ; vitesses du cube à 0,0001 près. Durée à peu près divisée par deux ; à mesurer au calme.
- [ ] Essai 2, seulement si l'essai 1 ne suffit pas, mesuré au calme : au-dessus du plus haut toit, 10 m d'air au lieu de sa hauteur.

### V1.7 Vent près des arêtes, écrit avant de corriger

Le chiffre de 0,14 m/s donné d'abord était **faux**. Mesuré le 28/12/2026, en 1 cm, sans traverser de mur :

| Décor | Vent | Pire saut |
|---|---|---|
| Cube de 10 m, au ras du toit, 0,5 m derrière l'arête | 10 m/s | **11,4 m/s** |
| Cube, 1,5 m derrière l'arête | 10 m/s | 3,9 m/s ; la relecture trouve 4 jusqu'à 2,5 m |
| « Bando freestyle » | 6 m/s | 5,6 m/s |
| « Grand bando » | 6 m/s | 8,0 m/s |

Un drone sentirait un choc. **Cause** : la lecture prolonge le mur au-delà de son bout, jusqu'à la case suivante.

**Épaisseur réelle** : entre deux vents, la couche grandit de `0,16·(Umax − Umin)/(Umax + Umin)` par mètre depuis l'arête ([11], simulation d'un décollement sur plaque ; pour une couche de mélange, 0,125 à 0,225 selon les essais, par extrait). Derrière le cube : environ 0,3 par mètre [Calculé], donc 2 m d'épaisseur à 7 m de l'arête. Plus près, la grille de 2 m est déjà plus épaisse que le réel : rien à étaler en plus.

**Correction** : lire le vent sans saut, sauf en traversant un mur plein. Le champ calculé ne change pas.

| Contrôle | Écart permis |
|---|---|
| Chacune des 75 vitesses, avant et après | 0,02, la précision de lecture des figures |
| Seuils du jugement (50 %, moitié de l'erreur) | inchangés, toujours tenus |
| Pièce fermée | exactement 0 |
| Saut hors des murs, cube, 10 m/s | 0,05 m/s par cm, inchangé ; s'il reste un écart, il est écrit ici |

Le modèle a déjà été jugé sur ces vitesses : ce contrôle n'est **plus un jugement indépendant**.

**Résultat** [Mesuré], 28/12/2026 :

| Contrôle | Avant | Après |
|---|---|---|
| 75 vitesses | | identiques à 0,0001 près |
| Seuils du jugement, pièce fermée | tenus | tenus |
| Cube, 10 m/s : plus forte variation en 1 cm | 11,4 m/s | **0,061 m/s : critère manqué** |
| « Bando freestyle », 6 m/s : variations de plus de 0,05 / 0,2 / 1 m/s, sur 20 millions de centimètres | 2005 / 1195 / 293 | 10 / 9 / 4 ; la pire, 1,8 m/s |
| « Grand bando » | 2968 / 823 / 357 | 1001 / 4 / 3 ; la pire, 2,1 m/s |
| « Boucle du club » | 104 / 14 / 6 | 0 / 0 / 0 |

Les 0,061 m/s du cube sont une pente, non un saut : le vent passe de libre à nul en une case. L'essai automatique vérifie donc autre chose que ce critère : moins de 0,02 m/s en un millimètre partout où un centimètre dépasse 0,05.

**Sauts restants dans les bandos, cause trouvée.** Balayage de chaque carte, une ligne par mètre dans les trois sens, chaque écart resserré au millimètre ; météo `venteux`, 6 m/s :

| Carte | Après la première correction | Après la seconde |
|---|---|---|
| « Bando freestyle » | 399 sauts de plus de 0,02 m/s, dont 73 de plus de 1 ; pire 3,7 m/s en (90,1 ; 50,0 ; 23,7) | 3, le pire 0,42 m/s |
| « Grand bando » | 116, dont 4 de plus de 1, en partie de faux signalements dans des poteaux ; pire 2,6 m/s en (126,1 ; 159,0 ; 10,3) | 0 |
| « Boucle du club » | 0 | 0 |

| Cause | Où | Correction |
|---|---|---|
| Un seul des quatre passages voisins donnait la place du mur : la dalle prenait celle du poteau | dalles et poteaux du bando, vers z = 23,6 m | chaque passage garde sa place ; l'effet s'éteint entre deux murs placés autrement |
| Place moyenne de plusieurs surfaces, donc en plein air | poteau plus épais que son mur, blocs posés au sol | coupure nette pour un mur plat seulement, à 2 cm près ; sinon vent étalé |
| Mur vu par les neuf rayons, mais fini avant le bord de la case | bord de dalle, jusqu'à 33 cm | l'effet s'éteint au dernier rayon |
| Case sous le terrain prise pour une pièce fermée | sol du « Grand bando » | elle compte comme le sol |

Prix : près d'un mur irrégulier, le vent des deux côtés se mélange sur une case.

**Relecture indépendante, deux erreurs.** 55 millions de pas obliques, trois azimuts, cinq cartes :

- « Une pièce fermée reste à 0 exactement » était **faux** : l'essai ne voyait qu'une boîte simple, à un seul azimut. Dans la « Maison », fenêtres fermées, la seconde correction laissait entrer jusqu'à 2,85 m/s à 240°, sous le plafond près des murs, avec un saut de 2,3 m/s en (1,10 ; 8,12 ; 2,59). Avant elle : 0 au même endroit.
- Le seuil de 0,5 m/s de l'essai des cartes avait été **fixé après avoir mesuré 0,42**. Le balayage indépendant trouve pire dans « Bando freestyle » : 0,67 m/s à 310° en (95,79 ; 68,23 ; 21,30).

Cause de la fuite : la place d'un mur est la moyenne de ses surfaces. Avec un plafond et un haut de mur dans la même case, elle tombe dans la pièce, et le point est lu dehors.

**Troisième correction** : une pièce sans ouverture, murs compris, garde 0 jusqu'à la dernière surface de son mur ; au-delà, le vent monte peu à peu sur le reste de la case, ou d'un coup devant un mur plein.

**Nouveau seuil, fixé par une raison avant toute nouvelle mesure** : 0,25 m/s. C'est ce que la turbulence ordinaire de `venteux` change déjà, en écart type vertical, d'un bout à l'autre d'un 5 pouces de 0,25 m (échelles de Dryden, à 3 m du sol). Qu'un saut plus petit ne se sente pas reste [Supposé]. Les 0,42 et 0,67 m/s de la seconde correction le **manquent**.

**Résultat de la troisième correction** [Mesuré], 28/12/2026 :

| Contrôle | Avant elle | Après |
|---|---|---|
| Boîte simple, 24 azimuts | 0 | 0 |
| « Maison », air intérieur, 24 azimuts | échoue dès le premier | exactement 0 |
| Balayage oblique du relecteur, 83 millions de pas, trois azimuts, cinq cartes | 0,67 m/s dans les bandos, 2,3 dans la maison | 0,06 m/s, en un point de « Bando freestyle » (108,39 ; 81,38 ; 9,87) ; ailleurs, rien au-dessus de 0,03 |
| Essai des cartes, trois azimuts | échoue : 1,31 m/s à 310° | rien au-dessus de 0,02 |
| Cube, 10 m/s | 0,061 m/s par cm | 0,059 : critère de 0,05 **toujours manqué** |
| 75 vitesses | | identiques |

Le seuil de 0,25 m/s est donc tenu. Prix : contre le mur irrégulier d'une pièce fermée, le vent du dehors est affaibli sur le reste de la case, au plus 2 m [Supposé, non comparé à des mesures].

#### Façades : vent trop faible contre une maison fermée

**Défaut** [Mesuré par la relecture], « Maison », `venteux`, 6 m/s, vent venant de 15° :

| Point | Avant la troisième correction | Après | Cases de 0,5 m |
|---|---|---|---|
| à 1,5 m du mur est | 2,2 m/s | **1,1 m/s** | 4,3 m/s |
| à 0,5 m du toit | 5,3 m/s | **3,1 m/s** | |

Un pilote qui longe une façade le sentirait.

**Deux causes** [Lu dans le code, puis Mesuré] :
1. Le bâtiment est pris comme un **rectangle dans l'axe du vent**. De biais, ce rectangle déborde des murs et le vent y est mis à zéro : à 15°, 1,15 m au milieu du mur est. C'est pourquoi le vent était déjà faible avant la troisième correction.
2. Contre une pièce fermée, le vent monte sur tout le reste de la case, jusqu'à 2 m.

**Critères, écrits avant la correction**

| Contrôle | Seuil |
|---|---|
| À 1,5 m du mur est, 15° | à 25 % près de la valeur des cases de 0,5 m |
| À 0,5 m du toit, même point | à 25 % près de 5,3 m/s |
| « Maison » et boîte, dedans, 24 azimuts | exactement 0 |
| Sauts, essai des cartes et balayage oblique | sous 0,25 m/s |
| 75 vitesses du cube face au vent | à 0,02 près |
| Flancs et toit d'un bloc mesuré (cas B de l'AIJ) | écart donné, sans seuil : le modèle n'a pas de zone décollée, et ce bloc est face au vent |

**Corrections**
1. Chaque bande du bâtiment, le long du vent, va de son premier à son dernier mur, et non d'un bord à l'autre du rectangle.
2. Une case enterrée prend le vent de la case au-dessus. Elle comptait pour 0 : à 1,5 m du sol, un quart du vent manquait si le sol tombait au centre d'une case. Elle ne compte plus non plus comme mur de la pièce.
3. Contre le mur irrégulier d'une pièce fermée, le vent monte sur 0,5 m [Supposé], et non plus sur 2 m.

Les cases restent à 2 m : plus fines, elles n'étaient pas nécessaires, et 1 m en demanderait huit fois plus.

**Résultat** [Mesuré], 28/12/2026 :

| Contrôle | Avant | Après | Verdict |
|---|---|---|---|
| À 1,5 m du mur est, 15° | 1,07 m/s | 4,33 ; cases de 0,5 m : 4,11 | tenu |
| À 0,5 m du toit, au milieu, 15° | 1,98 m/s | 4,17 ; cases de 0,5 m : 5,42 | tenu de peu (seuil : 3,98) |
| Dedans, 24 azimuts | 0 | 0 | tenu |
| Pire saut, 83 millions de pas obliques | 0,06 m/s | rien au-dessus de 0,03 | tenu |
| 75 vitesses | | identiques | tenu |
| Bloc du cas B de l'AIJ, 42 points à 25 % près | | modèle : 33 ; **vent libre, sans aucun bloc : 33 aussi** | **ne prouve presque rien** |
| Dont à plus de 0,2 H du mur, 30 points | | modèle : 30, écart 0,06 ; sans bloc : 29, écart 0,09 | idem : le bloc n'y change presque pas le vent |
| Dont les 9 points que le bloc change de plus de 25 % | | modèle : **2 sur 9**, écart 0,53 ; sans bloc : 0 sur 9, écart 0,56 | **manque du modèle** |

Cette comparaison ne valide pas le modèle. La hauteur des mesures de flanc est déduite, le profil d'entrée n'avait pas été comparé, et les limites de 25 % et de 0,2 H ont été fixées après avoir vu les valeurs. Détail : `docs/etudes/2026-12-28-vent-obstacles.md`.

Durée du calcul et de la lecture, machine chargée : pas de différence nette (« Bando freestyle » : 0,95 à 0,98 s avant, 0,98 à 1,05 s après). À refaire au calme.

**Bandos contre des cases plus fines** [Mesuré], 6 m/s, vent moyen en m/s à 0,5 m et à 2 m des surfaces, points tirés selon l'aire. « Fin » : 1 m pour « Bando freestyle », 0,5 m pour « Bando ». Ce n'est pas une vérité, seulement le même modèle moins grossier.

| Carte, vent | Où | 0,5 m : cases de 2 m / fin | écart médian ; 95 % | 2 m : cases de 2 m / fin | écart médian ; 95 % |
|---|---|---|---|---|---|
| Bando, 240° | mur | 0,73 / 0,88 | 0,29 ; 2,53 | 1,02 / 0,95 | 0,29 ; 2,43 |
| | au-dessus d'un sol ou d'un toit | 3,07 / 3,29 | 0,53 ; 1,42 | 3,88 / 3,99 | 0,18 ; 0,40 |
| | sous un plafond | 0,34 / 0,44 | 0,34 ; 0,85 | 0,26 / 0,45 | 0,33 ; 0,68 |
| Bando, 310° | mur | 0,59 / 0,63 | 0,28 ; 1,57 | 0,78 / 0,73 | 0,30 ; 1,28 |
| | au-dessus | 2,96 / 2,99 | 0,47 ; 1,33 | 3,51 / 3,59 | 0,17 ; 0,48 |
| | sous un plafond | 0,43 / 0,59 | 0,30 ; 0,80 | 0,33 / 0,55 | 0,24 ; 0,86 |
| Bando freestyle, 240° | mur | **1,61 / 0,61** | 1,23 ; 2,85 | **2,00 / 0,87** | 1,46 ; 3,95 |
| | au-dessus | 3,24 / 2,69 | 0,87 ; 2,04 | 3,45 / 3,35 | 0,24 ; 2,16 |
| | sous un plafond | **2,07 / 0,68** | 1,38 ; 2,76 | **2,30 / 0,80** | 1,40 ; 3,02 |
| Bando freestyle, 310° | mur | 0,89 / 0,81 | 0,61 ; 2,33 | 1,55 / 1,04 | 0,98 ; 2,80 |
| | au-dessus | 3,20 / 2,76 | 0,77 ; 1,56 | 3,41 / 3,39 | 0,19 ; 1,19 |
| | sous un plafond | 1,21 / 0,89 | 0,68 ; 1,54 | 1,48 / 1,02 | 0,67 ; 1,44 |

**Défaut trouvé, non corrigé** : dans « Bando freestyle », à 240°, le vent sous les plafonds et contre les murs est deux à trois fois plus fort qu'avec des cases de 1 m. Il existait avant cette branche (2,10 contre 0,47 sous un plafond). Six fois plus de passages du calcul n'y changent presque rien.

**Cause** [Mesuré], 28/12/2026 : des constructions voisines sont soudées en un seul bâtiment, et cela dépend de la position de la grille autant que de sa finesse. Le vent reste calculé sur des cases de 2 m ; seule la grille qui reconnaît les bâtiments change, en taille ou en décalage (en part de case). « Bando freestyle », vent moyen sous les plafonds en m/s, points à 0,5 m et à 2 m réunis :

| Vent | Grille des bâtiments | sans décalage | 0,25 | 0,5 | 0,75 |
|---|---|---|---|---|---|
| 240° | 2 m (jeu actuel : sans décalage) | **2,24** | 1,00 | 0,93 | 0,92 |
| | 1,5 m | 0,93 | 1,15 | 0,80 | 0,77 |
| | 1 m | 0,80 | 0,54 | **1,63** | 0,79 |
| 310° | 2 m (jeu actuel : sans décalage) | **1,36** | 0,92 | 0,90 | 0,95 |
| | 1,5 m | 0,94 | 0,93 | 0,86 | 0,76 |
| | 1 m | 0,77 | 0,76 | 1,02 | 0,77 |

À 240°, le plus grand bâtiment reconnu fait 69 × 100 × 36 m, fermé à 35 %, dans le cas à 2,24 ; 61 × 72 × 22 m, fermé à 63 %, dans le cas à 1,63 ; environ 60 × 55 × 22 m, fermé à 76 % ou plus, dans les autres. « Bando » ne change presque pas (plafond : 0,31 à 0,33 à 240°, 0,40 à 0,43 à 310°).

Des cases de 1 m, partout ou autour des objets, ne corrigent donc pas le défaut : elles changent seulement les positions où il tombe. Décaler la grille de 2 m donnerait un bon chiffre sur cette carte, par chance. Coût d'une grille de 1 m pour les seuls bâtiments, machine chargée : 0,5 à 0,9 s de plus sur « Bando freestyle », pour un chargement de 1 s environ et une limite de 1 s.

**Essai sans grille**, critères écrits avant toute mesure de vent, 28/12/2026. Un seul essai.

- Règle : deux objets de la carte forment un même bâtiment s'ils se touchent, triangle contre triangle, directement ou par d'autres. Le terrain ne compte pas : tout le touche. Un espace réel, même étroit, sépare.
- Tolérance : 1 mm, pour les arrondis seulement. Le générateur arrondit chaque position au millimètre (`mm`, dans `layout.rs`) : deux objets posés bord à bord s'écartent d'un millimètre au plus.
- Essai principal : une caisse de 1 m de haut, donc sans sillage, posée au bord du décor de façon à le prolonger de 0,5 m puis de 1 m. Le vent du bando doit rester **exactement** le même. Décaler toute la carte ne prouverait rien : la grille part du bord du décor et la suit (0,002 m/s d'écart au plus avec le code actuel [Mesuré]).
- Gardé seulement si tout est tenu :
  1. plafonds de « Bando freestyle », à 0,5 et 2 m, à 240° et 310° : à 25 % près du calcul fin **d'avant** (tableau ci-dessus), et plus proches qu'avant. Comparer au seul calcul fin de la nouvelle règle ne prouverait rien : mêmes bâtiments, donc accord presque acquis ;
  2. murs et plafonds des autres cartes : écart au calcul fin d'avant pas plus grand de 5 points ;
  3. maison : 0 partout dedans ; pire saut sous 0,25 m/s ; essais existants tenus sans changer un seuil ;
  4. chargement : pas plus de 10 % de plus, mesuré en alternance ; mémoire du vent pas plus grande de 10 %.
- Sinon : l'état actuel est livré avec sa limite écrite.

**Résultat de l'essai sans grille** [Mesuré], 28/12/2026 : **pas gardé**, quatre limites écrites d'avance sont dépassées. Le code reste dans la branche locale `essai-sans-grille`.

Ce qui est tenu : la caisse ne change plus rien au vent (elle le changeait avant) ; « Bando freestyle » compte sept bâtiments, les mêmes avec des cases de 1 m ou de 2 m ; maison à 0 partout dedans ; pire saut 0,03 m/s ; chargement et mémoire en baisse.

Vent moyen à 0,5 m / à 2 m des surfaces, en m/s. « Fin » : calcul fin d'avant, 0,5 m pour « Bando », 1 m pour les autres. Points tirés à nouveau, d'où de petits écarts avec le premier tableau.

| Carte, vent | Où | Avant | Sans grille | Fin | Verdict |
|---|---|---|---|---|---|
| Bando freestyle, 240° | plafond | 2,14 / 2,34 | 0,70 / 0,77 | 0,75 / 0,79 | corrigé |
| | mur | 1,67 / 2,13 | 0,73 / 0,99 | 0,69 / 0,92 | corrigé |
| Bando freestyle, 310° | plafond | 1,21 / 1,52 | 0,69 / 0,75 | 0,91 / 1,04 | mieux, mais 28 % d'écart à 2 m pour 25 permis |
| | mur | 0,89 / 1,59 | 0,77 / 0,94 | 0,82 / 0,98 | mieux |
| Grand bando, 240° | plafond | 0,43 / 0,47 | 0,49 / 0,55 | 0,41 / 0,47 | **moins bon** : écart de 5 et 0 % à 19 et 17 % |
| | mur | 0,49 / 0,66 | 0,54 / 0,71 | 0,43 / 0,61 | **moins bon** : 13 et 8 % à 25 et 17 % |
| Grand bando, 310° | plafond | 0,34 / 0,41 | 0,40 / 0,49 | 0,36 / 0,47 | **moins bon** à 0,5 m : 5 à 11 % ; mieux à 2 m |
| | mur | 0,41 / 0,62 | 0,45 / 0,67 | 0,32 / 0,63 | **moins bon** : 29 à 43 %, 1 à 6 % |
| Bando, 240° | plafond | 0,33 / 0,29 | 0,33 / 0,29 | 0,44 / 0,47 | égal |
| | mur | 0,74 / 0,87 | 0,62 / 0,80 | 0,82 / 0,79 | **moins bon** à 0,5 m : 10 à 24 % ; mieux à 2 m |
| Bando, 310° | plafond | 0,43 / 0,38 | 0,46 / 0,37 | 0,58 / 0,59 | égal ou mieux |
| | mur | 0,60 / 0,72 | 0,67 / 0,76 | 0,66 / 0,65 | mieux à 0,5 m ; 11 à 16 % à 2 m |
| Boucle du club | mur | 3,36 / 3,31 | 3,36 / 3,31 | 3,22 / 3,23 | égal (240° ; 310° aussi) |
| Maison | dedans | 0 | 0 | | égal |

Hors de « Bando freestyle », les pertes vont jusqu'à 0,12 m/s. L'essai `a_house_does_not_shelter_the_air_beside_it` échoue de peu : 0,67 contre 0,91 à 0,5 m du toit, soit 26 % pour 25 permis. Cause lue pour la maison : la dalle de terrain ne compte plus dans la hauteur, donc les cases du vent sont décalées d'un mètre en hauteur ; l'accord d'avant tenait en partie à cette position. Pour « Grand bando », la même cause est possible, non vérifiée. L'essai `only_buildings_and_their_wakes_are_computed` échoue aussi : son grand sol n'est pas en matière « terrain ».

| Carte | Calcul, médiane de 5, machine chargée | Mémoire du vent (40 octets par case) |
|---|---|---|
| Bando freestyle | 829 → 254 ms | 45,5 → 15,4 Mo |
| Grand bando | 423 → 320 ms | 16,9 → 16,1 Mo |
| Boucle du club | 83 → 62 ms | 4,6 → 4,6 Mo |
| Maison | 5 → 4 ms | 0,3 → 0,3 Mo |

**Limite de cette version** : dans « Bando freestyle », vent sous les plafonds et contre les murs jusqu'à trois fois trop fort par vent de 240°, par rapport au calcul fin ; et un objet ajouté au bord d'une carte peut changer le vent en son milieu.

**Reste** : tout près d'un flanc ou d'un toit, l'air réel décolle et ralentit ; le modèle y met trop de vent. La source URock constate le même défaut chez elle. Aucune mesure trouvée pour un vent de biais : la première correction n'est vérifiée que contre des cases plus fines.

Vol scripté, vrai Betaflight, 5 pouces, 8 m/s avec 10 m/s de vent arrière, à 0,6 m d'un cube de 10 m (`drone-headless toit`, sans rafale ni turbulence) :

| Passage | Lecture | Inclinaison | Rotation la plus rapide | Écart au tracé |
|---|---|---|---|---|
| Toit | vent ouvert | −4,7° | 0 °/s | 0,00 m |
| Toit | avant | −10,4 à −1,7° | 72 °/s | 0,02 m |
| Toit | après | −4,5 à −0,6° | **10 °/s** | 0,01 m |
| Arête, en descente | vent ouvert | −6,5 à −4,4° | 1 °/s | 0,00 m |
| Arête, en descente | avant | −8,9 à 14,7° | 120 °/s | 0,01 m |
| Arête, en descente | après | −8,9 à 14,5° | **28 °/s** | 0,01 m |

Le pilote automatique corrige bien plus vite qu'une personne : l'écart au tracé dit peu, la rotation montre le choc.

Haut de la grille : sans raccord, le saut serait de 0,015 m/s au plus à 10 m/s, donc imperceptible. L'essai le voit quand même.

## Lot V2 : dans la simulation

- [x] V2.1 `Weather::with_map` ajoute un `Arc<WindMap>` ; `Weather::new` ne change pas. Vent = `champ × vent à 10 m × (1 + rafale)`, puis turbulence du champ. Hors de la grille : formule actuelle, raccordée sur 4 m, ce qui tient aussi le critère de V1 au bord : 0,05 m/s par cm.
- [x] V2.2 Hauteur mesurée depuis le sol de la case, et non plus depuis le départ, quand le champ existe. Le vent moyen du champ la contient déjà. Pour l'écart type, la hauteur du départ reste : 10 m d'erreur le changent de moins de 1 % [Calculé], donc aucun sol n'est gardé en mémoire.
- [x] V2.3 `drone-cabi`, API 18 (écrit et essayé hors d'Unreal ; le jeu reste à relier). Le champ se calcule dans son propre thread, dès que la météo ou la carte est choisie ; `start` attend la fin. En vol, l'ancienne météo souffle jusqu'à ce que la nouvelle soit prête **et** le drone désarmé, puis `DS_EVENT_WEATHER`. **Changé** : l'armement n'est pas refusé pendant le calcul, car le vol garde un vent complet et connu. `shelter` vaut 0 quand la carte a son vent, sinon l'abri compterait deux fois ; carte sans rien de haut, ou trop grande : l'abri demandé reste. `DsWeather.obstacles` dit si les obstacles sont ignorés, en calcul ou comptés. Changer de météo refait aussi la grille : la garder n'est pas utile sous 1 s. Lecture des records : `WindMap::is_needed` dit si la carte aura son vent, sans le calculer.
- [x] V2.4 Journal : il note que le vent vient de la carte ; l'en-tête porte déjà l'empreinte du décor. Le rejeu refait le champ depuis ce décor ; décor absent ou différent : refus clair. Les anciens journaux se relisent sans champ.
- [x] V2.5 Records : un vent de carte et un vent ouvert ne se comparent pas. `calme` ne change pas.
- [x] V2.6 `cout_meteo` : ajouter le champ du bando livré aux scènes actuelles (« Bando freestyle » n'est pas livré avec le jeu). Mesure au calme à faire, sans retirer les anciennes.
- [ ] V2.7 Vols automatiques sur le bando, `venteux` et `rafales`, avec et sans champ : noter les chocs et l'écart au tracé.
- [ ] V2.8 Étiquettes dans le contenu, le jour où le champ sert vraiment : en-tête des fichiers `data/weather` et texte de l'écran météo. « Vent derrière les murs : comparé à un cube plein ; ouvertures des ruines : [supposé], non comparé ».

- [x] V2.9 Temps de la météo remis à zéro à tout retour au départ : demande du joueur, choc, panne de Betaflight. Course contre l'ordinateur, duel, reprise de poursuite et remise à l'endroit sur place : il continue, car l'épreuve continue (décision 89). L'en-tête du journal le note (`weather_restarts`) : un vol plus ancien se rejoue avec l'ancienne règle. Limite : le temps avance aussi pendant l'attente au départ, moteurs éteints, donc les rafales ne tombent au même instant du tour que si l'attente est la même.

**Budget par pas** : il ne bouge pas.

| Mesure (p99, machine calme) | Aujourd'hui [Mesuré] | Attendu [Estimé] | Limite |
|---|---|---|---|
| Vent, cinq points | 8,1 à 8,3 µs | + 0,3 µs | 10 µs |
| Pas entier, rafales, sans contact | 49,7 µs | + 0,3 µs | 60 µs |
| Pas entier, avec contact | 108 à 114 µs avant la réduction du coût | + 0,3 µs | 150 µs |

La lecture du champ seule doit rester sous **1 µs au p99 pour cinq points**. Aucune allocation en vol (`no_alloc`). Si la limite de 10 µs casse, réduire le coût ; ni seuil, ni nombre d'ondes ne changent.

**Autres critères** : `calme`, `shelter = 1` et sol plat donnent les mêmes empreintes de vol qu'aujourd'hui ; le rejeu d'un vol avec champ est identique au bit près ; le vent affiché est le vent subi ; `PHYSICS_VERSION` augmente seulement si un vol sans champ change, ce qui serait une erreur.

## Lot V3 : marges de vent des parcours

- [ ] Avertissement par passage, jamais une erreur. Écart entre pointe (rafale + 3σ) et vent moyen, avec le drone de référence de la catégorie, nommé dans le rapport.
- [ ] « Jouable à N m/s » seulement après des vols automatiques réussis : 8 directions, 5 graines. Lancés à la demande, hors de `verifier.sh`.
- [ ] Critère : une carte sans avertissement de vent garde un rapport identique ; les paquets existants restent valides.

## État des lots P1, P2 et N au 28/12/2026

Écrit sur la branche `meteo-image`. Partie Rust et contenu contrôlés ; partie Unreal **pas compilée, rien de mesuré** : ses cases restent ouvertes jusqu'aux essais. Choix faits en l'écrivant :
- La limite de visibilité de la neige n'est pas contrôlée : le scénario ne nomme aucune classe.
- La carte des toits est lue à la demande : `package_roofs`, dernière fonction de l'API 22. Les arbres n'abritent pas.
- Vitesse des gouttes : 9,65 − 10,3·e^(−0,6·D), citée par des articles récents pour Atlas et al. 1973 [article d'origine non lu]. Flocon : 1 m/s [Supposé].
- Aucune lentille de caméra n'existe dans le code : les gouttes sont un passage à part, sans déformation d'objectif.
- L'anneau propose aussi « couvert » : la pluie sous un ciel bleu surprend. La météo ne force pas l'ambiance choisie.
- Réglages : une ligne « Pluie, neige » dans Réglages, Image, à quatre valeurs (masquée, dans l'air, sans gouttes, complète) : l'écran ne tient pas une ligne par effet. Un par un, pour mesurer : `DroneSim.Pluie`, `DroneSim.Gouttes`, `DroneSim.SolMouille` et `DroneSim.Nuit` dans la console.
- Sol mouillé : plus sombre et plus lisse, le sol seulement, et sec sous les toits : la matière lit les hauteurs qui arrêtent déjà la pluie. Sous les arbres, il est mouillé. Exposition, lune, ciel et lueur de nuit : valeurs supposées, jamais vues à l'écran.
- `scripts/decors.sh` est à relancer : sans `M_Pluie`, `M_Gouttes`, `M_Portique` et `M_CielNuit`, rien ne s'affiche.
- La lumière des portiques à 30 m et la clarté du sol restent à mesurer sur des captures : aucun essai automatique ne le fait.

## Lot P1 : pluie et neige en données

```toml
[precipitation]      # facultatif : absent, temps sec
kind = "rain"        # rain ou snow
rate_mm_h = 5.0      # 0.1 à 50, équivalent en eau
```

- [x] Champ lu, borné, réécrit à l'identique. Refus : neige au-dessus de 3 °C [Supposé] ; hors de la Terre, champ ignoré et masqué.
- [ ] (pluie fait, neige à faire) Visibilité : le scénario la donne toujours. Refus si elle dépasse de plus de 50 % celle de la formule pour la pluie, ou 1,5 fois la classe annoncée pour la neige [Supposé].
- [x] Météos ajoutées [Supposé] : `pluie` (5 mm/h, vent 4, rafales 7, 5 000 m), `averse` (20 mm/h, 6/10, 2 300 m), `neige` (1 mm/h, 2/4, 800 m, −3 °C).
- [x] Carte des toits, calcul pur depuis le `.dscol` : altitude du point le plus haut par carré de 0,5 m, donnée à Unreal par une fonction ajoutée à la fin de l'API C.
- [ ] Critères : sous une dalle, abri ; sous une fenêtre de toit, pluie ; `bando-freestyle` en moins de 100 ms ; même vol au bit près avec et sans `[precipitation]`, à vent égal.

---

# Partie 2 : attend `Plugins/`

## Lot P0 : maquette de coût, avant tout dessin

Aucune source publiée ne donne ces coûts pour une Radeon 890M : les valeurs « attendues » sont des estimations, à remplacer ici.

Départ connu [Mesuré, 1080p, 890M] : `grand-bando` en matières réalistes, 8,6 ms par image au p99, dont 7,4 ms de carte graphique, sans drone ni affichage tête haute. Intérieur avec lampes : 7,1 ms de carte graphique au p99.

| Effet | Moyen | Attendu [Estimé] | Limite |
|---|---|---|---|
| Pluie | 1 000 traits au plus dans un cube de 6 m autour de la caméra (4 000 dans 12 m coûtaient 2,4 à 3,0 ms par image, machine chargée) | 0,3 à 0,6 ms | 0,8 ms |
| Neige | 1 000 points plus lents | 0,3 à 0,6 ms | 0,8 ms |
| Gouttes sur l'objectif | Un seul passage sur l'image, 20 gouttes au plus | 0,1 à 0,3 ms | 0,3 ms |
| Sol mouillé | Matière plus sombre et plus lisse, sans reflet calculé | moins de 0,1 ms | 0,2 ms |
| Nuit | La lune remplace le soleil, une seule ombre ; 8 lampes proches sans ombre | 0,3 à 0,8 ms | 1,0 ms |
| **Tout ensemble**, `averse` de nuit | | 0,8 à 1,5 ms | **1,5 ms** (conception) |

- [ ] Version brute de chaque effet, sur `grand-bando`, avec drone et affichage tête haute.
- [ ] Mesure par `scripts/unreal.sh rendu`, machine calme, même trajet de caméra, effet coupé puis mis, trois paires. Le surcoût est la différence des médianes de temps de carte graphique.
- [ ] Image entière : p99 ≤ 16,7 ms, 1 000 images au moins.
- [ ] Effet hors limite : réduire le nombre de traits ou de lampes, puis remesurer. S'il reste hors limite, il est livré coupé par défaut.

## Lot P2 : pluie et neige à l'image

- [x] Chute vue depuis le drone : vitesse de la goutte + vent de la physique − vitesse du drone. À 20 m/s, la pluie vient de face.
- [x] Rien sous un toit, d'après la carte des toits, ni dans une maison. Limite écrite : la pluie inclinée n'entre pas par les fenêtres.
- [x] Gouttes sur l'objectif : réglage séparé, coupable. Aucune sous abri.
- [x] Texte « La pluie ne change pas le vol » dans le menu.
- [ ] Effets arrêtés en pause ; un réglage par effet.
- [x] Neige : flocons seulement. Pas de neige au sol.
- [ ] Critères : même vol au bit près avec et sans image ; aucune goutte dessinée sous la dalle du bando sur 100 points ; angle de la pluie à 5° de l'angle calculé ; captures regardées. Son de pluie : seulement avec un enregistrement à licence claire.

## Lot N : nuit

- [x] La nuit est une **ambiance** de la carte, à côté de clair, couvert et soir ; une météo avec `[sun]` garde la priorité.
- [ ] Lune : lumière directionnelle faible, une ombre. Ciel sombre peint. Exposition bornée : la caméra ne transforme pas la nuit en jour.
- [x] Portiques lumineux et bandes au départ, sans changer la carte ni les collisions. Lampes placées dans les cartes : plus tard, avec le générateur.
- [ ] Sans portique (vol libre) : lampes au départ, et la lune seule ailleurs.
- [ ] Critères : même vol au bit près ; prochain portique au moins trois fois plus lumineux que ce qui l'entoure [Supposé], à 30 m, sur tous les passages de `anneau-10` ; sol visible à 10 m, soit une clarté moyenne de 0,05 à 0,25 dans la zone centrale [Supposé] ; surcoût sous la limite de P0.
- [x] Texte du menu : l'ambiance de nuit est un choix d'image, pas une autorisation de voler de nuit.

## Lot Z : météo changeante et batterie froide, en dernier

- [ ] Mode `timeline` : 32 étapes au plus, interpolation linéaire, direction par le plus court chemin, déplacement du champ sans saut et présent dans le point de reprise.
- [ ] Mode `random` : étapes tirées de la graine, puis même chemin que `timeline`.
- [ ] Vent de la carte quand la direction change : un champ par tranche de 45° réellement parcourue, calculés au chargement, 8 au plus, mélangés sans passer à travers un mur.
- [x] En attendant la batterie froide, le menu dit « Batterie froide non simulée » par air dense.
- [ ] Batterie froide : chercher une source publiée sur la résistance d'une LiPo selon la température. Trouvée : table citée, 1 à partir de 15 °C. Sinon : 1 partout, et l'écran le dit.
- [ ] Menu et affichage du vent qui change : après `Plugins/`.
- [ ] Critères : une seule étape donne le même vol que `fixed`, au bit près ; aucun saut de plus de 0,05 m/s par ms au changement d'étape ; rejeu et point de reprise identiques ; chargement ≤ 3 s pour 8 directions ; budgets par pas de V2 inchangés.

---

## Choix validés le 28/12/2026 (décision 55)

| N° | Choix | Écart avec la conception | Si c'est non |
|---|---|---|---|
| 1 | Vent de carte **calculé au chargement**, pour la seule direction du scénario | Elle prévoit un fichier `wind.bin` pour 8 directions | Format de paquet à changer, cartes à republier, 34 Mo pour un cube de 20 m. À revoir de toute façon avec le vent qui tourne |
| 2 | Forêt freinée par ses troncs, avec 0,40 pour plancher | Elle prévoit un simple coefficient | Un coefficient unique, 0,40, sous tous les arbres |
| 3 | Pluie, neige et nuit : image seule | Conforme | — |
| 4 | Nuit rangée dans les ambiances, pas dans les météos | Elle la met dans la météo | Une météo `nuit` avec `[sun]`, qui impose alors tout le ciel |
| 5 | Batterie froide et météo changeante en dernier, lot Z | Elles sont à l'étape 5 | — |

## Risques

| Risque | Réponse |
|---|---|
| La ruine ouverte ne ressemble pas aux blocs pleins des formules | Étiquette « non calé ». La comparaison porte sur un cube plein ; les ouvertures restent [Supposé] tant que des mesures ne sont pas accessibles |
| Un vent qui change vite près d'un mur rend un parcours injouable | V2.7 avant toute mise par défaut ; `calme` reste la météo de départ |
| Le chargement s'allonge | 1 s au plus, dans le thread de chargement |
| Trop d'effets à la fois | Limite commune de 1,5 ms, chaque effet se coupe |

## Fin de chaque lot
- [ ] `scripts/verifier.sh complet`, relecture indépendante, demande en brouillon, registre et `docs/decisions.md` à jour.
