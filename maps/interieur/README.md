# Maison

Course d'intérieur pour un petit drone caréné de 65 mm. Maison générée de 12 × 8,6 m : séjour, cuisine, deux chambres et salle de bain autour d'un couloir de 1,2 m, plafond à 2,6 m, vitres solides.

Un tour : salon, porte vers la cuisine, sortie de la cuisine, couloir, demi-tour dans la salle de bain, couloir en sens inverse, demi-tour dans la chambre. Neuf passages, dont le portique du couloir dans les deux sens. Portiques de 80 × 120 cm, barres de 2 cm.

`drone-map check` avec `whoop-65-1s` (non calé), règles 1.1.0 : accepté. Avertissements : des portiques se voient moins d'une seconde avant le passage, à cause des murs et des virages. Tour estimé : 26 m, 9,2 s.

Vols du 28/12/2026, `drone-headless parcours` avec le vrai Betaflight, trois tours :

| Allure | Passages | Choc | Tour | Écart au tracé |
|---|---|---|---|---|
| 0,7 | 28 sur 28 | aucun | 14,1 s | 0,35 m |
| 0,85 | 28 sur 28 | aucun | 11,7 s | 0,35 m |
| 1 | 6 sur 28 | portique du couloir, à 2,8 m/s | — | — |

**Limite** : le contrôle accepte la carte, mais le pilote d'essai touche le portique du couloir à pleine allure. Cause non établie : ce pilote est limité à 60° d'inclinaison (mode Angle). À revoler trois fois à 100 % avec le pilote en Acro.

Pas encore volée dans Unreal. Dimensions des meubles et des fenêtres : supposées.
