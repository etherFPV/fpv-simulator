# fpv-simulator

Simulateur de drones FPV quadrimoteurs, piloté par le vrai firmware Betaflight et affiché dans Unreal Engine 5.9.

> **État : en conception. Le code présent est un essai technique, pas une version utilisable.**

## In English

An FPV quadcopter simulator: Rust physics, the real Betaflight firmware running as a separate process, Unreal Engine 5.9 rendering, a procedural map generator and a drone workshop that AI agents can drive through MCP servers. **Design stage: the only code is a throwaway technical spike, there is nothing to fly yet.**

## Ce qui est prévu

| Partie | Rôle | Langage |
|---|---|---|
| Noyau de vol | Physique, collisions, radio, liaison avec Betaflight | Rust |
| Plugin Unreal | Affichage, caméra, son | C++ |
| [Générateur de cartes](docs/generateur-de-cartes.md) | Cartes procédurales, assistées par IA (serveur MCP) | Rust |
| [Atelier de drones](docs/atelier-de-drones.md) | Pièces, performances, autonomie (serveur MCP) | Rust |

## Organisation prévue

```
rust/       tout le code Rust : vol, cartes, atelier, parties communes
Plugins/    plugin Unreal
extensions/ contenus du jeu : drones, réglages Betaflight, cartes
config/     fiche de mesure du calage
scripts/    compilation et lancement
docs/       documents de conception, publiés une fois approuvés
```

Tout le code est dans ce dépôt : un changement de format et ses effets se vérifient ensemble.

## Ce que ce dépôt ne contiendra pas

- **Unreal Engine** : à installer depuis Epic Games, sous son propre contrat.
- **Betaflight** (GPL-3.0) : téléchargé et compilé à part par un script, à une version figée. Il communique avec le simulateur par le réseau local et n'est jamais lié à son code.
- **Assets de tiers, données géographiques, catalogues de fabricants**.

## Où en est le projet

- [Conception du noyau de vol](docs/superpowers/specs/2026-12-27-noyau-de-vol-design.md), approuvée.
- [Étape 0](docs/superpowers/plans/2026-12-27-etape-0-essai-unreal.md), essai jetable réunissant Unreal, Rust et Betaflight : [résultats](docs/etudes/2026-12-27-etape-0-resultats.md).
- [Règles et budget des tests](docs/tests.md).

## Participer

Les tickets sont bienvenus. Le code n'est pas encore assez stable pour des contributions.

## Mises à jour et versions

- **Bibliothèques Rust** : Dependabot propose des mises à jour chaque lundi. Contrôles verts : elles sont fusionnées seules, sauf si une bibliothèque de calcul (`glam`, `parry3d-f64`, `rand_chacha`…) change : il faut alors les essais de vol sur une machine équipée. `libm` et `rmcp` restent figées.
- **Actions GitHub** : proposées aussi, fusionnées à la main.
- **Version** : `version` de `rust/Cargo.toml`, puis une étiquette git du même numéro (`v0.1.0`). GitHub contrôle le code et prépare un brouillon avec les outils Rust pour Linux. Il devient public seulement quand un responsable le publie.
- **Jeu complet** : `scripts/empaqueter.sh`, sur une machine où Unreal est installé. GitHub ne peut pas le compiler.

## Licence

Code : [Apache-2.0](LICENSE). Contenus de `extensions/` : [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.fr), sources dans [NOTICE](NOTICE). Copyright 2026 etherFPV contributors.

Projet indépendant, sans lien avec Epic Games ni avec l'équipe Betaflight, et non approuvé par eux. Les marques citées appartiennent à leurs propriétaires.

## Voler dans Unreal (en cours)

Le jeu s'ouvre sur ses menus : choisir un drone et une carte, voler, revenir au menu et recommencer. Dans un vol, Échap, P ou Options (manette) met en pause et permet de quitter. Pour reprendre à la radio ou à la manette, remettre d'abord les gaz au repère affiché ; si elle s'est débranchée pendant la pause, il faut réapparaître. Le thème, la langue et le dernier choix sont gardés.

Une option passe devant les menus : `-DroneCarte=bando` ou `-DroneModele=whoop-65-1s`. Sans carte, c'est un terrain de test avec quatre portiques, des murs, des poteaux et des câbles. `scripts/unreal.sh essai` fait un vol automatique : il passe un portique, touche un mur et vérifie l'endroit du choc.

```bash
scripts/build-betaflight.sh
scripts/unreal.sh compiler
scripts/unreal.sh voler
```

La radio (USB, mode joystick) ou la manette est reconnue seule ; `drone-headless radio` l'étalonne. Clavier, pour le développement : Entrée arme, Page haut et Page bas règlent les gaz, les flèches inclinent, Début et Fin tournent. Retour arrière repose le drone, P met en pause.
