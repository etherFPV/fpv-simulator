# Maison pour petits drones (étape W3b)

Suite de `2026-12-27-interieur-etapes-1-et-3a.md`. Conception : `2026-12-27-interieur-tiny-whoop-design.md`, sections 5 et 9.

**But** : une maison d'un niveau, 3 à 8 pièces autour d'un couloir, et une course de 8 passages volée en entier.

## Règles
- Une carte d'une ou deux pièces, sans option nouvelle, garde ses octets : le plan actuel reste tel quel pour elle. Générateur toujours en 1.2.0.
- Ni la finesse limite de `dscol`, ni les seuils du petit drone ne changent.
- Toute dimension sans source publiée porte « supposé ».

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| Couloir dans la longueur, pièces de part et d'autre, une porte chacune sur le couloir | Toutes les pièces reliées par construction, sans recherche | Un autre découpage, dans une nouvelle option |
| Une porte de plus entre deux pièces voisines | Donne la boucle demandée pour une course | Une porte à retirer |
| `windows` : `none` (défaut) ou `glass` ; `open` plus tard | `open` demande un sol dehors et une limite de zone, qui n'existe pas encore | Une valeur à ajouter |
| `bar_m` sur un portique, 0,02 à 0,2 m, 0,1 par défaut | Une barre de 10 cm prend trop de place dans une porte | Aucun effet sur les cartes actuelles |
| Huit meubles : table, chaise, étagère, lit, canapé, armoire, plan de cuisine, tabouret, en pavés | Les modèles 3D viennent à l'étape W4 | Habillage plus tard |
| Vitre solide, et opaque dans le jeu pour l'instant | Le matériau transparent se fait dans `Plugins/`, avec l'aspect des cartes | — |

`style`, `doors`, `clutter`, `light` restent refusés : aucun n'a encore d'effet.

## Tâches
- [x] Essais d'abord, chacun vu échouer en cassant sa règle.
- [x] `corridor_m` (0,9 à 1,2 m) et pièces `bedroom`, `bath` ; refus nommé si une pièce fait moins de 2 m de côté.
- [x] 200 graines : pièces toutes reliées, une boucle au moins, portes libres, meubles séparés, volume fermé.
- [x] Les cinq nouveaux meubles ; en retirer un ne déplace pas les autres.
- [x] Fenêtres vitrées sur les murs extérieurs, jamais au droit d'une cloison ; la vitre arrête le drone.
- [x] `bar_m` : cadre fin, même passage compté.
- [x] `maps/interieur/maison.json` : course de 8 passages, acceptée par `drone-map check` avec la fiche du petit drone.
- [x] 20 graines de cette maison jouables : l'essai pose la course depuis les portes de chacune.
- [x] Vol complet au pilote automatique avec le vrai Betaflight : 3 tours sans choc à 70 et 85 % de l'allure estimée ; choc à 100 %. Avec le pilote en Acro : trois vols sur trois sans choc à 100 %.
- [ ] Même vol dans Unreal.
- [ ] Cartes de `maps/` identiques ; `scripts/verifier.sh complet` ; demande en brouillon.

## Points à surveiller
1. Porte du couloir face à une autre : la zone libre de 1 m de l'une ne doit pas interdire l'autre.
2. Virage dans un couloir de 1 m : 2 à 3 m/s au plus sous 2 g [calculé dans la conception].
3. Petite salle de bain : les meubles peuvent n'y pas tenir ; elle reste vide, sans refus.

## Valeurs sans source publiée
| Valeur | Étiquette |
|---|---|
| Lit 1,40 × 2,00 × 0,90 m, sommier plein | supposé |
| Canapé 2,00 × 0,90 × 0,85 m | supposé |
| Armoire 1,20 × 0,60 × 2,00 m | supposé |
| Plan de cuisine 1,80 × 0,60 × 0,90 m | supposé |
| Tabouret 0,35 × 0,35 × 0,45 m | supposé |
| Fenêtre 1,20 × 1,20 m, appui à 0,90 m ; vitre de 1 cm | supposé (vitre : conception) |
| Rien de plus haut que l'appui à moins de 0,30 m d'une fenêtre | supposé |
| Couloir de 0,9 à 1,2 m | estimé dans la conception |

## Faits
- L'essai de l'espace joignable a trouvé une armoire posée devant une fenêtre, qui fermait l'embrasure : d'où la règle des meubles hauts.
- Six règles cassées une par une (boucle, portes libres, vitres, meubles séparés, fenêtres dégagées, côté du couloir) : un essai échoue à chaque fois.
- Hors essai, 40 graines sur 40 jouables ; les 0, 2 et 3 aussi volées, 3 tours sans choc à 70 %.
- Le contrôle ne signale pas un portique retraversé sans être prévu : seul le vol l'a montré. Règle ajoutée depuis dans `map-check`.
