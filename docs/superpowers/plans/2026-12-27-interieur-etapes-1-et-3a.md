# Intérieur et petits drones carénés, étapes W1 et W3a : plan

**But** : choisir un whoop de 65 mm au lancement, décoller du sol d'une petite maison générée, passer une porte puis sous une table, dans Unreal.

**Document** : conception « Cartes d'intérieur et petits drones carénés », approuvée par l'utilisateur le 27/12/2026. Règles de test : `docs/tests.md`.

**Branche** : `interieur-etape-1`, partie de `degats-etape-1` car les deux touchent l'API C et le plugin. À fusionner après elle.

## Contraintes communes
- Le vol du 5 pouces et l'empreinte de sa fiche ne changent pas d'un bit.
- Aucun nom de fabricant ou de modèle dans le dépôt : « Whoop 65 mm 1S », valeurs « suppose ».
- `map-core` : calcul pur, trigonométrie par `libm`, mêmes octets pour un même document, champ inconnu refusé.
- Nouveaux matériaux ajoutés à la fin de la table, en une seule fois, avec une version du générateur.
- Limite de finesse de `dscol` inchangée.

## Décisions
| Décision | Raison | Si c'est faux |
|---|---|---|
| La fiche du whoop n'a pas de section `[damage]` ; le jeu vole alors sans dégâts | Seuils du 5 pouces sans valeur ici ; aucune donnée publiée | Ajouter la section |
| La caméra passe du fichier au jeu par une fonction de l'API C, version 6 | Un seul lecteur du fichier TOML | Une fonction à retirer |
| Le drone se choisit par `-DroneModele=`, 5 pouces par défaut | L'écran de choix vient avec les menus | Option gardée pour les essais |
| Meubles de W3a en pavés, sans modèle 3D | Jouable et testable d'abord | Habillage à l'étape W4 |

## Points à surveiller
1. Fiche sans dégâts et jeu qui les demande : le vol doit partir, pas échouer.
2. Changer de drone : chacun garde son dossier Betaflight, donc ses réglages.
3. Caméra collée à un mur ou au plafond : on ne voit pas à travers.
4. Décollage sous un plafond de 2,5 m : le vol scripté ne doit pas le toucher.
5. Meuble posé devant la porte, ou pièce trop petite pour ses meubles : le meuble est retiré, la porte reste libre.

### Tâche 1 : fiche du whoop
`config/drones/whoop-65-1s.toml` : 25,7 g, hélices de 31 mm, 13 boîtes (châssis avec la caméra, trois par anneau). Réglages Betaflight `config/betaflight/whoop-65-1s.txt`, angle limité à 60°.
- [x] Stationnaire entre 30 et 40 % de gaz.
- [x] 200 chutes et 600 chocs sur un pied de 3 cm, un coin et une étagère : ni valeur non finie, ni traversée, gain d'énergie sous 1e-4, enfoncement sous 1 mm.
- [x] Contre un mur plat et une tige de 1 cm, 16 directions, à plat et incliné : l'anneau touche avant l'hélice.
- [x] Toutes les boîtes et hélices tiennent dans une sphère de 6 cm.

### Tâche 2 : vol scripté sans valeur en dur
`drone-headless` calcule le gaz et le régime de stationnaire depuis la fiche.
- [x] Vrai Betaflight : stationnaire et rotations réussis pour les deux drones.
- [x] Cadence de 0,99 : cause de l'échec isolé vu pendant l'étude cherchée ; le seuil n'est pas baissé pour le faire passer.

Mesures (27/12/2026) : stationnaire à 1 cm près pour les deux drones, rotations à 1 % près, régime à 0,3 % du calcul.

Cadence, 16 mesures de 20 s, seules ou à douze en même temps : 0,986 à 0,9998, dont quatre sous 0,99, avec les deux drones. Ni le drone ni la charge n'expliquent donc l'échec. Dans Betaflight, un paquet reçu lève un simple drapeau, et la boucle de vol, qui suit sa propre horloge à 1 kHz, l'abaisse en répondant. Deux paquets entre deux boucles ne donnent qu'une réponse. Le plus long silence est de 1 ms dans les 16 mesures : la commande d'avant sert un pas de plus. Le seuil n'est pas changé ; un critère plus juste (longueur des silences) est à proposer pour le document du noyau.

### Tâche 3 : choix du drone et caméra
`get_vehicle(session, seat, DsVehicle *)` : position, angle et champ de la caméra, diamètre du drone, dégâts possibles ou non. Unreal lit la caméra et règle son plan proche à 0,5 cm.
- [x] `essai.c` : tailles, refus sans drone choisi, valeurs des deux fiches.
- [x] Unreal : whoop collé à un mur, 8 directions, on ne voit jamais derrière.
- [x] Le 5 pouces vole comme avant avec `scripts/unreal.sh essai`.

Faits (27/12/2026) :
- `DsVehicle` donne aussi le régime de stationnaire : sans lui, le petit drone s'entendait 3,5 fois plus fort que le 5 pouces. `scripts/unreal.sh essai-petit` refait ce vol.
- Vue derrière un mur : prouvée par la géométrie, pour toutes les directions. Le coin du plan proche est à 1,19 cm au plus de la caméra, elle-même à 1,2 cm au moins sous la surface du drone (`DroneSim.Vue`, `every_camera_is_deep_inside_its_drone`). Aucune image collée à un mur n'a été regardée ; à faire dans la pièce, tâche 5.
- Pales par hélice : le son compte toujours trois pales.

### Tâche 4 : couche `building.interior`, première pièce
Une ou deux pièces, plafond de 2,2 à 8 m, murs de 25 cm, cloison de 7 cm, porte de 83 × 204 cm, table, chaise, étagère. Matériaux : plâtre, parquet, carrelage, tissu, verre.
- [x] 200 graines : pièces reliées, porte libre, aucun meuble qui se croise, volume fermé.
- [x] Une sphère de 6 cm passe la porte et sous la table.
- [x] Retirer la chaise ne bouge aucun autre objet. Même document, mêmes octets.
- [x] Côté minimal d'une carte : 4 m, sans terrain autour si le volume est fermé.
- [x] Refus nommés : plafond trop bas, pièce trop petite, deux bâtiments qui se croisent.

Faits (27/12/2026) :
- Carte d'essai `maps/tests/piece.json`, 8 × 5 m : départ au sol du séjour, porte 1,66 m devant, table 2,3 m plus loin, puis 2 m libres. Le trajet, contrôlé au centimètre, garde 10 cm de marge autour d'une sphère de 6 cm. Le noyau de vol accepte le paquet par l'API C.
- Les trois cartes existantes : paquets identiques, octet pour octet, avec le nouveau code, l'ancienne table de matériaux et l'ancien numéro. Seuls la table et le numéro (1.2.0) changent donc leurs octets.
- Quinze règles retirées ou faussées une par une (porte libre, pièces reliées, meubles séparés, meubles dans la pièce, allée de la table, plafond, mur, largeur de porte, tirages, refus…) : un essai échoue à chaque fois.
- Pour poser un portique : `drone-map objects` donne le milieu du seuil (`maison/e0/cloison`) et le milieu de chaque table. Un même portique sert dans les deux sens.

Écarts avec la conception, pour cette étape :

| Écart | Raison |
|---|---|
| `style`, `corridor_m`, `doors`, `clutter`, `windows`, `light` refusés | Ils n'auraient aucun effet ; ils viendront avec lui |
| Pièces `living` et `kitchen` seulement, petite table seulement | Une ou deux pièces ici ; le reste est l'étape W3b |
| Sol fini 10 cm au-dessus du terrain | Au même niveau, les deux surfaces scintilleraient |
| Pièce de 2 m de côté au moins | Une table et de quoi passer autour |
| Le terrain garde ses 50 m si le départ est dehors, ou si une retouche vise un mur, un sol ou un plafond | La maison n'est alors plus sûrement fermée, et le drone tomberait sans fin |
| Verre dans la table des matériaux, mais aucune vitre | Un seul changement d'octets pour toutes les cartes |
| Chaise d'un seul matériau, le tissu | L'affichage ne lit qu'un matériau par forme |

Restent à faire : le générateur ne sait pas encore si le départ ou un portique est dans un meuble (contrôle de jouabilité, étape 3 du générateur). Le paquet ne transporte ni lumière, ni nom d'objet lisible par l'API C : à décider en tâche 5.

### Tâche 5 : vol dans la pièce
Lumière du ciel réglée par la carte, une lumière douce par pièce. `scripts/unreal.sh essai-interieur`.
- [x] Décollage du sol, passage de la porte puis sous la table, sans choc.
- [x] Pièce fermée sans luminaire presque noire.
- [x] 60 s de vol à 1080p sur la 890M : p99 à 16,6 ms au plus, machine au repos.

Faits (27/12/2026) :
- Le petit drone, avec le vrai Betaflight, décolle, passe la porte, descend sous la table, fait demi-tour et revient par le même chemin : 4 traversées, 0 choc, 14 s. Même résultat dans la pièce sans lampes.
- Clarté moyenne au milieu de l'image, juste après la porte : 0,63 avec les plafonniers, 0 sans. L'essai la contrôle.
- Vue à 5 cm d'un mur : rien de percé.
- Fluidité, 60 s en 1080p, version finale : médiane 6,8 ms, p99 11,9 ms, une image à 118 ms ; carte graphique 7,1 ms au p99. D'autres programmes tournaient : la machine n'était pas au repos, ce qui ne peut que ralentir. Deux mesures d'avant la relecture : 14,4 ms, et 23,2 ms sous plus forte charge.

Décisions :

| Décision | Raison |
|---|---|
| Un plafonnier tous les 6 m au plus, nouveau matériau en fin de table ; le jeu allume une lumière sous chacun | Ni le format de carte ni l'API C ne changent |
| Départ et lampes entourés de plâtre (dessus et huit directions) : ni soleil ni ciel. Une maison ouverte ou un bando gardent le soleil | Sans fenêtre, la lumière du ciel ne peut venir que d'un défaut. `light` et `day` viendront avec les fenêtres |
| Par lampe : une lumière avec ombres, une douce sans ombre. Au-delà de 2 lampes, aucune ombre | La seconde remplace la lumière renvoyée par les murs. Son intensité est réglée à l'œil. Ombres : budget de la conception ; à revoir avec l'appartement complet |
| 1 500 lumens et 5 000 K | [Supposé] : ampoule de maison, et caméra qui corrige en partie la couleur |
| Le jeu compte seulement les passages dans le sens du portique ; l'essai note aussi les autres | L'ordre et le sens d'un parcours viendront avec les règles de course |

### Fin
- [x] `scripts/verifier.sh complet`, relecture indépendante, demande de fusion.
