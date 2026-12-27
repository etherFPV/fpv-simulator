# Ajout de modèles à la bibliothèque des cartes

Conception : `2026-12-27-generateur-de-cartes-design.md`, sections 3 (« Modules ») et 9. Commande `drone-map module add`, avancée de l'étape 5.

Ce plan range et contrôle un modèle. Son emploi dans une carte vient après : il change le paquet (`map-format`) et l'affichage dans le jeu (`Plugins/`).

## Règles
- Réservé à l'humain : le serveur MCP ne propose ni n'exécute cet ajout.
- Un modèle qui ment n'entre pas : visuel sans collision, ou collision sans visuel, à plus de 5 cm.
- Un module rangé ne change plus et ne s'efface pas. Même contenu, même empreinte, un seul dossier.
- Licences : CC0-1.0, CC-BY-4.0, MIT, Apache-2.0. CC-BY-4.0 demande un auteur.
- Contenus d'Epic, Fab et Megascans interdits. Le programme refuse leurs adresses connues ; il ne peut pas reconnaître un fichier copié ailleurs, donc l'humain reste responsable de la source.
- Rien ne va dans le dépôt public.

## Choix
- Commande : `module add VISUEL.glb --proxy PROXY.glb --licence SPDX --source ADRESSE [--auteur NOM]`, puis `module list`.
- Rangement : `<travail>/modules/<empreinte>/` avec `visual.glb`, `proxy.glb` et `module.json` (licence, source, auteur, triangles, boîte, écart mesuré). Écrit dans un dossier temporaire, puis renommé.
- Lecture par la crate `gltf` 1.4.1 (MIT ou Apache-2.0), sans ses images. Refusés : fichier lié à un autre, animation, squelette, maillage compressé, valeur non finie, plus de 64 Mio.
- Repère : un point (x, y, z) du fichier devient (x, −z, y) en ENU.
- Écart de 5 cm : dans `map-check`, tenu par simu-dev. Ici, seulement la lecture et l'appel.
- Finesse du proxy : règle de coût de `dscol`, celle des cartes.

## Demande à simu-dev : l'écart de 5 cm
```rust
/// Triangles en mètres, ENU. Les deux sens : tout point du visuel est à 5 cm au plus du proxy, et l'inverse.
pub fn module_gap(visual: &[[DVec3; 3]], proxy: &[[DVec3; 3]]) -> Gap;
pub struct Gap { pub visual_to_proxy_m: f64, pub proxy_to_visual_m: f64, pub worst_at: DVec3 }
```
Il faut échantillonner les faces, pas seulement les sommets : un grand triangle peut cacher un trou en son milieu.

Trois exemples, sur un mur de 4 × 3 × 0,2 m percé d'une fenêtre de 1,5 m :
1. **Bon** : proxy égal au mur, visuel avec 2 cm de relief. Accepté.
2. **Un peu faux** : proxy décalé de 8 cm sur son épaisseur. Refusé, écart 8 cm.
3. **Piégé** : proxy plein, sans la fenêtre. Tous les points du visuel touchent le proxy : seul le sens proxy vers visuel le voit. Et son contraire : une barre visible dans la fenêtre, absente du proxy.

## Tâches
- [ ] Essais d'abord : chaque refus ci-dessus, témoin asymétrique pour le repère, second ajout identique, arrêt au milieu de l'écriture.
- [ ] Lecture `.glb`, refus, rangement, `module list`.
- [ ] Appel de `module_gap` quand il est dans `main`. D'ici là, la commande refuse : aucun module n'entre sans contrôle.
- [ ] Essai : le serveur MCP n'a aucun outil de module.
- [ ] `docs/generateur-de-cartes.md`, `scripts/verifier.sh complet`, demande en brouillon.

## Points ouverts
- Emploi dans une carte : retouche `add` avec une empreinte de module, `modules/` et `ATTRIBUTIONS.json` dans le paquet, `modules_lock`. Hors de l'éditeur, le jeu ne lit pas un `.glb` : le visuel devra passer par la voie de `scripts/decors.py`, ou être réduit à un maillage simple dans `scene.bin`. À décider avec simu-dev.
- Formes en ruine : le générateur peut les produire lui-même, avec un visuel égal à la collision. Elles n'attendent donc pas ce plan.
