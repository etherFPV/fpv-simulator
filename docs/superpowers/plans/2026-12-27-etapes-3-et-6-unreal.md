# Plan : première image et plugin Unreal

**But :** voler dans Unreal avec la radio, la manette ou le clavier, puis sur un vrai terrain de test.

**Document :** `docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md`, sections 8, 11 et 13 (étapes 3 et 6).

## Règles
- Aucun fichier binaire Unreal dans le dépôt : décor, lumière et drone sont construits par le code.
- Unreal vers ENU est une réflexion : `X = 100 x`, `Y = -100 y`, `Z = 100 z` ; quaternion `(-x, y, -z, w)`.
- La session appartient à un sous-système de `GameInstance`, jamais à l'acteur drone.
- Le Game Thread n'attend jamais, sauf à la fermeture.
- Essais dans un réseau isolé, avec capture d'image relue.

## Points à surveiller
1. Bibliothèque ou Betaflight absents : message clair à l'écran, pas de plantage.
2. Radio branchée après le lancement, ou débranchée en vol.
3. Fenêtre qui perd le focus, clavier resté enfoncé.
4. Fermeture pendant le démarrage : aucun Betaflight restant.
5. Image à moins de 60 par seconde : mouvement toujours fluide.

### Tâche 1 : première image
`Plugins/DroneSim` : chargement de la bibliothèque sous un nom unique, `UDroneSimSubsystem`, `ADronePawn` avec caméra FPV (25°, 120°), sol plat, clavier de développement, OSD simple.
- [x] Test Unreal des conversions : axes, lacet de 90°, aller-retour.
- [x] Vol automatique de démonstration : armement, montée, avance ; image capturée et relue.
- [x] Cadence de la boucle de vol mesurée pendant l'affichage.
- [x] Fermeture : aucun processus restant.

### Tâche 2 : écriture du décor
API C : construire un `.dscol` et un `course.json` depuis sommets, instances, portiques et départ. Seuls `dscol` et `drone-course` écrivent les fichiers. Refus des maillages trop denses, avec leur nom.
- [ ] Aller-retour depuis le C ; maillage de triangles de 1 cm refusé.

### Tâche 3 : export et terrain de test
Commande d'export des acteurs marqués `DroneCollision` : maillage source, triangles réorientés. Terrain : portiques, murs, poteaux, câbles.
- [ ] Décor vu et décor touché superposés à 1 cm près.
- [ ] Choc contre un mur et passage d'un portique depuis Unreal.

### Tâche 4 : OSD complet et son
OSD de la section 11. Un son par moteur, calculé depuis son régime.
- [ ] Fréquence du son égale au régime, à 1 % près.

### Tâche 5 : latence
- [ ] Réglages d'affichage de la section 11, délai entre pas de simulation et image mesuré.
