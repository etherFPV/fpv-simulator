# Boucle du club

Course en sous-bois pour un 5 pouces, carte de 120 × 80 m : 5 portiques, deux slaloms légers, deux troncs couchés à survoler, 3 tours. Environ 430 arbres semés par le générateur autour du tracé, couloir libre de 2,2 m. Le jeu pose un arbre au sommet de chaque tronc, à 7 m.

**Feuillage non contrôlé** : ces arbres sont un décor du jeu, absent du paquet. Le contrôle ne sait donc pas s'ils cachent un portique, et le drone traverse le haut des troncs, les branches et les feuilles, tous au-dessus de 7 m. Portiques et points de contournement ont leur centre à 2,2 m du sol au plus.

`drone-map check` avec `5inch-6s` (non calé), règles 1.2.0 : accepté, aucun problème. Tour estimé : 196 m, 14,0 s, 14 m/s au plus.

Vols du 28/12/2026, `drone-headless parcours` avec le vrai Betaflight, pilote d'essai en Acro, même drone : 4 vols de trois tours sur 4 sans choc, à 100 % de la vitesse estimée. Tour de 14,0 s, 0,09 m d'écart au tracé au plus. Volée à nouveau, 4 sur 4, après la correction des troncs couchés, posés 4 à 6 cm plus bas.

Série du 28/12/2026 pour l'extension « Plein air », critère fixé avant : **24 vols de trois tours sur 24 sans choc**, un bruit de capteurs différent à chaque vol, 0,09 m d'écart au plus. Publiée en 1.0.0 dans `extensions/etherfpv.plein-air`.

Pas encore volée dans Unreal, ni par un pilote. Densité, rayons et hauteurs des troncs, largeur du couloir : à caler.
