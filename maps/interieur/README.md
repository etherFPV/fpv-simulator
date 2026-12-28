# Maison

Course d'intérieur pour un petit drone caréné de 65 mm. Maison générée de 12 × 8,6 m : séjour, cuisine, deux chambres et salle de bain autour d'un couloir de 1,2 m, plafond à 2,6 m, vitres solides.

Un tour : salon, porte vers la cuisine, sortie de la cuisine, couloir, demi-tour dans la salle de bain, couloir en sens inverse, demi-tour dans la chambre. Neuf passages, dont le portique du couloir dans les deux sens. Portiques de 80 × 120 cm, barres de 2 cm.

`drone-map check` avec `whoop-65-1s` (non calé), règles 1.2.0 : accepté. Avertissements : des portiques se voient moins d'une seconde avant le passage, à cause des murs et des virages. Tour estimé : 26 m, 9,2 s.

Vols du 28/12/2026, `drone-headless parcours` avec le vrai Betaflight, trois tours chacun :

| Pilote d'essai | Allure | Vols | Choc | Tour | Écart au tracé, au plus |
|---|---|---|---|---|---|
| Acro | 1 | 3 sur 3 | aucun | 9,3 s | 0,18 m |
| Angle, 60° au plus (ancien) | 0,7 | 1 sur 1 | aucun | 14,1 s | 0,35 m |
| Angle, 60° au plus (ancien) | 0,85 | 1 sur 1 | aucun | 11,7 s | 0,35 m |
| Angle, 60° au plus (ancien) | 1 | 0 sur 1 | portique du couloir, à 2,8 m/s | — | — |

Le choc a disparu avec le pilote en Acro, sur la même carte.

Paquet livré : `extensions/etherfpv.base/data/maps/maison/1.0.0.dsmap`, avec le tracé des adversaires pour ce drone.

Dans Unreal, le 28/12/2026 : décor à l'échelle, portiques orange bien visibles sur les murs clairs. Aucun tour entier contrôlé : le vol de démonstration passe 4 portiques sur 9, avec deux touches légères. En course, deux adversaires sur trois ont fini leurs trois tours ; le troisième a touché le montant de la première porte. Corrigé par temps calme ; dans le vent, il abandonne encore.

Dimensions des meubles et des fenêtres : supposées.
