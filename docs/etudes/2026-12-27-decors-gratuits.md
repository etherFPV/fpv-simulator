# Décors 3D gratuits pour les cartes

Recherche du 27/12/2026. Rien n'a été téléchargé ni essayé dans Unreal. Les licences ont été lues sur les pages citées, souvent par un outil qui résume : **relire l'original avant d'ajouter un modèle**.

Règle : le jeu peut être vendu et le dépôt est public. Seules les licences qui permettent de redistribuer les fichiers bruts sont retenues.

## Retenus

| Besoin | Source | Licence | Remarques |
|---|---|---|---|
| Arbres et buissons | [ez-tree](https://github.com/dgreenheck/ez-tree), générateur | MIT, écorces CC0 | Bois et feuilles séparés : bois solide, feuilles traversables. Chêne, frêne, tremble, pin. Vent à refaire |
| Souches, troncs, sous-bois, roches, sols, ciels | [Poly Haven](https://polyhaven.com/license) | CC0 | Réaliste. [API publique](https://polyhaven.com/our-api). Certains modèles sont très lourds : jusqu'à 17 millions de triangles |
| Bâtiments abandonnés | [Unfinished Buildings](https://loafbrr.itch.io/unfinished-buildings) | CC0 | 206 pièces, 10 bâtiments creux, ouvertures sans vitre, 48 065 triangles en tout |
| Bâtiments, conteneurs, clôtures | [Brutalist](https://loafbrr.itch.io/brutalist-themed-buildings), [Shipping Crates](https://loafbrr.itch.io/shipping-crates), [Chainlink Fence](https://loafbrr.itch.io/chainlink-fence-modular-kit) | CC0 | Même auteur ; vitres à retirer du premier |
| Échafaudage, grue | [Construction Pack](https://ankersassets.itch.io/low-poly-construction-pack) | CC0 | Style simplifié |
| Matériaux en complément | [ambientCG](https://docs.ambientcg.com/license/) | CC0 | Prendre les versions 1K et 2K |
| Sons d'ambiance | [BigSoundBank](https://bigsoundbank.com/licenses.html) | CC0 si la page du son l'indique | À choisir à la main |
| Relief réel, France | [IGN LiDAR HD](https://www.data.gouv.fr/datasets/mnt-lidar-hd) | Licence Ouverte 2.0 | Citer l'IGN et la date |

Portiques, drapeaux, tunnels, câbles : à produire nous-mêmes. Aucun modèle CC0 trouvé.

## Écartés

- **Fab, Megascans, exemples d'Epic** : redistribution des fichiers interdite dans un dépôt public. Le hêtre européen gratuit de Fab est pourtant le plus réaliste.
- **ShareTextures** : redistribution interdite sans accord écrit.
- **Freesound** : API payante pour un usage commercial ; sons CC0 possibles à la main.

## Manquants

Pylône à treillis, pont réaliste, haies.

## À mesurer d'abord

Un chêne ez-tree, une souche Poly Haven et un bâtiment inachevé : triangles par case de 25 cm (256 au plus), taille des ouvertures (1,5 m au moins), images par seconde.

## Complément : réaliste et manga en couleurs

Seconde recherche du 27/12/2026. Style choisi : aucun pour l'instant, réaliste par défaut.
Un seul modèle téléchargé, hors du dépôt, pour essayer la chaîne. Rien d'essayé dans Unreal.

### Réaliste, Poly Haven (CC0)
Nombre de faces donné par l'API ; pour un modèle « modular », il compte toutes ses pièces.

| Usage | Modèles (faces) |
|---|---|
| Façades | `modular_factory_facade` (175 014), `modular_urban_apartments_facade` (118 215) |
| Structures | `modular_fire_escape` (11 322), `overhead_crane` (89 964), `modular_electricity_poles` (200 610) |
| Conduites | `modular_airduct_circular_01` (14 280), `modular_industrial_pipes_01` (12 340) |
| Petits décors | `rollershutter_door` (1 104), `utility_box_01` (4 404), `covered_car` (12 592) |

Trop lourds sans allègement : les grands arbres, de 0,3 à 17,4 millions de faces.

### Manga en couleurs
Unreal 5.9 contient un matériau « Substrate Toon » [Vérifié dans les sources du moteur], avec des options marquées expérimentales. Aspect, contours et coût : à essayer.

| Usage | Source | Licence | Faces |
|---|---|---|---|
| École | [School Anime](https://sketchfab.com/3d-models/none-e110fb9da7404951889d750fce0b11ea), ani111 | CC BY | 6 918 |
| Ruelle | [Japan street](https://sketchfab.com/3d-models/none-e5cdc0a52c074d82af6b7d087043acba), abhayexe | CC BY | 71 916 |
| Quartier coloré | [Stylized Little Japanese Town Street](https://sketchfab.com/3d-models/none-200fc33b8a2b4da98e71590feeb255a8), misiek13 | CC BY | 234 744 |
| Portique torii | [Japanese Torii gate](https://sketchfab.com/3d-models/none-e12d2fa1b2b94928b8b87cb7787e2462), Bazylonator | CC BY | 15 564 |
| Ciel | [SkyBox Anime Sky](https://sketchfab.com/3d-models/none-56a60c1d1e8b44eabff138374f996d8f), paul_paul_paul ; fait par IA selon l'auteur | CC BY | 3 968 |
| Nature | [Stylized Nature MegaKit](https://quaternius.com/packs/stylizednaturemegakit.html), partie gratuite | CC0 | non lu |
| Immeubles | [Downtown City MegaKit](https://quaternius.com/packs/downtowncitymegakit.html), partie gratuite | CC0 | non lu |
| Usines | [Kenney City Kit Industrial](https://kenney.nl/assets/city-kit-industrial) | CC0 | non lu |

Sketchfab : licence lue par l'API, version CC BY à relever pour chaque modèle ; un compte est exigé pour télécharger. L'origine réelle d'un modèle n'est pas garantie : à contrôler avant ajout.

### Écartés ou en attente
- Packs Quaternius sous [licence QAL](https://quaternius.com/license.html) : redistribution des fichiers interdite. À vérifier pack par pack.
- « Japanese street at night » (AFX) : licence propre ajoutée par l'auteur, non lue.
- Décors tirés d'une série ou d'un film, même marqués CC BY.
- [Mint](https://mint.gg/free-3d-japanese-models), CC0 : les pages lues montrent des modèles d'un seul bloc, d'environ 2 m. Fond seulement.
- itch.io : lecture automatique refusée, licences des packs japonais non vérifiées.

### Chaîne essayée
`modular_fire_escape` : empreintes bonnes, `gltfpack -si 0.5` de 11 322 à 5 788 triangles, taille gardée à 1 cm près (6,65 × 1,42 × 9,76 m), rendu dans Blender 5.2.3 sans fenêtre. Blender MCP n'est pas nécessaire : des scripts suffisent et se relancent à l'identique.
