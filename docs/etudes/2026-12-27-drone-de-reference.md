# Drone de référence : ce qu'il permet d'affirmer

Troisième drone pilotable : « 5 pouces de référence » (« Reference 5-inch » en anglais), celui des vols publiés TII Racing. Identifiant : `etherfpv.base/reference-5inch-6s`. Fiche `extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml`, réglages `extensions/etherfpv.base/data/drones/reference-5inch-6s/betaflight.txt`. **Non calé** : poussée comparée à de vrais vols, rotations non calées.

## Limites fixées avant les essais
Écrites avant de lancer le modèle. Deux exceptions. Les points du banc avaient déjà été calculés à la main en choisissant la limite de courant (plein gaz, puis 20 % des gaz). Le résultat de la force axiale était prévisible : l'étude de calage donnait déjà 8,5 % sur les mêmes vols, avec presque la même fiche.

| Essai | Référence | Limite | Origine de la limite |
|---|---|---|---|
| Plein gaz au banc, 24,6 V : régime, poussée, courant | 31 628 tr/min, 2 025 g, 52,7 A | 5 % | Conception, section 12 |
| Autres points du banc, à poussée égale : régime, courant | Banc publié | 5 % | La même |
| Régime en stationnaire | 1 148 rad/s, déduit du point le plus bas du banc | 5 % | La même |
| Poussée/poids, drone fixe, batterie pleine, après 1 s | 7,5, mesuré au capteur de force | 10 % | Supposée : état de la batterie non publié |
| Vitesse maximale en palier, batterie pleine, après 10 s | 179 km/h, mesurée dehors | 10 % | Supposée : vent et méthode non publiés |
| Betaflight : stationnaire, taux de rotation, cadence, rejeu | Réglages publiés | 0,3 m et 6 % ; 5 % ; 0,99 ; identique | Conception, section 12, et `scripts/vols.sh` |
| Force axiale sur les 24 vols de **calage** | Vols réels | 15 % et mieux que la loi simple, chaque vol | Étape 7 |

Un essai raté est écrit ici ; aucune valeur n'est changée pour le faire passer.

## Résultats
| Essai | Mesuré | Verdict |
|---|---|---|
| Plein gaz au banc | 31 570 tr/min, 1 984 g, 52,7 A : −0,2 %, −2 %, 0 % | Atteint |
| Points de 20, 40, 60 et 80 % des gaz, à poussée égale | Régime −4,7, −1,3, +0,2, +2,1 % ; courant −12, −5,1, −6, +12 % | Régime atteint, **courant raté** aux quatre points |
| Régime en stationnaire | 1 095 rad/s : −4,6 % | Atteint |
| Poussée/poids après 1 s | 6,41 au lieu de 7,5 : −15 % | **Raté** |
| Vitesse maximale | 150,5 km/h au lieu de 179 : −16 % | **Raté** |
| Betaflight, stationnaire | 0,01 m, 1 092 rad/s pour 1 095, 7,8 A | Atteint |
| Betaflight, six rotations à 60 % du manche | 165 à 166 °/s pour 166 | Atteint |
| Betaflight, cadence et rejeu | 0,995 ; identique | Atteint |
| Unreal, `scripts/unreal.sh essai-reference` | Portique passé, mur touché à 6,8 m/s, écart du choc 0,13 cm | Atteint |
| Force axiale, 24 vols de calage | 5,7 à 10,7 % par vol, 8,7 % en tout ; loi simple 15,7 % | Atteint |
| Rotations, mêmes vols (affichées) | Roulis 123, tangage 141, lacet 112 % ; fiche de comparaison : 84, 100 et 73 % | **Non calées** |

- **Poussée/poids** [Calculé] : la batterie tombe à 19,4 V. Avec une résistance deux fois plus faible, le modèle donnerait 7,6. La résistance (32 et 16 mΩ, supposée) est donc une suspecte. Mais les vols de calage se contredisent, d'après une relecture indépendante : selon le montage, ils préfèrent 1,25, 1 ou 0,5 fois cette valeur. Elle n'est pas changée ici ; la tension publiée des vols est étudiée à part.
- **Vitesse maximale** [Calculé] : d'abord la traînée verticale (CdA z) et la chute de poussée à grande avance. Incliné à 76°, le drone reçoit l'air à 41 m/s à travers ses hélices ; les vols de calage s'arrêtent à 19 m/s [Mesuré]. Ces deux valeurs sont donc extrapolées. La résistance ne vient qu'après : divisée par deux, elle ne donnerait que 163 km/h.
- **Conditions publiées inconnues** : ni la tension de la batterie, ni le vent, ni le palier ne sont donnés pour les 7,5 et les 179 km/h. L'écart ne peut donc pas être attribué au seul modèle.
- **Rotations** : l'inertie de la fiche de comparaison masque une partie des couples faux ; une inertie plus juste les montre. C'est attendu, voir l'étude de rotation.
- Les deux écarts ratés ont un essai automatique qui surveille la valeur du **modèle**, à 3 % ; il ne dit pas que la valeur est juste.

Refaire la mesure sur les vols de calage : `drone-compare <données> extensions/etherfpv.base/data/drones/reference-5inch-6s/physics.toml --set duty=0.029 --weights 1,1,3,.4,.4,.2 --fit cg,delay,load`. Les vols de contrôle n'ont pas été relus.

## Valeurs de la fiche
La fiche part de `config/calage/tii-racing.toml`, qui reste la fiche de comparaison, inchangée. Différences :

| Valeur | Choix | Source |
|---|---|---|
| Inertie, roulis et tangage | 3,05 et 3,65·10⁻³ kg·m² | Milieu de la mesure entre 3 et 15 Hz sur les vols de ce drone (3,0 à 3,1 ; 3,3 à 4,0). **À caler** |
| Inertie, lacet | 2,7·10⁻³ | Calculée des pièces, **supposée** |
| Courant moteur maximal | 52,7 A au lieu de 45 | Pointe publiée du moteur sur 10 s ; ESC de 55 A. Avec 45 A, le banc à plein gaz perdait 17 % de poussée. À plein gaz établi, sans effet : la chute de tension limite avant. En relance, si : du stationnaire à 90 % du régime maximal, 51 ms au lieu de 61 [Calculé] |
| Boîtes de choc | Pièces imprimées publiées | Longueurs et largeurs publiées, hauteurs supposées |
| Caméra | 9 cm devant, 5,5 cm au-dessus, 30° | Position et angle des vols pilotés publiés ; champ supposé |

Aucune inertie publiée n'a été trouvée. Calcul par les pièces : moteurs 33,8 g et batterie 222 g (publiés), diagonale 215 mm, le reste supposé ; roulis 1,6 à 2,7, tangage 1,9 à 3,3, lacet 2,5 à 2,9·10⁻³ selon la répartition. Le calcul central donne un quart à un tiers de moins que la mesure en roulis et en tangage : le lacet peut donc être trop faible aussi.

λ, kh et kM sont ajustés sur 24 vols de ce drone et restent **à caler**. kM est constant, alors que le vrai moment dépend de l'avance de l'hélice. Le décalage de commande de 2,9 %, ajusté dans la comparaison, n'existe pas dans le jeu : à gaz égaux, la poussée du jeu est un peu plus faible.

Pas de dégâts pour ce drone : aucune solidité publiée, la section `[damage]` est absente.

## Réglages Betaflight
Source : `quadrotor/BTFL_cli_backup.txt` du dépôt publié avec les vols, Betaflight 4.3.1. Licence : le README place le jeu de données sous CC BY 4.0, le fichier LICENSE du dépôt est MIT ; les deux permettent cet usage en citant la source. Seules des valeurs de réglage sont reprises.

| Repris | Adapté ou non repris |
|---|---|
| P, I et D des trois axes, feedforward nul | `d_min` n'existe plus : égal à D dans la source, il devient `d_max` égal à D. D constant dans les deux cas |
| `thrust_linear = 30` | Formule changée depuis la 4.3 : vers 20 % de commande, gain environ 8 % plus fort [Calculé] |
| Lissage des manches (25) | `vbat_sag_compensation = 100` : sans effet dans SITL, qui lit 0 V |
| Profil de rotation 0 : 160 °/s au centre, 533 au maximum | Profil 1, actif dans la source : 462 °/s, linéaire. Sa forme est celle d'un ordre d'ordinateur, comme dans le contrôleur publié ; il serait très vif au centre pour une main |
| | Filtre RPM, notch dynamique, DShot : absents de SITL |
| | Voies, récepteur, capteurs, tension : propres au matériel, remplacés par ceux du jeu |

- `anti_gravity` et la baisse de D à bas régime ont changé depuis la 4.3 : valeurs d'usine de la version du jeu.
- **Rotations du pilote non expliquées** : sur les vols pilotés du grand circuit, le roulis tient environ 740 à 760 °/s, plus que les deux profils publiés. Le fichier publié n'est donc sans doute pas exactement celui de ces vols.

## Ce que ce drone permet d'affirmer
- La force selon l'axe des hélices, pour des commandes données, est comparée à de vrais vols jusqu'à 22 m/s, avec 8,7 % d'erreur sur les vols de calage. C'est la même erreur que celle de la fiche de comparaison, à 0,2 point près. Hors gravité, elle vaut 19 %. **Ce n'est pas une comparaison indépendante** : λ, kh, kM et CdA z ont été ajustés sur ces mêmes 24 vols. Centrage, retard et masse y sont en plus réajustés par montage, et la masse du montage 3 arrive en butée, à +5 %.
- Régime et poussée à plein gaz sont cohérents avec le banc publié de son moteur et de son hélice. **Ce n'est pas une preuve** : kf, kq, R_eff et I0 sont tirés de ce même banc, et le courant y est en butée à 52,7 A, la valeur du banc.
- Masse, KV, hélice, diagonale, batterie, caméra et réglages Betaflight sont ceux d'un drone réel décrit publiquement.

## Ce qu'il ne permet pas
- Dire que le drone est réaliste ou validé. Ses rotations ne sont pas calées, son lacet encore moins.
- Juger la vitesse de pointe, la tenue de la batterie ou l'autonomie : les deux essais à plein gaz sont ratés.
- Parler des 5 pouces en général, ni du petit drone : tout vient d'un seul drone et d'une seule salle.
- Juger les descentes dans son propre air (propwash) ou les dégâts : non modélisés ici.

## Pour le pilote, face au 5 pouces actuel
Calculé, mêmes conditions :

| | 5 pouces | Référence |
|---|---|---|
| Masse | 700 g | 870 g |
| Poussée/poids après 1 s | 7,6 | 6,4 |
| Vitesse maximale | 143 km/h | 151 km/h |
| Courant en stationnaire | 5,6 A | 7,8 A |
| Temps pour atteindre 200 °/s, 10 points de gaz d'écart, sans Betaflight : roulis, tangage, lacet | 34, 41, 95 ms | 46, 52, 63 ms |
| Rotation au centre du manche, puis au maximum | 70, 670 °/s | 160, 533 °/s |
| Angle de caméra | 25° | 30° |

Il est plus lourd, relance moins fort et change de rotation moins vite, mais répond plus vivement près du centre des manches. Le lacet plus rapide dépend d'une inertie supposée : à ne pas prendre pour un fait.
