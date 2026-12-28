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
- Réglages : profil 0 et rates 1 publiés, sans retouche. Ralenti de 5,5 % (valeur par défaut), protocole de sortie analogique à la même échelle que DShot. Garde-fou de décollage coupé, car il n'a de sens qu'en boucle fermée. Lacet inversé au montage 3.
- Absents de SITL : filtre RPM, notch dynamique, compensation de tension. Cette dernière réduit la plage des moteurs de 15 % au plus, batterie pleine.
- SITL tourne à mi-vitesse : il règle lui-même son horloge sur l'heure annoncée.

### Porte
- Gyro noté à 500 Hz, donné à 1 kHz en ligne droite entre deux mesures ; voies données à leur date.
- **Retard** : décalage de −60 à 60 ms qui rend l'erreur la plus petite. **Erreur** : ce qui reste une fois ce retard retiré, de 3 à 15 Hz, en vol. C'est le choix le plus favorable à l'ouverture, puisque le retard est jugé à part.
- Verdict sur la sortie **brute** de SITL. L'erreur sans recalage et le rapport d'amplitude sont montrés, sans effet sur le verdict.

### Avant/arrière et gauche/droite, sous 2 Hz
- Ordre donné : rotation mesurée, avec des rates élargies à 1022 °/s pour ne pas buter. Moyenne des quatre commandes ramenée à celle du vol.
- Erreur : écart efficace, rapporté à la valeur efficace réelle ; des commandes égales donnent 100 %. Biais : moyenne de l'écart dans chaque tranche.
- Centrage, masse et retard ajustés sur les autres vols du même montage, comme dans l'étude précédente.
