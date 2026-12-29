# Aspect des cartes : style et ambiance

Conception : `2026-12-27-aspect-cartes-design.md`, approuvée le 27/12/2026, palette manga « été ». Bando : couvert par défaut, soir en variante.
La partie dans `Plugins/` commence après la fusion des dégâts, puis de la météo : mêmes fichiers.

## Règles
- Ni forme, ni collision, ni empreinte de carte ne change. Même vol au bit près sous tous les aspects.
- Une météo qui écrit `[sun]` ou `cloud_cover` impose tout le ciel : ambiance « clair », jamais un mélange.
- Rien de binaire dans git : tout asset est créé par `scripts/decors.py`.
- Rien sans collision au-dessus de 15 cm (herbe) ou 5 cm (débris), ni dans une ouverture, ni à moins de 1 m d'un bord de dalle.

## Tâches
### 1. Ambiances
- [ ] Essai d'abord : même vol au bit près sous les trois ambiances.
- [x] Table des ambiances dans `DroneSim` : clair, couvert, soir. Dôme peint pour couvert et soir, sans nuages volumétriques.
- [x] Couvert : aucun soleil direct ; une météo sans `[sun]` ne le rallume pas.
- [x] Soir : plafonds et étages assez clairs pour voir où l'on vole ; clarté d'une vue intérieure contrôlée par un essai, contre un nombre écrit avant de régler l'image : tiers haut de la vue du dedans (`-DroneCapture=`, carte `bando`, 1080p), valeur médiane de clarté d'au moins 45 sur 255. Nombre supposé. [Mesuré le 28/12/2026] : 78 à 83 le soir, 82 à 90 en couvert, sur trois vues prises dans le bâtiment (`-DroneVues=62_44_12.3_30_15/62_44_15.8_30_15/75_50_19.3_200_15`). La vue « -dedans » de `essai-rendu` montre en fait la façade : elle ne prouve rien sur les plafonds.
- [x] Champ facultatif `looks` d'une carte dans `extension.toml` (catalogue, API C) ; absent ou inconnu : clair.
- [x] Menu « Avant le vol » : choix gardé par carte ; grisé, avec « Ciel imposé par la météo », s'il ne sert à rien.
- [x] Le record note style et ambiance, hors de l'empreinte.

### 2. Matériaux réalistes
- [x] `decors.liste` et `decors.py` : enduit usé, béton, sol, coulures, teinte propre à chaque panneau. Le style réaliste reste à la racine de `/Game/Decor`, là où le jeu le lit déjà ; le manga est dans `/Game/Decor/Manga`.
- [x] Matières `MI_Brique` (rang 15) et `MI_Bois` (rang 16, écorce) créées ; à relier dans la table des surfaces.
- [x] Ciels peints `M_CielCouvert` et `M_CielSoir` créés ; à poser sur un dôme avec la table des ambiances. Leur lumière met des centaines d'images à arriver dans l'éditeur : dans le jeu, l'attendre avant de montrer la carte si le début est noir. Le moteur calcule toute la lumière du ciel à la première image affichée (`ReflectionEnvironmentRealTimeCapture.cpp`, [Lu]) : regarder d'abord les premières images du jeu, n'ajouter une attente que si elles sont sombres.
- [ ] Herbe et petits débris en copies légères, seulement là où la règle le permet : essai sur leur place et leur hauteur.
- [x] Sol prolongé jusqu'à l'horizon, `DroneSim.Horizon`, allumé hors des forêts depuis le 29/12/2026 (décision 95) : +0,20 ms par image dans la maquette, limite 0,3 ms [Mesuré le 28/12/2026, 12 passages]. Dans le jeu, machine calme : 0,02 à 0,12 ms. Relié et regardé dans le jeu le 28/12/2026, de 2 à 110 m de haut : aucune ligne à 500 m.
- [ ] Mesure dans le jeu, avec drone, affichage tête haute et météo la plus lourde, 1 000 images au moins : 16,7 ms au 99e centile. Sinon, alléger ombres, herbe, puis seconde texture, une fois pour toutes.

- [ ] Brique de la halle : une matière de plus, ajoutée à la fin de la liste dans `map-core` sans déplacer les autres, puis dans la table des surfaces avec sa couleur de repli.
- [ ] Plaine lointaine, sans collision, hors de la zone de vol et sans objet d'apparence solide. Avant elle : un drone qui approche du bord est prévenu ou arrêté.

### 3. Style manga, palette été
- [x] Créés par `decors.py` : `Manga/MI_*` et `Manga/M_Encre`, vus dans la maquette, pas encore dans le jeu.
- [ ] Reliés dans le jeu : matières en aplats et matériau d'image entière : ombres en tons nets, contours calés sur la grille réelle des pixels. Fait en temps clair le 28/12/2026. Reste : sol trop sombre le soir et en couvert (seuil d'ombre à régler par ambiance), quelques traits au loin sur le sol.
- [ ] Réglages > Image : réaliste ou manga. Style absent : réaliste, sans erreur. Caché du menu tant que la ligne du dessus n'est pas finie ; le fichier de réglages l'accepte.
- [ ] Même mesure de vitesse ; contours regardés de près sur sols vus de biais et câbles.

### Fin
- [ ] Captures des deux styles et des trois ambiances regardées ; `scripts/verifier.sh complet` ; relecture.

## Points ouverts
- Matières réalistes, mesuré le 28/12/2026 par `scripts/unreal.sh rendu -RenderOffscreen` (`grand-bando`, 1080p, sans fenêtre, sans drone ni affichage tête haute) : 8,6 ms par image au 99e centile, 7,4 ms pour la carte graphique. La mesure demandée plus haut reste à faire. `Content/Decor` passe de 26 à 37 Mo ; poids dans le jeu empaqueté non mesuré.
- Limite de zone : recherche dans `drone-core`, `drone-runtime`, `drone-cabi` et `Plugins/`, rien trouvé qui arrête ou prévienne un drone qui sort de la carte. À confirmer par un vol, puis à décider avec les modes de jeu.
- Mesuré hors du jeu seulement (Radeon 890M, 1080p, TAA, ombres allégées) : couvert 6,1 ms, soir 14,4 ms au 99e centile, le soir avec des nuages volumétriques que le jeu n'aura pas.
