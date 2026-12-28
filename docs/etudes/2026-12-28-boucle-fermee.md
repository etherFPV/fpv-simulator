# Réalisme en boucle fermée : le contrôleur réel dans la comparaison

Plan : `docs/superpowers/plans/2026-12-28-realisme-boucle-fermee.md`. Suite de `2026-12-27-separation-des-causes.md`.

## Protocole, écrit avant toute mesure
Vols : les 24 vols de **calage** TII (Bosello et al., 2024, CC BY 4.0). Les seuils sont ceux du plan. Ce qui suit précise seulement ce que le plan laissait ouvert.

### Voies publiées
Extraites pour ces 24 vols et aucun autre. Elles viennent de la même version 3.0.0 et de la même licence que les autres fichiers.

| Montage | Cadence | Trous de plus de 25 ms | Remarque |
|---|---|---|---|
| 0, autonome, petits circuits | 3,7 ms, irrégulière | 20, tous dans `07a` | Ordres de l'ordinateur ; délai jusqu'au contrôleur inconnu |
| 1, autonome, grand circuit | 6,3 ms | aucun | 26 à 34 % de lignes répétées ; roulis en butée à 2000 |
| 2, piloté, petits circuits | 10 ms | aucun | Interrupteurs conformes aux réglages publiés |
| 3, piloté, grand circuit | 10 ms | aucun | Interrupteur d'armement à 2000 : les réglages publiés n'arment que de 1300 à 1700 |

**Montage 3 : les réglages publiés ne sont donc pas ceux de ces vols.** La porte est mesurée quand même, sans rien changer aux réglages.

### Contrôleur
- Betaflight 4.3.1 officiel, compilé à part. Il refuse les paquets du jeu : 136 octets au lieu de 144, et les voies par MSP. L'outil `drone-loop` parle ce format ; rien de Betaflight n'est copié.
- Réglages : ceux du profil 0 publié, sans retouche ; rates : voir plus bas. Ralenti de 5,5 % (valeur par défaut), protocole de sortie analogique à la même échelle que DShot. Garde-fou de décollage coupé, car il n'a de sens qu'en boucle fermée. Lacet inversé au montage 3.
- Absents de SITL : filtre RPM, notch dynamique, compensation de tension. Cette dernière réduit la plage des moteurs de 15 % au plus, batterie pleine.
- SITL tourne à mi-vitesse : il règle lui-même son horloge sur l'heure annoncée.

- **SITL 4.3.1 plante tel que publié**, au démarrage : il règle une tâche avant de l'avoir créée. Cette ligne, sans effet sur le vol, est retirée de la copie isolée. Il s'arrête aussi quand deux trames de voies arrivent à moins de 1 ms : elles sont espacées de 3 ms au moins.

### Quel profil de rates ? Lu dans les voies, avant de mesurer la porte
Rapport entre rotation mesurée et voie, sous 1,5 Hz, ramené à fond de manche (`essais/boucle/echelle_voies.py`) :

| Montage | Roulis, tangage, °/s | Lacet, °/s | Profil publié qui correspond |
|---|---|---|---|
| 0 | 463 à 481 | 446 à 483 | **1** (462 attendus) |
| 1 | 1002 à 1038 | 526 | Aucun |
| 2 | 149 à 191 | 187 à 256 | **0** (160 près du centre, plus loin du centre) |
| 3 | 326 à 461, et 750 à 801 en pointe | 240 à 251 | Aucun : 0 plafonne à 533, 1 à 462 |

Le ralenti de 0,056 noté dans les vols confirme les 5,5 % supposés.

**Précision du protocole, ajoutée avant toute mesure de porte** : le montage 2 est jugé avec le profil 0, le montage 0 avec le profil 1. Le profil 1 est aussi mesuré au montage 2 et montré. Les montages 1 et 3 gardent le profil 1, actif dans les réglages publiés, tout en sachant qu'il n'est pas le leur. Aucun autre réglage ne change.

### Porte
- Gyro noté à 500 Hz, donné à 1 kHz en ligne droite entre deux mesures ; voies données à leur date.
- **Retard** : décalage de −60 à 60 ms qui rend l'erreur la plus petite. **Erreur** : ce qui reste une fois ce retard retiré, de 3 à 15 Hz, en vol. C'est le choix le plus favorable à l'ouverture, puisque le retard est jugé à part.
- Verdict sur la sortie **brute** de SITL. L'erreur sans recalage et le rapport d'amplitude sont montrés, sans effet sur le verdict.

### Avant/arrière et gauche/droite, sous 2 Hz
- Ordre donné : rotation mesurée, avec des rates élargies à 1022 °/s pour ne pas buter. Moyenne des quatre commandes ramenée à celle du vol.
- Erreur : écart efficace, rapporté à la valeur efficace réelle ; des commandes égales donnent 100 %. Biais : moyenne de l'écart dans chaque tranche.
- Centrage, masse et retard ajustés sur les autres vols du même montage, comme dans l'étude précédente.
