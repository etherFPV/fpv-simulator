# Rendre le bâtiment abandonné réaliste : ressources gratuites

Recherche du 27/12/2026. Complète `2026-12-27-decors-gratuits.md`.
« Vérifié » : page ou API de la ressource ouverte et licence lue. Rien n'est publié dans ce dépôt : un script télécharge ce qui est retenu.

## Surfaces : Poly Haven et ambientCG, CC0 [Vérifié]

| Ressource | Motif | Usage | Piège |
|---|---|---|---|
| [Concrete Layers 02](https://polyhaven.com/a/concrete_layers_02) | 2 m | Poteaux, dalles : **installé** | Traces de coffrage horizontales |
| [Damaged Plaster](https://polyhaven.com/a/damaged_plaster) | 1,85 m | Murs : **installé** | Répétition très visible |
| [Rubble](https://polyhaven.com/a/rubble) | 2 m | Sol : **installé** | Reste plat |
| [Damaged Concrete Floor](https://polyhaven.com/a/damaged_concrete_floor) | 4,5 m | Sols intérieurs | Très sombre |
| [Rusty Corrugated Iron](https://polyhaven.com/a/rusty_corrugated_iron) | 2 m | Toits et tôles | Sens des ondes |
| [Broken Brick Wall](https://polyhaven.com/a/broken_brick_wall) | 1,8 m | Murs de brique | Orange vif |
| [Leaking 012A](https://ambientcg.com/a/Leaking012A) | décalque | Coulures sous dalles et fenêtres | Éviter les versions animées |
| [GraffitiSet001](https://ambientcg.com/a/GraffitiSet001) | décalque | Tags simples | Auteur des dessins non confirmé : préférer nos propres tags |

## Objets : Poly Haven, CC0, sans compte [Vérifié]

| Modèle | Triangles | Dimensions | Collision |
|---|---|---|---|
| [Modular Industrial Pipes 01](https://polyhaven.com/a/modular_industrial_pipes_01) | 600 à 5 800 par pièce | Ø 21 cm | Cylindres |
| [Modular Airduct Rectangular 01](https://polyhaven.com/a/modular_airduct_rectangular_01) | 3 200 par pièce | 60 × 45 cm | Boîtes |
| [Barrel 01](https://polyhaven.com/a/Barrel_01), [Barrel 03](https://polyhaven.com/a/barrel_03) | 3 000, 1 000 | Ø 56 à 63, haut. 88 à 93 cm | Cylindre |
| [Concrete Road Barrier 02](https://polyhaven.com/a/concrete_road_barrier_02) | 43 000 | 157 × 44 × 111 cm | Boîte |
| [Mounted Fluorescent Lights](https://polyhaven.com/a/mounted_fluorescent_lights) | 800 à 4 300 | 91 × 4 × 4 cm | Boîte |
| [Old Tyre](https://polyhaven.com/a/old_tyre) | 3 000 | Ø 60 × 16 cm | Anneau de boîtes |
| [Worn Metal Rack](https://polyhaven.com/a/worn_metal_rack) | 6 000 | 92 × 60 × 190 cm | Boîtes |
| [Grass Medium 02](https://polyhaven.com/a/grass_medium_02) | 700 à 2 500 par touffe | 16 à 40 cm | Aucune |
| [Modular Factory Facade](https://polyhaven.com/a/modular_factory_facade) | 316 à 6 634 par fenêtre | kit de 192 pièces | À contrôler ; retirer les vitres |

Sur Sketchfab, en CC-BY avec auteur à citer et compte nécessaire : tas de briques (axonite), dalle cassée à fers visibles (recoshet), blocs de béton (matousekfoto). La version 4.0 de la licence reste à relire sur chaque page. Écartés : une berline brûlée reconnaissable, des tags relevés sur de vrais murs.

## À générer nous-mêmes
Bords de murs cassés, fers à béton, morceaux de béton : aucune bonne source sous licence admise, et la collision vient alors de la même description.

## Règles retenues
- Coordonnées de texture en mètres, calculées par face selon l'axe dominant : une seule lecture par image.
- Une plante traversable ne passe pas le contrôle d'écart de 5 cm : elle se pose comme décor sans collision.
- Poly Haven demande de passer par son API ou ses liens de téléchargement, jamais par aspiration du site.

## Fûts, pneus et tuyaux : installés [Mesuré, 27/12/2026]
- Écart entre les boîtes du modèle et de l'obstacle : 0,7 cm au plus. Entre le corps du tuyau et son cylindre : 3,5 cm, car le cylindre suit les brides.
- L'import d'Unreal active Nanite. Sur Radeon 890M, 4 677 objets : p99 à 15,8 ms avec, 7,7 ms sans, avec trois niveaux de détail et rien au-delà de 100 m. Nanite reste donc coupé.

## Cartes de bandos des autres simulateurs
- Les cartes du Workshop de Steam (Uncrashed, Liftoff) ne sont pas réutilisables : usage personnel, ni copie ni œuvre dérivée [Vérifié, accord d'abonné, 2 et 6]. On s'inspire d'idées générales, sans reproduire une carte.
- Seule carte trouvée avec une licence écrite : « Bando » de sorki, CC-BY-SA 4.0, à garder hors de ce dépôt.
- Ce que les pilotes aiment : plongées le long d'un château d'eau ou d'une cheminée, ouvertures de tailles variées, trous entre étages, toits effondrés. Ce qu'ils critiquent : trop d'arbres, grands vides, lenteur.
- Portes MultiGP : 1,52 × 1,52 m et 2,13 × 1,83 m [Vérifié].

À ajouter au générateur, dans l'ordre (dimensions estimées) : tour ou cheminée à plonger (25 à 60 m, Ø 3 à 6 m) ; trous de dalles alignés sur 2 à 4 étages ; ouvertures en trois tailles (2,4, 1,25 et 0,76 m) ; toit effondré relié à un trou ; château d'eau sur pieds.

## Lieux entiers
Aucun grand bando complet, volable dedans et sous licence admise n'a été trouvé. Les scans libres sont surtout des coques. À générer plutôt, avec des dimensions publiées [Vérifié] :
- Parking : module de 15,6 m, poteaux tous les 4,8, 7,2 ou 9,6 m, hauteur libre 2,1 m au moins, rampe de 1:6 à 1:10.
- Hall d'usine : portée 15 à 50 m, portiques tous les 5 à 8 m, pente 5 à 10°.
- Silos de Beyrouth : 3 rangées de cylindres de 8,5 m de diamètre intérieur et 48 m de haut, dalle basse à 3,45 m.
- Tour de refroidissement : 131 m de haut, 109 m de diamètre au sol, environ 65 m au col.

En réserve, CC-BY 4.0 sur Zenodo : tunnels de Braithwaite Street (10316044) et de Leake Street (10294999). Les graffitis peints dessus gardent peut-être leurs propres droits.
