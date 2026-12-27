# Étape 0 : résultats

Date : 27/12/2026. Essai jetable, code dans `essais/etape0/`. Drone simulé immobile, **aucune physique**.
Machine : portable à 24 threads, circuit graphique intégré Radeon 890M, NixOS, Unreal Engine 5.9.0 précompilé.

## Décision

**Continuer avec l'approche A** : bibliothèque Rust chargée par un plugin Unreal. Un point reste à mesurer : la tenue sous forte charge, qui exige le réglage de priorité du système.

## Mesures

| Mesure | Seuil | Résultat | |
|---|---|---|---|
| Plugin compilé et chargé sous NixOS | oui | compilé en 20 s, chargé | ✅ |
| Réponses par paquet, sans Unreal, 60 s | ≥ 0,99 | 0,999 (0 retard) | ✅ |
| Réponses par paquet, Unreal sans affichage, 30 s | ≥ 0,99 | 0,991 | ✅ |
| Réponses par paquet, Unreal affichant la scène, 58 s | ≥ 0,99 | 0,998 | ✅ |
| Pas en retard de plus de 1 ms, mêmes essais | < 0,1 % | 0 | ✅ |
| Processus restants : fermeture, plantage, 20 cycles | 0 | 0 | ✅ |
| Compilation de shaders, **sans** priorité | ≤ 20 ms de trou | trou de 75 ms, ratio 0,92 | attendu |
| Compilation de shaders, **avec** priorité | ≤ 20 ms de trou | **non mesuré** | ⏳ |
| Réveil au p99, avec priorité | < 200 µs | **non mesuré** (sans priorité, machine calme : < 1 µs) | ⏳ |

Le ratio compte à partir de la première commande moteur : Betaflight met environ 0,15 s à l'envoyer.
Avec 24 calculs concurrents et sans priorité : ratio 0,78 et trou de 135 ms.
Une série d'affichage a eu 16 pas en retard et un trou de 37 ms, une seule fois en trois séries.

## Affichage

200 cubes, un soleil, un ciel, caméra mobile, sans limite d'images.

| Réglage | Moyenne | p99 |
|---|---|---|
| 1080p, réglages par défaut | 45,6 ms | 92,1 ms |
| 1080p sans nuages volumétriques | 22,0 ms | 44,8 ms |
| **1080p sans nuages, anticrénelage TAA** | **12,7 ms (79 images/s)** | 14,7 ms |
| 4K, rendu à 50 % | 18,1 ms (55 images/s) | 20,3 ms |
| 4K, rendu complet | 33,3 ms (30 images/s) | 35,5 ms |

- Les nuages viennent de la carte vide d'Epic : 13 ms à eux seuls. L'anticrénelage TSR en qualité maximale coûte environ 8 ms.
- **Choix conseillé** : 1080p, TAA, sans nuages volumétriques. La marge est d'environ 4 ms à 60 images/s ; un vrai décor la consommera vite.
- **Lumen : non concluant.** L'activer ne change presque rien (+0,3 ms), sans preuve qu'il était vraiment actif.
- L'éditeur du projet principal est resté ouvert pendant les mesures.

## Pièges à retenir

| Piège | Solution |
|---|---|
| La compilation échoue si un éditeur est déjà ouvert | `-NoHotReloadFromIDE` |
| L'accélérateur de compilation d'Epic écoute sur tout le réseau (port 1345) | `-NoUBA` |
| `Quit` ne ferme pas l'éditeur | `QUIT_EDITOR`, ou SIGTERM |
| Unreal refuse de tourner en root, donc sous `unshare -r` | rendre l'identité normale : `rust/isoler.sh` |
| Dans un réseau isolé, le cache Zen est inaccessible et Unreal plante | `-DDC=(EnginePak=InstalledEnginePak,Local)` avec `-LocalDataCachePath` ; déprécié par Epic |
| Le journal d'Unreal est vu comme binaire par `grep` | `grep -a` |
| Unreal écrit un jeton local dans `Config/DefaultEngine.ini` | ne jamais publier ce fichier généré |
| Betaflight meurt avec le **thread** qui l'a lancé, à cause de `PR_SET_PDEATHSIG` | le lancer depuis le thread de simulation |

## Non vérifié

- Bouton Play/Stop de l'éditeur : seuls `-game` et les cycles par commande sont essayés.
- Tenue pendant 30 minutes, vraie physique, collisions, manette, délai manche-image.
- Jeu empaqueté.

## Refaire les essais

```bash
scripts/build-betaflight.sh
(cd essais/etape0/rust && cargo build --release)
essais/etape0/scripts/build-plugin.sh
scripts/verifier.sh complet
essais/etape0/scripts/essais-unreal.sh
essais/etape0/scripts/mesurer.sh image      # ouvre une fenêtre
essais/etape0/scripts/mesurer.sh shaders    # à refaire quand `ulimit -r` affiche 20
```
