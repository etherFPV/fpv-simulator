# Tests : règles et budget

But : attraper les vraies erreurs sans ralentir le développement.

## Quoi tester

- **Oui** : formats de fichiers et de paquets, calculs physiques, repères et signes, cas d'erreur visibles par l'utilisateur, tout bug corrigé.
- **Non** : accesseurs, code qui se contente d'appeler une bibliothèque, texte exact d'un message, détails internes.
- Un test vérifie un comportement et peut échouer pour une vraie raison. S'il fait double emploi, il est supprimé.
- On l'écrit avant le code et on le voit échouer. Pas de seuil de couverture.

## Deux niveaux

| Niveau | Quand | Budget |
|---|---|---|
| Rapide : `scripts/verifier.sh` | avant chaque commit | 60 s, 5 s par test |
| Complet : `scripts/verifier.sh complet` | fin de tâche, avec le vrai Betaflight | 5 min |
| Mesures : `scripts/verifier.sh mesures` | après un « complet » INCOMPLET, sur le même commit | 2 min |

Si seuls le C++ du jeu ou des textes (`docs/superpowers`, `docs/etudes`, `docs/decisions.md`, `docs/tests.md`) ont changé depuis un contrôle réussi dans la même copie, le niveau rapide ne refait pas Rust. Le niveau complet refait toujours tout.

Au niveau complet, les vols de `api-c-vol` tournent ensemble, un programme et un réseau isolé par vol, et le script dit lequel a échoué.

Un essai qui demande Betaflight, Unreal ou plus de 5 s porte `#[ignore]` et n'est lancé qu'au niveau complet.

L'essai `shapes_fly` de `hangar-core` (formes de l'atelier avec le vrai Betaflight) n'entre pas dans `verifier.sh complet` : plus d'une minute par forme. Il se demande à part : `FORMES_HEADLESS=… FORMES_BETAFLIGHT=… cargo test --release -p hangar-core shapes_fly -- --ignored --nocapture`.

`scripts/composants.sh essai` (environ 1 min) contrôle ce qui accompagne le jeu empaqueté : ni chemin ni nom de la machine, licences complètes, glibc 2.28 au plus, recette de Betaflight suivie à la lettre, vol avec les fichiers livrés. À lancer avant un empaquetage ou quand une dépendance change.

`scripts/controler-paquet.sh essai` (environ 20 s, sous le verrou d'Unreal) vérifie le contrôle « rien de privé » : un faux paquet propre est accepté, puis refusé une fois par règle. À lancer quand ce contrôle change.

`scripts/essai-empaqueter.sh`, avec un faux moteur et son propre verrou, vérifie `scripts/empaqueter.sh` : échec toujours expliqué, arrêt qui n'oublie aucun descendant, verrou tenu tant qu'Unreal vit, jeu lancé par un lien. À lancer quand ces scripts changent.

`scripts/essai-extensions.sh` (environ 20 s, dans `nix-shell`) signe une extension avec une clé jetable, essaie les refus de signature, tue 30 installations au hasard, puis installe sur un disque plein. Non essayé : que `fsync` protège d'une panne de courant. À lancer quand `drone-install` ou la signature changent.

`scripts/niveaux.sh` (environ 4 min) fait voler 20 fois chaque niveau d'adversaire sur `anneau-10` et `bando` : au moins 18 arrivées, temps médians dans l'ordre. `METEO=rafales TOURS=3` fixe la météo et le nombre de tours : les rafales permises à chaque niveau (`drone-pilot/src/level.rs`) en viennent. À lancer quand le pilote, les niveaux ou un tracé changent.

`scripts/essai-paquet.sh JEU` essaie un jeu empaqueté comme chez un joueur : menus, vol, pièce, atelier, réglages gardés, extension de la communauté puis signée par une clé jetable, conteneur posé dans `Saved/Paks` ignoré, jeu tué net et textes de panne à la manette virtuelle en Shipping ; vols automatiques et record gardé en Development. Les images `refus.png` et `avant-vol.png` se relisent à l'œil. La partie `rendu` (bando) ou `rendu-CARTE` mesure les images par seconde, à demander, machine calme : chaque image de plus de 20 ms est écrite avec les temps d'Unreal et l'attente d'un cœur libre. Il exige `/dev/uinput`. À lancer avant une version ; il n'entre pas dans `verifier.sh`.

## Mesures de temps

Au niveau complet, `scripts/mesurer.sh` lance seuls, avant les autres essais, le coût d'un pas (`cout budget`), celui de la météo, le contrôle des plus grandes cartes (`cout-cartes`) et la cadence avec Betaflight (60 s, puis 20 s dans un réseau isolé). Le temps processeur dépend lui aussi de la charge : cœurs et mémoire sont partagés. Il note les cœurs pris par d'autres programmes et exige la priorité temps réel. Au-delà de 2 cœurs [supposé], ou sans cette priorité, le résultat est « NON MESURABLE » : le contrôle complet finit alors par « INCOMPLET », code 3. Ce n'est pas une réussite : relancer `scripts/verifier.sh mesures` sur une machine calme et le même commit, sans toucher aux seuils.

Un vol qui ne rate que la règle des silences (20 ms) pendant que d'autres programmes prennent plus de 2 cœurs ne prouve rien : le contrôle refait alors tous les vols seuls, et ce second essai décide. Machine calme ou autre faute : c'est un échec.

Une machine déjà occupée est refusée en 2 s. Les contrôles de toutes les copies de travail partagent un verrou (`mesure.verrou`, dans le dossier git commun) : plusieurs peuvent compiler et essayer ensemble, une mesure passe seule. Cette attente ne compte pas dans le budget ; après 5 min, une mesure rend le code 3 et un autre contrôle échoue. Une compilation lancée à la main et Unreal n'ont pas ce verrou : la limite de 2 cœurs les voit.

Un seul contrôle `complet` ou `mesures` à la fois (`complet.verrou`) : le suivant attend 20 min au plus, hors budget. Un contrôle réussi sur un commit propre, sans fichier nouveau oublié, est noté dans `controles.txt`, au même endroit.

Unreal a le sien (`unreal.verrou`) : `scripts/unreal.sh` compile ou essaie pour une seule copie à la fois et attend son tour 20 min au plus, puis rend le code 3 sans rien lancer. `voler` n'attend jamais. Débrancher radio et manette avant un essai : le vol automatique leur obéirait.

## Surveillance

Le script affiche la durée de chaque étape et la compare au budget, puis garde un historique local dans `travail/mesures.csv`, échecs et mesures impossibles compris. Un dépassement avertit sans bloquer. S'il se répète trois fois : accélérer, déplacer au niveau complet ou supprimer le test le plus lent, avant d'en ajouter d'autres.

`scripts/productivite.sh` réunit les historiques de toutes les copies de travail et signale les étapes qui ralentissent. À lancer en fin d'étape du projet.

Quand l'étape `tests` échoue, le nom de chaque essai raté est noté dans `travail/echecs.csv`, avec la date, le commit et la charge. `scripts/productivite.sh` montre ceux qui reviennent : défaut réel ou essai fragile, il se corrige. `scripts/essai-verifier.sh` essaie ces deux scripts, avec un faux `cargo` ; GitHub le lance à chaque demande.

`scripts/essai-unreal.sh` (environ 20 s, sans Unreal) essaie `scripts/unreal.sh` et `scripts/ui.sh` avec un faux jeu : planté, figé, sorti en erreur, essai raté, absent ou coupé. À lancer quand ces scripts changent.

Une seule relecture complète par étape du projet, pas à chaque commit.
