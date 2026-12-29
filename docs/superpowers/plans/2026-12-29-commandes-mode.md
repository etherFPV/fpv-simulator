# Écran Commandes : mode de manches et manette dessinée

Étape 1 de la préparation du drone (conception approuvée le 29/12/2026).
But : choisir le mode de manches d'une manette, et voir ce que lit le jeu. Betaflight reçoit toujours les mêmes voies.

- Mode 2 par défaut, sans changement. Les modes 3 et 4 existent aussi : même code, aucun coût.
- Une radio n'a pas ce choix : son mode se règle dans la radio.
- Changer de mode déplace les axes, jamais le sens : « tangage inversé » reste au tangage.
- Le premier étalonnage gardé à côté (`.precedent.toml`) n'est pas remplacé par un changement de mode.

- [x] **1. `drone-radio`** : `Calibration::stick_mode() -> Option<u8>`, `set_stick_mode(u8) -> bool`.
  Essais : quatre modes, chaque manche sur la bonne voie ; aller-retour identique ; sens gardé ; radio intacte.
- [x] **2. Interface C, version 37** : `DS_CONTROL_MODE`, et dans `DsControlsView` : `stick_mode`, boutons et état d'armement et d'Angle.
  Essais : mode enregistré, refusé pour une radio ou une valeur inconnue.
- [x] **3. Menus** : ligne « Mode » sous « Étalonnage », manette seulement. Essai `DroneUi.Commandes`, vu échouer.
- [x] **4. Dessin** : manette avec manches qui bougent, noms des voies, boutons d'armement et d'Angle ; pour une radio, six voies en barres. Vérifié en image, de jour, de nuit, à 100 et 150 %.
- [x] **5. Leçons** : les deux manches montrés pendant une leçon suivent le mode choisi (`DsRadioState.stick_mode`). Essai `DroneSim.Lecon.Manches`.
- [x] **6. Contrôles** : `verifier.sh complet`, essais Unreal, relecture indépendante, GitHub, fusion.
