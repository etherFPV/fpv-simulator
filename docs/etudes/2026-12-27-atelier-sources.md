# Atelier : sources figées avant tout calcul

Lot 0 du plan `docs/superpowers/plans/2026-12-27-atelier-etapes-1-a-5.md`. Relevé le 27/12/2026, avant la première ligne du lot B. Aucun calcul de moteur n'a été fait sur ces valeurs, sauf le contrôle « tension × courant = puissance » de chaque ligne.

**Où** : catalogue local, `~/.local/share/drone-simul/catalog/sources/`, hors du dépôt. Les noms, les adresses et les valeurs n'y sont pas publiés ici : aucune source ne donne de licence de réutilisation. Les pages d'origine sont gardées à côté des relevés.

**Empreinte BLAKE3 du dossier** :
```
8fa6f6e81b5080b0451c067ecfd9f4ec096fbdfdf75df7afbd6d3b2a420593a7
cd ~/.local/share/drone-simul/catalog/sources && find . -type f | LC_ALL=C sort | xargs b3sum | b3sum
```
Une empreinte différente plus tard veut dire que les sources ont changé.

## Bancs moteur-hélice, 5 pouces, 6S
| N° | Nature | Couples | Régime | Points par couple | Date de publication | Licence |
|---|---|---|---|---|---|---|
| 1 | Laboratoire amateur indépendant, moteur A | 5 | oui | ralenti, 25, 50, 75, 100 % | 05/11/2018 | Aucune, copyright |
| 2 | Même laboratoire, moteur B | 5 | oui | les mêmes | 11/12/2019 | Aucune, copyright |
| 3 | Même laboratoire, moteur C | 5 | oui | les mêmes | 04/02/2020 | Aucune, copyright |
| 4 | Fabricant ; quatre KV (dont un en 4S), deux hélices. Déjà cité par l'étude de calage | 8 | oui | 20, 40, 60, 80, 100 % | non indiquée | Aucune, tous droits réservés |
| 5 | Revue, tableau sans doute repris du fabricant. Déjà cité par l'étude de calage | 2 | oui | 50 à 100 % | mars 2024 | Aucune |

- **Courant** : côté batterie. Vérifié pour les bancs 1 à 3 (capteur placé avant l'ESC) ; **supposé** pour 4 et 5, qui ne l'écrivent pas.
- **Tension** : publiée à chaque ligne, sur les cinq bancs.
- **Zone 20 à 40 % des gaz** : deux points sur le banc 4, un sur les bancs 1 à 3, aucun sur le 5. Le critère de courant à 15 % ne vaut donc que pour le banc 4.
- **Bancs 1 à 3** : la commande exacte du ralenti n'est pas publiée. Leur ligne « 0 % » ne sert pas au calage. La ligne « 100 % » est une moyenne sur le palier. Le KV mesuré diffère de l'étiquette : −5 à +5 %.
- **Banc 5** : titres de colonnes décalés dans la page ; l'ordre réel est prouvé par la puissance et le rendement publiés.

## Couples mis de côté : « même moteur, autre hélice »
Choisis sur les noms seuls, avant de regarder leurs valeurs, puis marqués `held_out` dans le relevé.

| Couple | Mis de côté | Moteur ajusté sur | Hélice prise sur |
|---|---|---|---|
| **C1** | banc 2, moteur B avec l'hélice H5 | moteur B avec l'hélice H2, seulement | banc 1, moteur A avec H5 |
| **C2** | banc 3, moteur C avec l'hélice H4 | moteur C avec l'hélice H2, seulement | banc 1, moteur A avec H4 |

H2 est l'hélice que le laboratoire conseille pour comparer des moteurs. **Critère, inchangé** : poussée à 15 % sur chacun des deux couples ; leurs valeurs ne servent à aucun ajustement.

**Limite** : c'est une vraie prédiction, mais dans un seul laboratoire. Elle ne détecte pas une erreur commune à ses mesures.

## Durées de vol du 5 pouces du commerce
Versions, masses, batteries et durées sont dans le catalogue local (`durees.toml`, compris dans l'empreinte ci-dessus), pas ici.

| N° | Nature | Usage |
|---|---|---|
| D1 | Page d'un vendeur ; version, masse et capacité écrites, masse confirmée par le fabricant | **Critère d'autonomie**, en stationnaire |
| D2 | Page d'un vendeur ; capacité non écrite | Aucun : batterie inconnue |
| D3 | Extrait de recherche seulement | Aucun : page illisible |

Aucune mesure indépendante, et aucune durée publiée de croisière, de freestyle ou de course pour cette version : seul le stationnaire sera comparé. Une durée unique et arrondie est un contrôle faible.
