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
- [ ] Table des ambiances dans `DroneSim` : clair, couvert, soir. Dôme peint pour couvert et soir, sans nuages volumétriques.
- [ ] Couvert : aucun soleil direct ; une météo sans `[sun]` ne le rallume pas.
- [ ] Soir : plafonds et étages assez clairs pour voir où l'on vole ; clarté d'une vue intérieure contrôlée par un essai, contre un nombre écrit dans l'essai avant de régler l'image.
- [ ] Champ facultatif `looks` d'une carte dans `extension.toml` (catalogue, API C) ; absent ou inconnu : clair.
- [ ] Menu « Avant le vol » : choix gardé par carte ; grisé, avec « Ciel imposé par la météo », s'il ne sert à rien.
- [ ] Le record note style et ambiance, hors de l'empreinte.

### 2. Matériaux réalistes
- [ ] `decors.liste` et `decors.py` : enduit usé, béton, sol, coulures, teinte propre à chaque panneau, dossier `/Game/Decor/Realiste`.
- [ ] Herbe et petits débris en copies légères, seulement là où la règle le permet : essai sur leur place et leur hauteur.
- [ ] Mesure dans le jeu, avec drone, affichage tête haute et météo la plus lourde, 1 000 images au moins : 16,7 ms au 99e centile. Sinon, alléger ombres, herbe, puis seconde texture, une fois pour toutes.

- [ ] Brique de la halle : une matière de plus, ajoutée à la fin de la liste dans `map-core` sans déplacer les autres, puis dans la table des surfaces avec sa couleur de repli.
- [ ] Plaine lointaine, sans collision, hors de la zone de vol et sans objet d'apparence solide. Avant elle : un drone qui approche du bord est prévenu ou arrêté.

### 3. Style manga, palette été
- [ ] Matières en aplats et matériau d'image entière : ombres en tons nets, contours calés sur la grille réelle des pixels.
- [ ] Réglages > Image : réaliste ou manga. Style absent : réaliste, sans erreur.
- [ ] Même mesure de vitesse ; contours regardés de près sur sols vus de biais et câbles.

### Fin
- [ ] Captures des deux styles et des trois ambiances regardées ; `scripts/verifier.sh complet` ; relecture.

## Points ouverts
- Limite de zone : recherche dans `drone-core`, `drone-runtime`, `drone-cabi` et `Plugins/`, rien trouvé qui arrête ou prévienne un drone qui sort de la carte. À confirmer par un vol, puis à décider avec les modes de jeu.
- Mesuré hors du jeu seulement (Radeon 890M, 1080p, TAA, ombres allégées) : couvert 6,1 ms, soir 14,4 ms au 99e centile, le soir avec des nuages volumétriques que le jeu n'aura pas.
