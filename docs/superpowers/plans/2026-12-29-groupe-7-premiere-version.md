# Groupe 7 : finir la première version

Liste approuvée par l'utilisateur le 29/12/2026. Rien d'autre n'y entre, sauf un défaut trouvé par un contrôle.
Documents de référence : ceux de `CLAUDE.md`. Règles : `docs/tests.md`. Chaque correction a un essai vu échouer avant.

- [x] **1. Ports.** Pendant un vol du jeu, 5761, 5762 (TCP), 9003 et 9004 (UDP) ne sont plus joignables depuis le réseau local. Betaflight vole dans l'espace isolé (`Network::own`) ; le jeu relaie le seul port 5761 sur 127.0.0.1, pour Configurator. Si le système refuse l'isolement : le vol reste possible, et le joueur lit que les ports sont ouverts. Betaflight n'est ni modifié ni lié. Textes de l'aide corrigés.
- [ ] **2. Jeu installé.** Paquet construit par `scripts/empaqueter.sh`, contrôlé hors de l'éditeur : menus, vol, atelier, extension, sauvegarde gardée après une relance. Cadence et images longues du jeu complet mesurées ; cause des images de 25 à 60 ms cherchée.
- [x] **3. Records.** Défauts des audits (`drone-runtime/src/records.rs`, `drone-cabi/src/records.rs`, `drone-install/src/install.rs`) reproduits par un essai, puis corrigés.
- [ ] **4. Images.** Maison : plafond trop blanc, fenêtres grises. Bande noire sous l'horizon : `DroneSim.Horizon` allumé hors forêt. [Mesuré] coût 0,04 à 0,1 ms par image (bando, anneau, trois passages) ; décision 76 à corriger.
- [ ] **5. Lampes** des cartes : compilées et vues dans Unreal.
- [ ] **6. Vent.** (troncs : fait, décision 100) Il s'arrête sur les troncs (demande #139, à relire). Plus de « Dehors. Vent supposé » dans une maison fermée.
- [ ] **7. Leçon A2.** Distance à la personne affichée en direct ; un choc avec elle est une faute, et le drone ne la traverse plus.
- [ ] **8. Atelier.** Le refus d'un drone en course est dit à l'écran, avec sa raison.
- [ ] **9. Réunion** : relecture indépendante, `verifier.sh complet`, série Unreal, GitHub, fusion.
