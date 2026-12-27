# Calage de la physique sur de vrais vols, étape 7 : plan

**But** : mesurer puis réduire l'écart entre notre physique et de vrais vols publiés.

**Documents** : noyau de vol, sections 7, 11, 12 et 14 ; atelier de drones, section 8 (méthode et critères). Règles de test : `docs/tests.md`. Résultats : `docs/etudes/2026-12-27-calage-vols-reels.md`.

Écrit **avant toute mesure de cette étape**. Une étude passée, sur les vols 02a, 08a, 17a et 13p, a déjà donné kh, λ et kM.

## Données
| Source | Licence | Usage |
|---|---|---|
| [TII Racing](https://github.com/tii-racing/drone-racing-dataset) v3.0.0, 36 vols : capture de mouvement, commandes moteur, tension, gyro | CC BY 4.0, lue dans le README | Calage et contrôle |
| [Time-Optimal Planning](https://zenodo.org/records/5042945), 4 vols autonomes d'un autre drone : capture de mouvement seule | CC0, lue sur la page | Contrôle de la traînée sur un autre drone |
| Banc 2207 1950 KV déjà cité dans la conception | Valeurs citées | Contrôle du moteur |
| NeuroBEM | Aucune trouvée | **Non utilisé** |

Rien n'est copié dans le dépôt. Seule la liste des fichiers utiles est lue dans l'archive de 17 Go.

**Séparation, par vols entiers**, fixée par le numéro et non par le résultat. Chaque série de six vols a le même parcours et le même type de pilote :
- **contrôle** : 3ᵉ et 4ᵉ de chaque série : 03, 04, 09, 10, 15, 16, autonomes (`a`) et pilotés (`p`), soit 12 vols ;
- **calage** : les 24 autres, dont les quatre déjà étudiés.

Limite notée après coup : contrôle et calage viennent des mêmes séances. Le contrôle n'est donc pas indépendant.

Un vol n'est écarté que pour un défaut des données (capture perdue, configuration différente), écrit dans la fiche avec sa raison.

## Critères, fixés avant la mesure
Référence : capture de mouvement, jamais l'accéléromètre, filtré par Betaflight. Horloges recalées vol par vol par corrélation avec le gyro. Filtre de 20 Hz sans déphasage, le même pour le modèle et la mesure. Hauteur supérieure à 0,3 m, moteurs en marche. Erreur = écart quadratique moyen rapporté à la valeur quadratique moyenne de la mesure : 100 % équivaut à prédire zéro.

| Grandeur | Réussite | Origine |
|---|---|---|
| Force spécifique selon l'axe des hélices | 15 % au plus **et** mieux que `a·Σu + b·Σu²`, sur chaque vol de contrôle | Atelier, section 8 |
| Accélérations angulaires, par axe | Mieux que zéro (moins de 100 %) sur chaque vol de contrôle ; valeur affichée | Noyau, section 7, faiblesses connues |
| Force horizontale dans le corps | Affichée, comparée à zéro et au modèle sans kh ni kM | Atelier, section 8 |
| Vitesse après 1 s, attitude après 0,2 s | Affichées, comparées à une prédiction triviale | Atelier, section 8 |

**Une correction n'est gardée que si**, sur les vols de contrôle : l'erreur moyenne baisse, au moins deux vols sur trois progressent, et aucun régime de vol n'empire de plus de 2 points. Un **terme nouveau** doit en plus gagner au moins 5 % de l'erreur (en relatif) et ne jamais créer d'énergie. Les seuils ne bougent pas après la mesure.

**Écart constaté** : l'ensemble calé respecte cette règle sur l'axe, pas en rotation (tangage en stationnaire +18 points, lacet moins bon sur 8 vols sur 12). λ seul ne la respecte pas non plus (tangage 120 → 131 % sur les vols de calage). Rien n'est donc repris dans le jeu ; λ reste candidat. Détail dans la fiche.

**Régimes de vol** (non exclusifs) : stationnaire (moins de 1 m/s, force axiale à 10 % de g) ; vitesse (plus de 12 m/s) ; virage serré (plus de 3 g) ; plein gaz (commande moyenne au-dessus de 0,8) ; bas régime (commande moyenne sous 0,15).

## Points à surveiller
1. kf et R_eff ne se séparent pas sans régime moteur mesuré : seule leur combinaison est jugée.
2. Hélices en sens inverse sur certains vols : le sens du lacet est contrôlé vol par vol.
3. Un bon score par surajustement : peu de paramètres, stabilité d'un groupe de vols à l'autre.
4. Le drone mesuré (870 g, 2020 KV) n'est pas celui du jeu (700 g, 1900 KV) : seuls des rapports sans dimension se transposent.

## Tâches
- [x] 1. Outil `drone-compare` : lecture des CSV, recalage, rejeu par `drone_core::step`, erreurs par régime, références triviales. Essais : un vol fabriqué par notre modèle redonne une erreur nulle ; un décalage d'horloge ou un repère faux est retrouvé.
- [x] 2. Fiche du drone TII, écart actuel par vol et par régime.
- [x] 3. Causes classées, terme par terme.
- [x] 4. Calage sur les vols de calage, puis **une** lecture des vols de contrôle par changement proposé. Écart : une seconde lecture, faite par erreur avec un exécutable périmé, est écartée ; voir la fiche.
- [x] 5. Report sur le drone du jeu : examiné, aucun coefficient repris. λ = 4,06·10⁻⁵ candidat, à juger avec kM.
- [x] 6. Étude du propwash, sans code.
- [x] 7. Fiche publique et contrôle complet.
