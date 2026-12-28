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
- [ ] Essais d'abord, chacun vu échouer en cassant sa règle.
- [ ] `corridor_m` (0,9 à 1,2 m) et pièces `bedroom`, `bath` ; refus nommé si une pièce fait moins de 2 m de côté.
- [ ] 200 graines : pièces toutes reliées, une boucle au moins, portes libres, meubles séparés, volume fermé.
- [ ] Les cinq nouveaux meubles ; en retirer un ne déplace pas les autres.
- [ ] Fenêtres vitrées sur les murs extérieurs, jamais au droit d'une cloison ; la vitre arrête le drone.
- [ ] `bar_m` : cadre fin, même passage compté.
- [ ] `maps/interieur/maison.json` : course de 8 passages, acceptée par `drone-map check` avec la fiche du petit drone.
- [ ] 20 graines de cette maison jouables. **À préciser en codant** : la course dépend de la place des portes ; chaque graine a donc un parcours calculé par l'essai depuis les portes.
- [ ] Vol complet au pilote automatique avec le vrai Betaflight, puis dans Unreal quand le verrou est libre.
- [ ] Cartes de `maps/` identiques ; `scripts/verifier.sh complet` ; demande en brouillon.

## Points à surveiller
1. Porte du couloir face à une autre : la zone libre de 1 m de l'une ne doit pas interdire l'autre.
2. Virage dans un couloir de 1 m : 2 à 3 m/s au plus sous 2 g [calculé dans la conception].
3. Petite salle de bain : les meubles peuvent n'y pas tenir ; elle reste vide, sans refus.
