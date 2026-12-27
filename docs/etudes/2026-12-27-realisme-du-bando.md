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
