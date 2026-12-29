# Drone d'abord : choix, bandeau d'état, « Voler maintenant »

Étape 2 de la préparation du drone (conception approuvée le 29/12/2026). Lancée par l'utilisateur, après la fusion de l'étape 1 (demande 148).
But : « Voler » ouvre le choix du drone. De là, voler tout de suite ou le préparer.

## Règles
- Nouvel écran « Ton drone », entre l'accueil et « Avant le vol » : Drone ; Voler maintenant ; Matériel ; Betaflight ; Commandes. À droite, le drone dessiné, sa masse, sa batterie, « non calé » s'il l'est.
- Chaque ligne de préparation dit son état. Les étapes Firmware et Avant vol n'existent pas encore : elles ne sont pas montrées.
- « Avant le vol » garde monde, carte, météo, mode, dégâts, ambiance. Le drone y reste lisible, plus à choisir.
- Le drone choisi ne change plus avec la carte (`ChooseMap` le changeait) : la carte dit quel drone elle conseille. Les refus existants restent.
- Matériel, Betaflight et Commandes ouverts d'ici portent sur ce drone et y reviennent ; ouverts des réglages, ils y retournent.
- Une leçon ou une course ne demande jamais la préparation.

## Étapes
- [x] **1. État par drone** : prêt, jamais préparé, matériel changé depuis les derniers réglages. Lu dans les fichiers du drone, jamais deviné.
  Essai : changer une pièce ne change pas un octet de `eeprom.bin`, et l'état passe à « matériel changé ».
- [x] **2. Copie d'un drone livré** : elle reçoit les réglages Betaflight du pilote. Essai : mêmes octets ; sans réglages du pilote, rien n'est inventé.
- [x] **3. Écran « Ton drone »** et retour au bon écran. Essais : tout s'atteint avec haut, bas, valider, retour ; drone gardé en changeant de carte ; drone disparu dit clairement.
- [x] **4. Dessin** du drone selon le nombre d'hélices, leur taille et leur protection. Captures de jour, de nuit, 100 et 150 %.
  Fait : quatre hélices, à la taille du drone. La protection n’est pas dessinée : les fiches n’en disent rien.
- [x] **5. Masse** : l'atelier compte 672 g pour son 5 pouces, le drone livré annonce 700 g. Trouver d'où vient l'écart, puis nommer chaque drone ou accorder les deux ; jamais changer la masse de vol pour un affichage.
- [x] **6. Essais existants** : les parcours de menus passent par le nouvel écran, `essai-menus` compris.
- [ ] **7. Contrôles** : `verifier.sh complet`, série Unreal, relecture indépendante, GitHub, fusion.
