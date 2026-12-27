# Menus reliés au catalogue

Suite des plans de l'interface (étapes 0 et 1) et des extensions (étape 1). Au lancement normal, le pilote choisit un drone et une carte dans les menus, vole, puis revient au menu sans relancer le jeu.

## Règles
- Le choix se garde par identifiant, jamais par rang. Un contenu enregistré puis disparu s'affiche « manquant » et bloque le vol ; rien ne le remplace.
- Un contenu refusé reste dans la liste, avec sa raison.
- « non calé » suit le nom de chaque drone tant que le catalogue le dit.
- Aucune valeur inventée : masse, éléments, taille et tour d'une carte ne sont pas dans le catalogue, donc ne s'affichent pas.
- « non contrôlée » suit le nom de chaque carte tant que son paquet ne dit pas le contraire. Seul le paquet le dit, donc rien n'est connu avant sa première lecture.
- Une carte se lit pendant le chargement, sur un autre fil ; jamais au survol.
- Toute option de vol direct (`-DroneCarte=`, `-DroneModele=`, `-DroneDemo`, `-DroneRendu`, `-DroneLatence`) passe devant les menus : les essais actuels ne changent pas.

## Choix
- `IDroneSimFlight` (dossier `Public` de DroneSim) : seule porte entre les menus et le simulateur. `DroneUi` dépend de `DroneSim`, jamais l'inverse.
- Chaque vol, et chaque retour au menu, recharge le petit niveau d'Unreal : aucun décor ni drone ne reste. Le catalogue, lui, vit toute la partie.
- `destroy` peut durer 3 s : hors du fil d'affichage. Le vol suivant l'attend.
- Un échec de vol est un état avec sa raison, distinct du message affiché.
- Pause par Échap : reprendre, réapparaître, quitter le vol. La fin d'un vol en échec ramène à « Avant le vol » avec la raison.
- Réglages livrés : thème et langue. `interface.toml` à côté des étalonnages, remplacé d'un coup ; abîmé, il est mis de côté, signalé, et les valeurs par défaut servent.
- L'accueil réel n'a que les menus qui marchent : Voler, Réglages, Quitter. « Démonstration » reste au faux simulateur.

## Tâches
### 1. Restes de la relecture des extensions
- [x] Dossier de contenu illisible : seul ce contenu est refusé.
- [x] `essai.c` : un drone `calibrated = true` arrive à 1.
- [x] `StartFlight` après un refus fonctionne ; vrai arrêt de vol ; échec et raison gardés ; identifiant comparé avec la casse.

### 2. Vol demandé par un menu
- [x] `IDroneSimFlight` : contenus, demande, étapes, annulation, pause, réapparition, arrêt.
- [x] Durée de construction du décor sur le fil du jeu, mesurée ; écran de chargement si l'image se fige.
  Mesuré, premier lancement : l'image se fige 106 ms pour `bando` et 72 ms pour `piece`, avec « Construction du décor » affiché. La lecture se fait à part, sans attente.

### 3. Modèle des menus
- [x] Choix par identifiant, manquant, refusé, non calé, valeurs inconnues absentes. Essais avec le faux simulateur.
- [x] Réglages, pause, vol ; fichier des préférences.

### 4. Liaison
- [x] Vrai simulateur derrière `IDroneUiBackend` ; clavier, souris et manette.
- [x] `scripts/unreal.sh essai-menus` : autre drone et autre carte que ceux par défaut, vol, retour, second vol, par de vraies touches.
- [x] Captures nuit et jour, 1920 × 1080, regardées.

### Fin
- [ ] `scripts/ui.sh essai` et `captures`, tous les essais de `scripts/unreal.sh`, `scripts/verifier.sh complet`.

## Points ouverts
- Le drone qui ne peut pas s'abîmer n'est connu qu'au départ : un message le dit alors, pas les menus.
- Les raisons d'un refus viennent du simulateur, en français seulement.
- Vraie manette : essayée seulement par des touches simulées. Le simulateur la prend au départ et la rend au retour.
- Radio dans les menus : l'API ne donne aucune position étalonnée tant que les manches sont au menu. Clavier, souris et manette suffisent d'ici là.
- Manette en vol : le simulateur la réserve, Unreal ne la voit plus. Mettre en pause demande le clavier.
- Contre-la-montre, records, leçons, atelier : non reliés, donc absents.
