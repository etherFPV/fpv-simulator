# drone-shape

Forme en triangles des pièces d'un drone, calculée depuis les mêmes fiches que le vol. `pieces(&Assembly)` rend les morceaux déjà posés et tournés, en repère FLU du drone, en mètres.

- **Exact** : la boîte ou le cylindre de chaque fiche ; le diamètre, le pas et le nombre de pales de l'hélice ; les bras de `drone_calc::arms`.
- **Dessin seulement** : ce qui est à l'intérieur de ces formes (plaques du corps, entretoises, puces, corde des pales). Aucune de ces mesures n'est une donnée du drone.
- **Pied du bras** : arrondi d'une demi-largeur (6 mm) au-delà de sa vis. Cette matière est dans la boîte du corps, donc déjà dans sa masse.
- **Barre** : dessinée jusqu'à la platine. Celle du calcul est plus courte, à matière égale : la partie commune est comptée avec la platine.
- **`uncounted`** : l'axe entre moteur et hélice et le support de la charge. Ils comblent un vide des fiches ; ni masse, ni traînée.
- **Triangles** : sens direct vus du dehors, en FLU. Pour Unreal, passer par le chemin des cartes (`ADroneGeneratedMap::MakeAsset`) : la réflexion et le sens d'Unreal s'y compensent déjà.
- **Fiche étrange** : dessin plus simple, jamais une panne. Un trou ou une petite pièce qui ne tient pas n'est pas dessiné ; un bras impossible non plus, le calcul refuse alors le drone.
- **Non dessiné** : l'anneau des châssis carénés, les câbles.

Images : `essais/atelier-formes`.
