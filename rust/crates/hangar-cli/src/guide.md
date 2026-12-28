# Composer un drone FPV

## Démarche
1. `drone_catalog` : `models`, puis `parts`. Avec `fits`, chaque pièce est essayée sur un emplacement du drone.
2. `drone_create` depuis un modèle, ou en copie d'un drone de l'utilisateur : ne pas travailler sur le sien sans accord.
3. `drone_edit` avec `dry_run`, lire le rapport, puis sans `dry_run`.
4. `drone_compare` pour dire ce qui a changé.
5. `drone_validate` : une à deux minutes. Puis compte rendu à l'utilisateur.

## Lire un rapport
- Repère : x vers l'avant, y vers la gauche, z vers le haut, en mètres depuis le châssis.
- `src` : d'où vient une valeur. `suppose` et `a_caler` ne sont pas des mesures : le dire. `sigma` : incertitude relative, à un écart-type.
- `refusals` : ce drone ne peut pas être produit. `warnings` : à signaler à l'utilisateur.
- `thrust_to_weight` : 2 au moins pour voler, 5 pour le freestyle, plus pour la course. Ordres de grandeur.
- `hover_command` : part des gaz pour tenir en l'air. Bas, le drone est vif ; vers 0,5, il est lourd.
- `endurance_s` : du 5e au 95e centile. Donner la fourchette, jamais un seul chiffre.
- `cg_m` : une charge à l'avant ou à l'arrière ralentit deux moteurs et réduit la poussée utile.

## Ce qu'il ne faut pas dire
- Aucun drone composé n'est calé : `calibrated` est toujours faux.
- `verifie_simulation` prouve que la fabrication est juste et que le drone vole dans le simulateur. Pas qu'il volerait ainsi en vrai.
- Un vol réussi ne voit ni une mauvaise traînée de translation, ni des gains trop forts.

## Limites
- Les fiches de pièces ne se modifient pas ici : une donnée absente se demande à l'utilisateur, qui l'ajoute à son catalogue avec sa source.
- `drone_publish` n'écrit rien : donner sa commande à l'utilisateur, sans la lancer.
