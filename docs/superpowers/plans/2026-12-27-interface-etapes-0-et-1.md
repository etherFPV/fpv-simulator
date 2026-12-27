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
- [x] Tout élément atteint avec quatre actions, sans impasse, avec ou sans appareil.
- [x] Même suite d'actions, même écran, quel que soit l'appareil.
- [x] Manche tenu à l'ouverture : aucune action ; manche tremblant entre 25 et 50 % : une seule.

### Tâche 3 : style et textes
- [x] Contraste de chaque paire de couleurs calculé, refusé sous le seuil, dans les deux thèmes.
- [x] Clé de texte absente dans une langue : échec.
- [x] Texte à 150 %, puis textes allongés de 30 % : rien ne dépasse, en 1280×720 et 1920×1080.

### Tâche 4 : accueil et « Avant le vol »
- [x] Relief en lignes et route qui relie le choix à son effet, comme les maquettes.
- [x] Captures des deux écrans, jour et nuit, pour le choix de l'utilisateur.

Preuves, le 27/12/2026 : `scripts/ui.sh essai` (Navigation, Appareils, Manche, Vol, Etat, Listes, Portiques, Decor, Style, Textes, Place) et `scripts/ui.sh captures` (Captures, Entrees, Demonstration), tous réussis. « Demonstration » envoie de vrais événements de clavier, de manette et de souris au jeu lancé avec `-DroneUiDemo`.

**Thème par défaut : nuit**, choisi par l'utilisateur sur captures le 27/12/2026. Le jour reste disponible (`-DroneUiJour`, puis un réglage à l'étape 2).

### Écarts et choix
| Choix | Raison |
|---|---|
| Le faux annonce les six menus, pour montrer l'accueil complet des maquettes. Un menu pas encore écrit répond « Cet écran n'est pas encore prêt » | La règle « absent, pas grisé » reste dans le modèle : il ne montre que les menus annoncés par le jeu. La liaison n'annoncera que les menus livrés |
| Actions « pause » et « recommencer » non écrites | Aucun écran de cette étape ne s'en sert ; à ajouter à l'étape 3b |
| Relief, portiques et route dessinés en triangles par notre code, en un seul appel ; aucun SVG dans les menus | Les traits suivent la carte et le choix. Le SVG est prouvé par la tâche 1, mais inutile ici |
| Tailles de texte de la conception (60 et 24 px), un peu plus petites que dans les maquettes ; le titre ne grandit pas avec le réglage de taille | La conception prime ; à 60 px, le titre est déjà lisible |
| Dégâts : ils suivent le mode tant que le pilote ne les a pas choisis, et c'est écrit | Conception, section 4.1 |
| Fenêtre qui n'est pas en 16:9 : image centrée, avec des bandes | Deux définitions 16:9 demandées ; à revoir si besoin |
| Mention « Démonstration » permanente avec le faux | Ses états et ses records sont inventés |
| Le choix n'est gardé que pendant la partie | `interface.toml` arrive à l'étape 2 |

Non mesuré : coût d'affichage (budget de 2 ms), car la machine est partagée. Non essayé : vraie manette, vraie radio, retour au jeu après un changement de fenêtre.

### Fin
- [x] Relecture indépendante, points corrigés : manche de manette resté poussé, second clic rapide perdu, états et données fictifs affichés sans le dire, plantages sur une carte sans portique ou une liste raccourcie, décor recalculé pendant le chargement.
- [x] `scripts/verifier.sh complet`.
- [ ] Fusion.
