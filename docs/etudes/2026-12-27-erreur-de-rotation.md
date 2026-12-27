# Erreur de rotation face aux vrais vols : enquête

**En bref**
- **Établi** : l'erreur est surtout lente. Sous 2 Hz se trouvent 70 % de l'erreur au carré en roulis, 66 % en tangage, 50 % en lacet. Le modèle prévoit des couples presque constants que le vrai drone n'a pas.
- **Établi** : cause principale trouvée, le moment de translation. Notre kM est constant. Le coefficient réel est divisé par trois environ quand l'air traverse vite l'hélice, et il monte quand le drone descend ou glisse à plat.
- **Établi** : l'inertie ajustée est gonflée. Elle sert à écraser ces couples faux.
- **Établi, mais petit** : les commandes ne sont notées qu'à 100 Hz.
- **Non expliqué** : le roulis et le lacet des vols pilotés du grand circuit, le mécanisme dans l'air, et une bonne part du tangage.

Rien n'est changé dans la physique ni dans les fiches du jeu.

## Méthode
Données : 24 vols de calage TII Racing v3.0.0 (Bosello et al., 2024, CC BY 4.0), et la configuration Betaflight publiée avec eux. Contrôle lu **une seule fois**, à la fin, coefficients figés. Ces vols avaient déjà servi : c'est une confirmation, pas une preuve neuve.

Montages : 0 et 1, autonomes (circuits simples, grand circuit) ; 2 et 3, pilotés (idem). Le montage 3 a les hélices inversées et des vols plus récents.

Dans les essais par ajustement, le centrage est libre par montage. Les tableaux de `echelle.py` sont calculés en laissant chaque vol dehors à son tour.

## Où est l'erreur
Calage, fiche ajustée, rad/s² efficaces. « Décalage » : déplacement du centre de poussée qui produirait l'erreur lente.

| Axe | Réel | Erreur | Sous 2 Hz | Au-dessus | Décalage |
|---|---|---|---|---|---|
| Roulis | 23,0 | 18,8 (82 %) | 15,8 | 8,7 | 2,4 mm |
| Tangage | 9,2 | 9,5 (103 %) | 7,7 | 4,8 | 3,0 mm |
| Lacet | 6,1 | 4,5 (73 %) | 3,2 | 2,7 | sans objet |

Gain réel/modèle, qui vaudrait 1 si le modèle était juste :

| | 0 à 0,3 Hz | 0,3 à 1 Hz | 4 à 8 Hz | 8 à 14 Hz |
|---|---|---|---|---|
| Roulis, montage 1 | −0,03 | 0,69 | 1,41 | 1,44 |
| Tangage, montage 1 | 0,06 | 0,23 | 1,22 | 1,47 |
| Roulis, montage 3 | 0,05 | 0,18 | 1,23 | 1,41 |

Une erreur d'inertie, de bras de levier ou de gain moteur donnerait le **même** rapport partout. Aucune ne peut donc être la cause unique.

## Cause 1 : le moment de translation (établi)
On déduit des poussées et de la rotation le moment qui manque, puis on le divise par ΣΩ·v. Tangage, en 10⁻⁶ N·s², vitesse de côté modérée (0,06 à 0,09 de la vitesse de bout de pale). La fiche dit 5,05 partout.

| Avance axiale J | −0,4 à −0,1 | −0,1 à 0,05 | 0,05 à 0,15 | 0,15 à 0,25 | 0,25 à 0,35 | 0,35 à 0,45 |
|---|---|---|---|---|---|---|
| Autonomes | 6,7 | 5,9 | 4,3 | 3,5 | 2,6 | 1,8 |
| Pilotés | 4,9 | 4,6 | 3,9 | 2,9 | 2,2 | 1,9 |

**Essais qui auraient pu réfuter**, erreur lente en rad/s² :

| Montage | Tangage, kM constant | Table apprise **sans ce montage** | Roulis, kM constant | Table apprise sur le **tangage seul** |
|---|---|---|---|---|
| 0 | 11,3 | 4,7 | 9,3 | 4,3 |
| 1 | 15,7 | 6,9 | 8,5 | 5,6 |
| 2 | 5,5 | 4,0 | 4,1 | **7,9, pire** |
| 3 | 25,1 | 11,8 | 55,9 | 45,2 |

La loi tient donc d'un montage à l'autre en tangage. En roulis, elle réussit sur les vols autonomes et échoue sur les pilotés.

**Sens des hélices (probable).** Tourner un quadrirotor d'un quart de tour échange les sens de rotation. Avancer avec des hélices inversées ressemble alors à glisser de côté avec des hélices normales. La table du tangage inversé prédit bien le roulis normal : 3,1 au lieu de 7,9 sur le montage 2. Mais le roulis inversé reste mal prédit : 39, contre 13 avec sa propre table. Le sens joue sans doute ; il n'explique pas tout. Le montage 3 peut aussi être un drone différent.

**Mécanisme (supposé)** : gêne entre hélices, ou moment propre à chaque hélice. Ces données ne les séparent pas.

Cela explique aussi que kM ancien et nouveau tirent en sens opposés : libre, le montage 3 demande 8,2 en roulis et 2,2 en tangage. Aucune constante ne convient aux deux.

## Cause 2 : inertie gonflée (établi)
Inertie obtenue par le même ajustement, en 10⁻³ kg·m² :

| Modèle | Roulis, montage 1 | Roulis, tous | Tangage, montage 1 | Tangage, tous |
|---|---|---|---|---|
| kM constant | 3,3 | 6,2 | 7,1 | 11,6 |
| kM(J, vitesse de côté) | 3,2 | 5,0 | 4,3 | 6,1 |
| Idem, une table par sens | | 3,7 | | 5,8 |

Quand le couple lent devient plus juste, l'inertie baisse sans qu'on le lui demande. Mesurée directement entre 3 et 15 Hz sur les vols les plus vifs, elle vaut **3,0 à 3,1 en roulis** et **3,3 à 4,0 en tangage** (bornes : bruit tout en entrée, ou tout en sortie). La fiche dit 4,46 et 5,19 : trop de 45 % environ. L'inertie d'avant calage, 1,99 et 2,61, était trop faible. Sur le montage 1, la bonne inertie réduit l'erreur rapide de roulis de 13,9 à 9,6 rad/s².

En lacet, seul le rapport entre couple d'hélice et inertie est visible, et il varie de 1 à 2 selon les vols. **Aucune valeur sûre.**

## Cause 3 : commandes à 100 Hz (établi, effet limité)
Le spectre des commandes est plat de 10 à 50 Hz en vol calme, signe de repliement. Le gyro, lui, est noté à 500 Hz : il prédit de 50 à 90 % de la commande rapide sur la plupart des vols non appris (moins sur quelques-uns), car Betaflight la calcule à partir de lui. On a donc reconstruit les commandes à 500 Hz.
- En vol piloté calme, l'erreur de repliement en roulis égale le signal : 0,0017 contre 0,0016 entre 2 et 20 Hz.
- Vols fabriqués par notre modèle puis notés à 100 Hz : 12 à 40 % d'erreur au-dessus de 2 Hz, inertie gonflée de 17 % au plus.
- Gain réel : roulis 82 → 81 %, tangage 103 → 102 %. Au-dessus de 2 Hz en vol piloté calme, 1,79 → 1,64 rad/s².

## Le score en vol calme
En stationnaire, le roulis réel vaut 1,7 rad/s² et l'erreur 2,4 : 141 %, pour un centre de poussée faux de 1,1 mm. Le contrôleur annule en permanence les couples lents. La vraie accélération est donc un petit reste, et la moindre erreur dépasse 100 %. Le critère n'est pas faux, et il **ne change pas**. Il faut le lire avec l'erreur en rad/s² et par bande.

## Part de chaque cause
Erreur sur la bande entière, étapes dans cet ordre ; un autre ordre donnerait d'autres parts.

| Étape | Roulis | Tangage |
|---|---|---|
| Fiche ajustée | 82 % | 103 % |
| Commandes à 500 Hz | 81 % | 102 % |
| Inertie et centrage réajustés, kM constant (masque l'erreur) | 69 % | 83 % |
| kM variable, une table par sens | **41 %** | **65 %** |

**Contrôle, une lecture** : fiche 77 et 93 % ; kM constant réajusté 68 et 80 % ; kM variable **43 et 64 %**. Le roulis passe sous 100 % sur les 12 vols. Le tangage reste au-dessus sur 4 vols pilotés (107 à 141 %) et y empire parfois : **le critère du plan reste raté**.

### L'écart 79 % contre 93 % : résolu
Le tableau final de l'étude de calage (roulis 76 %, tangage 79 %) a été produit par un exécutable qui contenait le terme **kM × ct(j)**, celui que cette étude dit avoir rejeté. Preuve, sans relire le contrôle : on refait sur les vols de calage l'ajustement du centrage.

| Fichier de résultats du calage | Exécutable avec ct(j) | Exécutable sans, égal au code enregistré |
|---|---|---|
| « Après », 2ᵉ lecture | 20 valeurs sur 20 identiques à six chiffres | Différent (cg vertical 11,3 mm au lieu de 5,4) |
| « Avant », 2ᵉ lecture | 20 sur 20 identiques | Différent |
| « Sans kh ni kM », 2ᵉ lecture | Identique | Identique : le terme n'agit pas |

Sur le calage, le même écart apparaît : tangage 100 % sans le terme, 83 % avec. Fiche, filtre, moyenne et poids sont les mêmes. **La bonne chaîne pour la physique enregistrée est celle sans ct(j)** : sa première lecture de contrôle donnait 78 / 91 / 74 %. Mes 93 % combinent le centrage ajusté avec ct(j) et un modèle sans ct(j) : ce mélange est à écarter aussi. L'axe ne change pas (8,6 %).

## Causes écartées
| Piste | Raison |
|---|---|
| Ordre des moteurs, signes, unités, échelle du gyro | Bons signes sur les 24 vols ; gyro et capture à 5 % près au pire |
| Bruit du gyro | Environ 0,1 rad/s² estimé, contre 2 à 40 mesurés. La capture dérivée, elle, est trop bruitée pour servir de référence |
| Dérive d'horloge | Quelques millisecondes au plus en mouvement |
| Filtres de 40 et 60 Hz absents du modèle | Le filtre du gyro change l'amplitude de 1,2 % au plus à 20 Hz. Celui de 40 Hz ne touche pas la rotation |
| Retard des moteurs | Meilleur décalage nul sur les montages 0 et 1. Sur le 2, +10 ms feraient passer le roulis rapide de 67 à 60 % : retard ajusté de ce montage douteux |
| Effet gyroscopique des rotors | 0,3 à 2 rad/s², déjà modélisé ; 5,7 en tangage du montage 3 |
| Centre de gravité seul | Il est libre dans les essais, l'erreur reste. Le cg vertical ajusté va de 5 à 21 mm selon le montage : il absorbait aussi une erreur aérodynamique |
| Moteurs inclinés comme cause du lacet | Il faudrait un biais de signe opposé entre hélices normales et inversées |

**Commandes** : d'après la configuration publiée (Betaflight 4.3.1, `thrust_linear = 30`, `vbat_sag_compensation = 100`), la valeur notée est **probablement** la sortie finale vers l'ESC. La bonne poussée totale va dans ce sens ; le code n'a pas été relu.

## Essai de la correction simple : protocole écrit avant la mesure
**Forme.** Pour chaque hélice, `τ = s·kM·f(J)·Ω·(v⊥y ; −v⊥x)`, avec `f(J) = 1 − J/J₀`, bornée entre 0 et 1, et `J = 2π·Vax/(Ω·D)`. Deux paramètres, kM et J₀, communs à tous les montages et aux deux sens d'hélices. J₀ n'est pas fixé d'après les tableaux ci-dessus : il est ajusté.

**Comparés** : kM constant ; `kM·f(J)` ; `kM·ct(J)` ; table complète J × vitesse de côté (borne haute). Pour chacun : kM et inertie ajustés ensemble, puis une seconde fois avec l'inertie imposée à 3,1 et 3,6·10⁻³ (mesurée entre 3 et 15 Hz). Mêmes poids que le calage, `duty` 0,029, commandes d'origine à 100 Hz.

**Validation.** Un montage est laissé de côté. Les paramètres communs viennent des trois autres ; seuls son centrage, son retard et sa masse sont ajustés sur lui. Les quatre montages mis de côté forment le résultat. Vols de calage seulement.

**Règle.** Face à kM constant, réajusté de la même façon, `kM·f(J)` n'est adopté que si, dans la validation et avec les **deux** choix d'inertie :
1. en roulis **et** en tangage, l'erreur moyenne baisse, d'au moins 5 % en relatif pour leur moyenne ;
2. en roulis **et** en tangage, au moins 16 vols sur 24 progressent ;
3. sur les cinq grandeurs, aucun régime n'empire de plus de 2 points ;
4. aucune énergie n'est créée.

Une réussite sur le calage ne suffirait pas : il faudrait encore des vols neufs.

## Ce qui reste inconnu
- Roulis à forte glissade du montage 3 : moment environ deux fois plus grand qu'en tangage.
- Lacet du montage 3 : 165 % d'erreur, presque toute lente. La diagonale avant droit et arrière gauche porte 52 à 55 % de la poussée sur tous les vols. Des moteurs plus faibles sur cette diagonale ont le bon signe, mais ne corrigent que 299 → 235 %.
- Reste du tangage, surtout en vol piloté calme.
- Air brassé de la salle et déformation du châssis : non testés.

## Correction proposée
1. Remplacer kM constant par `kM·f(J)`, décroissante, de 1 en J = 0 à environ 0,4 en J = 0,4. Au-delà de 0,45 : aucune donnée. Ne pas ajouter le sens des hélices tant qu'il n'est que probable.
2. Prendre l'inertie de la géométrie ou des hautes fréquences, jamais d'un ajustement sur toute la bande.
3. **Gain attendu** : l'erreur lente de tangage divisée par 1,4 à 2,4 selon le montage. Le gain avec `f(J)` seule n'a pas été mesuré.
4. **Vérifier** : règles du plan inchangées (terme nouveau, énergie jamais créée, aucun régime qui empire), sur des vols jamais lus. Les 12 vols de contrôle sont usés. Chercher des journaux à 500 Hz ou plus, avec régime moteur mesuré.

## Pour le pilote du jeu
- Betaflight corrige ces couples lents. Le pilote ne les verrait pas comme une rotation fausse, mais comme une mauvaise répartition entre moteurs avant et arrière.
- **[Supposé]** À grande vitesse, le drone cabre trop dans le jeu : les moteurs arrière travaillent trop et saturent trop tôt. En descente ou en glissade, l'effet est sans doute trop faible.
- L'inertie agit sur la vivacité. Celle du drone mesuré ne se transpose pas au drone du jeu.

## Refaire
Scripts : `essais/rotation/` (Python, numpy et scipy). Variables : `SCRIPTS` (ce dossier), `TII` (CSV publiés), `TRAVAIL` (hors du dépôt).
1. `drone-compare … --dump "$TRAVAIL/dump"`.
2. `mkrecon.py` écrit les commandes à 500 Hz dans `tii500` ; relancer 1 dessus, vers `dump500`.
3. `bande`, `bilan` : fréquences, parts, vol fabriqué, retard. `km`, `km2`, `swap` : moment de translation. `hf`, `echelle` : inertie. `recon` : repliement. `diag` : lacet. `horloge` : gyro et capture.
