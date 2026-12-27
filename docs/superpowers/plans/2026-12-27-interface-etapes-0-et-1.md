# Interface, étapes 0 et 1

**But** : l'accueil et « Avant le vol » marchent dans Unreal, avec un faux simulateur, au style Corridor de jour et de nuit.
**Document** : conception de l'interface, sections 5 à 9, 12 et 13 (approuvée le 27/12/2026).
**Architecture** : plugin `Plugins/DroneUi`, en Slate C++. Un modèle sans affichage (écrans, choix, actions) ; une vue qui le dessine ; une interface `simulateur` avec un faux complet.

## Contraintes
- Rien dans `Plugins/DroneSim`, `rust/`, `scripts/unreal.sh` ni `DroneSimul.uproject`. Aucune dépendance nouvelle.
- Ni contenu d'Epic, ni donnée personnelle, ni chemin de machine. Police B612 avec sa licence.
- Haut, bas, valider et retour suffisent partout. Textes en français et en anglais.
- `scripts/ui.sh compiler|essai|captures` : commande propre au plugin ; `scripts/verifier.sh` avant chaque commit.

## Tâches

### Tâche 1 : essai technique
- [x] Le plugin se charge sans changer le `.uproject`.
- [x] Fenêtre Slate avec police `.ttf` et SVG lus sur le disque ; « é, ç, œ, − » visibles sur une capture.
- [x] Mesure de texte et action simulée avec `-nullrhi` ; sinon, noter lesquels exigent l'image.
- [x] Décision écrite ici : Slate gardé ou non. Un échec arrête le plan.

Résultat du 27/12/2026 :
- Plugin chargé, `DroneSimul.uproject` inchangé. Compilation complète : 50 s.
- B612 lue depuis le `.ttf`, SVG lu sur le disque, « é, ç, œ, − » visibles sur une capture 1920×1080 ; couleur relue au pixel : `0B1220`, celle demandée.
- Avec `-nullrhi` : la mesure du texte et une touche simulée marchent. Seules les captures exigent l'image.
- Captures sans rien afficher à l'écran : `-RenderOffscreen` et une vraie fenêtre Slate. `FWidgetRenderer` est écarté : couleurs faussées, et SVG blanc au premier dessin, car il se charge en différé.
- **Décision : Slate est gardé.**

### Tâche 2 : modèle et navigation
- [ ] Tout élément atteint avec quatre actions, sans impasse, avec ou sans appareil.
- [ ] Même suite d'actions, même écran, quel que soit l'appareil.
- [ ] Manche tenu à l'ouverture : aucune action ; manche tremblant entre 25 et 50 % : une seule.

### Tâche 3 : style et textes
- [ ] Contraste de chaque paire de couleurs calculé, refusé sous le seuil, dans les deux thèmes.
- [ ] Clé de texte absente dans une langue : échec.
- [ ] Texte à 150 %, puis textes allongés de 30 % : rien ne dépasse, en 1280×720 et 1920×1080.

### Tâche 4 : accueil et « Avant le vol »
- [ ] Relief en lignes et route qui relie le choix à son effet, comme les maquettes.
- [ ] Captures des deux écrans, jour et nuit, pour le choix de l'utilisateur.

### Fin
- [ ] `scripts/verifier.sh complet`, relecture indépendante, fusion.
