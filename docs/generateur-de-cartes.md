# Générateur de cartes

Générateur procédural de cartes pour drones FPV. Un humain s'en sert par la commande `drone-map`, un agent IA par son serveur MCP. Il fonctionne sans Unreal Engine.

> **État** : terrains, bâtiments, câbles, parcours, retouches, contrôle, dessin et serveur MCP fonctionnent. Aucun essai avec un agent IA réel n'a encore été fait.

`drone-map help` donne toutes les commandes. Les cartes vont dans `~/.local/share/drone-simul`, ou dans le dossier donné par `--workspace`.

## Brancher un agent

Compiler, puis ajouter le serveur au fichier `.mcp.json` du projet :

```sh
cd rust && cargo build --release -p map-cli
```

```json
"drone-map": {
  "type": "stdio",
  "command": "/chemin/vers/le/depot/rust/target/release/drone-map",
  "args": ["mcp"]
}
```

| Outil | Rôle |
|---|---|
| `map_catalog` | gabarits, couches, bornes, valeurs par défaut, exemple complet |
| `map_create` | nouvelle carte, ou copie d'une révision |
| `map_get` | résumé, document, objets et passages du décor, historique, différences |
| `map_edit` | lot de petites opérations : toutes appliquées, ou aucune |
| `map_generate` | dit si la carte se construit, et prépare le paquet à essayer en vol |
| `map_validate` | contrôle pour un drone, le 5 pouces par défaut : verdict, durée estimée, problèmes |
| `map_render` | image : plan, coupe, vue inclinée, vue du pilote, avec les problèmes numérotés |
| `map_publish` | contrôle la dernière révision et rend la commande de publication. **Ne publie pas** : c'est à l'utilisateur de la lancer |
| `map_discard` | met une carte à la corbeille, ou l'en reprend avec `restore` |

## Corbeille

```bash
drone-map discard ma-carte --base 3
drone-map trash                              nom, numéro, dernière révision
drone-map restore ma-carte --base 3          la dernière jetée sous ce nom ; --numero K pour une autre
```

La carte part entière dans `maps/.trash/`, avec ses révisions et ses paquets publiés, et son nom redevient libre. Aucun programme n'efface la corbeille : la vider revient à l'utilisateur, à la main. Un dossier de travail tient 1 000 cartes, sans compter la corbeille. `map_catalog`, sorte `trash`, donne ce qui peut revenir.

## Carte de vol libre

Une carte sans parcours le déclare par zéro tour et une liste de passages vide ; le reste du bloc `course` ne change pas :

```json
"course": { "laps": 0, "passes": [], "finish": 0, "elements": [],
            "target_lap_s": 60, "v_max_mps": 18, "start": { "xy_m": [20, 15], "yaw_deg": 0 } }
```

Le contrôle porte alors sur le départ, et signale par un avertissement un portique trop petit, enterré, ou plusieurs portiques sans passage ; la carte est dite « contrôlée pour le vol libre », sans promettre de parcours. Une liste de passages vide avec un nombre de tours est un oubli : la carte est refusée au contrôle.

## Bâtiment abandonné moins régulier

Options de `building.bando`, vides par défaut. Une carte qui ne les utilise pas ne change pas.

```json
"windows": [
  { "width_m": 2.4, "height_m": 1.6, "bottom_m": 0.9, "share": 50 },
  { "width_m": 1.25, "height_m": 1.25, "bottom_m": 1.0, "share": 15 }
],
"shafts": [{ "bay": [4, 2], "slabs": [0, 3] }],
"floor_heights_m": [6.75, 3.5, 3.5, 3.5]
```

- `windows` : tailles des fenêtres de façade. `share` est un poids dans le tirage, pas un pourcentage. Il reste au moins 10 cm de mur de chaque côté et au-dessus.
- `shafts` : dalles trouées d'une même travée, de la première à la dernière. La dalle 0 est le plafond du rez-de-chaussée.
- `floor_heights_m` : une hauteur par étage, de bas en haut.

Pour une ruine, deux options de plus :

```json
"broken": 0.7,
"collapses": [{ "corner": "south_east", "bays": [3, 3], "floor": 1 }]
```

- `broken` : part des dalles trouées et des murs pleins de façade qui ont un bord irrégulier. L'escalier et les puits gardent un trou net.
- `collapses` : angles effondrés, 4 au plus. `corner` vaut `south_west`, `south_east`, `north_west` ou `north_east`, avant rotation du bâtiment. La travée d'angle perd l'étage `floor` et ceux du dessus, puis un étage de moins par travée en s'éloignant. Un pan de dalle incliné repose sur chaque terrasse pleine.

  Une cloison appartient à la travée de l'ouest ou du sud et tombe avec elle : après un effondrement à l'ouest ou au sud, l'intérieur des travées voisines est à découvert ; à l'est ou au nord, leurs cloisons restent.
- `walls` : `plaster` (enduit, par défaut) ou `brick`.
- `ground_slab` : `true` pose une dalle de béton au rez-de-chaussée, `<couche>/sol`. Sans elle, on y voit l'herbe. Le bâtiment, et le départ ou les portiques placés dedans, reposent sur elle, 2 cm au-dessus du terrain.

Une petite fenêtre s'affiche même si le drone n'y passe pas : seul le contrôle dit si un parcours est volable.

## Poser un mur, un filet ou une lampe

```json
"overrides": [{ "id": "lampe-1", "op": "add", "target": "hangar/lampe-1",
  "offset_m": [4, 2, 5], "size_m": [1, 0.3, 0.1], "material": "lamp" }]
```

- La pièce s'accroche à une couche de décor, jamais au terrain. `offset_m` part de l'origine de cette couche, hauteur comprise. `size_m` : longueur, épaisseur, hauteur.
- `opening` : trou dans la pièce, de 25 cm au moins. Un petit trou est accepté ici, puis jugé au contrôle selon le drone : 25 cm pour le petit drone et 90 cm pour le 5 pouces en profil expert, 40 cm et 1,5 m en profil standard.
- `material` : `plaster` (par défaut), `concrete`, `brick`, `steel`, `net`, `lamp`. Toutes arrêtent le drone.
- `net` laisse passer la lumière et le regard. La pluie et le vent passent aussi, sans être freinés [supposé].
- `lamp` : 64 au plus posées dans le document, et 256 au plus par carte avec les plafonniers des maisons. Le générateur refuse au-delà, et la lecture d'un paquet aussi. Mesuré : 8 au plus dans les cartes livrées et sur 500 graines de la maison ; 135 dans la plus grande maison permise. **Le jeu ne les traite pas encore comme prévu** : il les allume toutes, même le jour. Il n'en allumera que 8, les plus proches, et seulement la nuit.

## Ajouter un modèle 3D

```bash
drone-map module add mur.glb --proxy mur-collision.glb --licence CC0-1.0 --source https://exemple.org/mur
drone-map module list
```

Réservé à l'humain : le serveur pour agents IA n'a pas cet outil. Le modèle et sa collision doivent se ressembler à 5 cm près, dans les deux sens. La mesure ne donne jamais moins que le vrai écart. Un refus dit où il est le plus grand.

Pour qu'un modèle passe : sur les grandes faces planes, collision confondue avec le visuel. Une grande façade plate très découpée, à 3 cm de sa collision, est refusée car trop longue à mesurer.

- Licences : CC0-1.0, CC-BY-4.0 (avec `--auteur`), MIT, Apache-2.0. Les adresses d'Epic, Fab et Quixel sont refusées. Le programme ne reconnaît pas un fichier copié ailleurs : vérifier la source reste à votre charge.
- Fichier `.glb` seul, en triangles, sans compression, animation ni squelette, 64 Mio et 200 000 triangles au plus. Unité : le mètre.
- Un modèle rangé ne change plus. Aucune carte ne sait encore s'en servir.

## Une maison pour petits drones

```json
{ "id": "maison", "gen": "building.interior",
  "params": { "size_m": [11, 8], "corridor_m": 1.0, "windows": "glass",
    "rooms": [["living", "kitchen", "bedroom", "bedroom", "bath"]] } }
```

- `corridor_m` : 0,9 à 1,2 m. Le couloir suit le plus long côté ; la première moitié des 3 à 8 pièces est au sud (ou à l'ouest), le reste en face. Chaque pièce a sa porte sur le couloir, et une porte de plus relie les deux premières. Sans `corridor_m` : une ou deux pièces.
- `rooms` : `living`, `kitchen`, `bedroom`, `bath`. Une pièce fait 2 m de côté au moins. Un meuble qui ne tient pas est retiré.
- `windows` : `glass` met une fenêtre par pièce. La vitre arrête le drone ; le jeu la montre encore opaque.
- Les portes sont dans `<couche>/e0/p<pièce>/cloison` et `<couche>/e0/cloison0` : `drone-map objects` donne le milieu de chaque seuil, pour y poser un portique.
- `bar_m`, sur un portique : barres de 0,02 à 0,2 m d'épaisseur, 0,1 sinon.

## Le tracé pour les adversaires

```
drone-map trace ma-carte …/published/1.0.0.dsmap --drone 5inch-6s
```

Écrit `1.0.0.etherfpv.base+5inch-6s.trace.json` à côté du paquet, qui ne change pas ; chaque drone a son fichier : points, vitesses et passages d'un tour, pour les drones pilotés par l'ordinateur. Il ne vaut que pour cette carte et ce drone ; la lecture refuse tout autre. Le document doit redonner exactement la carte du paquet, et le parcours être accepté par le contrôle. Un vol libre n'a pas de tracé. Un lien vers un paquet est refusé : donner son vrai dossier.

Pour une carte livrée dans une extension : `create` avec son document (`maps/tests/anneau-10.json`, `maps/base/bando.json`), puis `trace` avec son paquet. Le fichier est une nouvelle pièce de l'extension : elle est à sceller de nouveau.

## Une forêt autour du parcours

```json
{ "id": "bois", "gen": "vegetation.forest",
  "params": { "density_per_ha": 400, "corridor_m": 2.2, "fallen_trunks": 2 } }
```

Poser d'abord les portiques et les points de contournement : les arbres se sèment autour de la ligne de vol, jamais dessus. Déplacer un portique ne ressème que les arbres proches de l'ancien et du nouveau tracé. La carte ne contient que les troncs. Le jeu pose un arbre au sommet de chacun, comme décor : le drone traverse ses branches et ses feuilles, et le contrôle de la carte n'en tient pas compte, même s'il cache un portique vu de haut.

- `corridor_m` : largeur libre de tronc à tronc, 1,16 à 10 m, 2,2 sinon. Pour un 5 pouces, le contrôle en demande 1,96 en profil standard et 1,16 en expert.
- `density_per_ha` : 0 à 1 000 arbres par hectare, 400 sinon ; deux fois plus serrés à moins de 3 m du couloir. De gros troncs en permettent moins, 462 pour 0,8 m de rayon : au-delà, la carte est refusée et le message donne le maximum.
- `trunk_radius_m` : rayon à la base des plus gros troncs, 0,1 à 0,8 m. `clear_trunk_m` : leur hauteur, 2 à 12 m.
- `fallen_trunks` : troncs couchés en travers du couloir, 0 à 20, 2 sinon. Le tracé doit les survoler à 1 m au moins, sur un sol presque plat, loin des portiques, du départ, des bâtiments et du bord. S'il manque des places, la carte est refusée et le message compte celles que chaque règle écarte.
- `solid_branches` : `none` (par défaut) ou `trunk`. Avec `trunk`, la suite du tronc au-dessus de `clear_trunk_m` arrête le drone, jusqu'à 5 cm de diamètre ; branches et feuilles se traversent. Chaque arbre a alors un second objet, `<arbre>/cime`. Retirer, déplacer ou remplacer l'arbre emporte sa cime. La cime laisse libres le couloir, les portiques et les bâtiments : au besoin elle change de tour ou de modèle. `trunk_radius_m` vaut alors 0,2 m au moins. Le jeu affiche alors l'arbre qui correspond à cette forme ; sans décors installés, la forme elle-même, en écorce. Pour le vent, la cime prolonge son tronc : l'arbre freine sur toute sa hauteur. Si la forêt est alors trop grande pour ce calcul (2 millions de cases), seuls les troncs freinent, avec les bâtiments, et un message le dit au départ du vol. Mesuré par vent de 225° : 400 × 400 m avec des troncs de 7 m, 250 × 250 m avec des troncs de 12 m. Le résultat dépend du sens du vent : entier à 270° sur ces deux forêts.
- Clés : `<couche>/<case>/<candidat>` pour un arbre semé, `<couche>/virage/<passage>` pour celui qui se dresse devant un virage, `<couche>/couche/<passage>` pour un tronc couché. Une retouche peut en retirer un.

## Ce que vaut un rapport de contrôle

- **Pour un drone** : le verdict ne vaut que pour le drone nommé dans le rapport. Le jeu affiche « non contrôlée » tant qu'il ne compare pas ce drone à celui du joueur.
- **Pour une carte** : le rapport porte l'empreinte de la carte ; celui d'une autre carte est refusé à la lecture. Cela évite une erreur, pas une fraude : sans signature, un faux rapport complet reste possible.
- **Durée du tour** : c'est une estimation, non prouvée pour chaque carte. Le vol d'essai automatique sait suivre un tracé à 100 % de cette vitesse.
- **Limite connue** : le contrôle suppose que le drone se retourne aussitôt, et ne compte pas la poussée des moteurs pendant qu'il tourne. Quand la poussée doit s'inverser puis revenir en moins d'une demi-seconde, le vol s'écarte plus que la marge et peut toucher : voir `maps/freestyle/essais-tour/README.md`.

## Sécurité

Ce que le serveur garantit lui-même :
- il parle par l'entrée et la sortie standard, sans port réseau ;
- aucun outil ne prend un chemin, une extension, une commande ou une adresse ; il n'écrit que dans le dossier de travail, et refuse un dossier remplacé par un lien ;
- une modification faite sur une révision dépassée est refusée ; celle d'un élément verrouillé aussi, tant que l'agent ne l'a pas déverrouillé, ce que la réponse signale ;
- chaque appel tourne dans un programme séparé : 10 minutes et 8 Gio au plus (`--delai`, `--memoire`), deux calculs lourds à la fois, arrêt à l'annulation ou à la fin du serveur ;
- les textes écrits par des auteurs de cartes sont rendus à part, bornés, et leurs caractères invisibles sont montrés ;
- chaque appel est noté dans `maps/.appels.jsonl`, chaque révision dans `maps/journal.jsonl`.

**Ce qu'il ne peut pas empêcher** : un agent qui dispose aussi d'un terminal ou d'outils d'écriture peut lancer `drone-map` lui-même ou modifier les fichiers. Des règles d'interdiction dans les réglages de Claude Code (`.claude/settings.json`) réduisent ce risque :

```json
{
  "permissions": {
    "deny": [
      "Bash(drone-map *)",
      "Bash(*/drone-map *)",
      "Edit(~/.local/share/drone-simul/**)"
    ]
  }
}
```

Ces règles ne sont pas infranchissables : elles comparent le texte des commandes, et un script ou un autre programme les contourne. Pour une vraie séparation, lancer l'agent sans terminal ni outil d'écriture, comme le fait `essais/agents/essai.sh`.

Le serveur ne protège pas non plus contre un programme local qui échangerait un dossier contre un lien juste entre le contrôle et l'écriture : ce programme a déjà les droits de l'utilisateur.

## Essai avec un agent réel

`essais/agents/essai.sh` lance 6 demandes, 3 fois chacune, puis `noter.py` les note : dernière révision contrôlée sans erreur, nombres demandés respectés, 6 contrôles au plus. Cet essai est payant : sans `--payer`, il affiche seulement ce qu'il ferait.
