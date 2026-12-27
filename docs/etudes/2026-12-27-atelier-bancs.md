# Atelier : le calcul face aux bancs publiés

**En bref** : l'atelier prédit bien la poussée et le régime à plein gaz, y compris pour deux couples moteur-hélice jamais utilisés (+1,5 et −0,6 % en poussée). **Il ne sait pas encore les prédire à bas gaz** : il manque 34 à 54 % de poussée vers 20-25 % des gaz. Le critère de 15 % sur ces deux couples est **raté**. Ni le calcul ni les seuils n'ont été retouchés après ce résultat.

Sources et couples mis de côté : `2026-12-27-atelier-sources.md`. Les valeurs des bancs n'ont pas de licence : elles restent dans le catalogue local. Ici : écarts et empreintes.

## Prédictions enregistrées avant les résultats
Écrites le 28/12/2026 avec le code de l'enregistrement `0ddff09`.

**Ce que git prouve** : les empreintes des prédictions sont enregistrées (`0198ae4`) avant les résultats, et les seuils, écrits dans le plan, n'ont pas changé. **Ce qu'il ne prouve pas** : que les mesures n'avaient pas été lues. Celles de C1 et C2 étaient déjà recopiées sur le disque, dans le relevé des sources. Le calcul, lui, ne lit jamais un banc mis de côté : un essai le vérifie.

| Fichier local | Empreinte BLAKE3 |
|---|---|
| Prédictions C1 et C2 (kf, kq, résistance, courant à vide) | `ccbe2de55df148fd8f2a6d565862c6b12f67b1a1cbc5cd0c42a27bbcf3faef24` |
| Liste des empreintes des fiches moteurs et hélices | `eb60ef8e5b78c97a3ab36930f300abd58daf63a6c8604399247a39981d800690` |

- **Lecture** : poussée au régime établi, tension de chaque ligne du banc, commande de l'ESC supposée égale aux gaz, limite de courant levée.
- **Critère, inchangé** : 15 % sur la poussée, à chaque ligne au-dessus du ralenti. Le plein gaz est aussi donné à part.

## Résultat des deux prédictions : critère raté
Écart = calcul / mesure − 1, en %. Limite : 15 % de poussée à chaque ligne.

| Gaz | C1, poussée | C2, poussée | C1, régime | C2, régime |
|---|---|---|---|---|
| 25 % | **−44,6** | **−45,8** | −25,2 | −25,4 |
| 50 % | **−21,3** | **−23,8** | −9,7 | −9,3 |
| 75 % | −10,9 | −13,6 | −4,4 | −3,9 |
| 100 % | +1,5 | −0,6 | +3,1 | +3,1 |

À poussée égale, sans passer par les gaz, il reste +0,6 à +3,8 % sur le régime et −6,7 à +9,3 % sur le courant. Limite : un seul laboratoire, donc une erreur commune à ses mesures ne se verrait pas.

## Tous les bancs publiés
`drone-hangar bench` sur le catalogue local : 23 bancs ajustés, 2 prédits. Code de retour 1.

| Critère, fixé d'avance | Limite | Pire écart | Hors limite | Verdict |
|---|---|---|---|---|
| Poussée, plein gaz | 8 % | −8,5 % | 1 ligne sur 23 | **raté** |
| Régime, plein gaz | 5 % | −1,0 % | 0 sur 23 | tenu, en partie par construction |
| Poussée, 40 à 60 % des gaz | 15 % | −33,9 % | 21 sur 33 | **raté** |
| Courant, 20 à 40 % des gaz | 15 % | −66,9 % | 16 sur 16 | **raté** |
| Poussée, couples mis de côté | 15 % | −45,8 % | 4 sur 8 | **raté** |

- **À bas gaz**, cause probable : la commande de l'ESC (section suivante). Les bancs ajustés montrent le même écart que les couples prédits ; il disparaît presque à poussée égale (régime à 6 % près).
- **Poussée à plein gaz à −8,5 %** : un moteur essayé en 4 éléments. Une seule constante de poussée par hélice y est un peu trop haute à bas régime et trop basse en haut. Cause inconnue.
- **Le régime à plein gaz est en partie juste par construction** sur les bancs ajustés : la résistance en est tirée. Seuls C1 et C2 sont des prédictions.
- **Courant à vide : 4,4 à 7,1 A sur les bancs du laboratoire, 0,5 à 3,0 A sur les autres.** Étiquette : « ajusté, absorbe d'autres pertes ». Ce n'est pas un vrai courant à vide, et la résistance ajustée se compense avec lui. Un seul point entre 20 et 40 % des gaz sur ces bancs : incertitude de 35 %.

## Commande de l'ESC
Le calcul, comme le jeu, suppose qu'un ESC applique au moteur « gaz × tension de la batterie ».

**Ce que disent les bancs ajustés**, sans C1 ni C2. Commande efficace = tension qu'il faut au moteur pour le régime mesuré, divisée par celle de la batterie :

| Gaz | Laboratoire (bancs 1 à 3) | Fabricant (banc 4) | Revue (banc 5) | 0,11 + 0,89 × gaz |
|---|---|---|---|---|
| 20 % | | 30 à 32 % | | 29 % |
| 25 % | 31 à 34 % | | | 33 % |
| 40 % | | 48 à 51 % | | 47 % |
| 50 % | 54 à 58 % | | 52 % | 56 % |
| 60 % | | 64 à 65 % | 60 à 62 % | 64 % |
| 75 % | 78 à 82 % | | | 78 % |
| 80 % | | 81 à 84 % | 84 à 85 % | 82 % |
| 100 % | 100 à 101 % | 100 % | 100 % | 100 % |

- **Loi suggérée** : presque une droite, `commande ≈ 0,11 + 0,89 × gaz`, à 5 points près. Elle s'explique si l'échelle des gaz du banc part du ralenti et non de zéro ; ce n'est pas prouvé. Elle est lue après coup : c'est une **hypothèse**, employée nulle part.
- **Indice indépendant de la résistance et du courant à vide** : à 20 et 25 % des gaz, la seule tension due au régime vaut déjà 24 à 29 % de celle de la batterie, toujours plus que les gaz. « Commande = gaz » y est donc impossible en régime établi, sauf KV faux.
- **Pas la même loi partout** : le banc 5 est presque sans écart à 50 et 60 %. Le matériel et ses réglages comptent.

- **Les vols réels la contredisent en partie** : sur les vols publiés TII, l'ajustement donne un décalage de commande de +2,9 points seulement (`2026-12-27-calage-vols-reels.md`), contre environ +9 pour cette loi à 20 % des gaz.
- **Conclusion : loi non retenue, physique du jeu inchangée.** Elle décrit ces bancs, pas les ESC en général.

**Données publiées, non utilisées, qui permettraient de juger**

| Données | Ce qu'elles apportent | Limite |
|---|---|---|
| Ligne « ralenti » des bancs 1 à 3, écartée ici | Régime à gaz nuls : la droite prédit environ 11 % de commande | Commande exacte du ralenti non publiée |
| [Banc à moteur 920 KV, hélice 8 pouces](https://ieee-dataport.org/documents/thruststanddataset) | Poussée, régime, grandeurs électriques, consigne d'ESC de 1399 à 1832 | CC BY 4.0, mais compte payant ; pas un 5 pouces ; lu sur la page seulement |
| [Article sur un ensemble ESC, moteur, hélice](https://arxiv.org/abs/2312.09981) | Modèle « commande = gaz » jugé bon sur toute la plage, sur le tableau d'un fabricant : **avis contraire au nôtre** | Autre taille ; résistance non mesurée à part |
| [NeuroBEM](https://rpg.ifi.uzh.ch/neuro_bem/Readme.html) | Régimes et tension en vol, journaux Betaflight | Vu dans un résultat de recherche ; site injoignable le 28/12/2026 ; présence des commandes et licence à vérifier |

La première ligne est immédiate. Un journal de vol avec commandes, régimes et tension, sur un 5 pouces, trancherait mieux : NeuroBEM est à lire d'abord. Fixer la loi et le critère avant d'ouvrir ces données.

## Incertitude affichée par l'atelier
- Gaz de stationnaire : 5 à 95 % des tirages selon les incertitudes de masse, de KV, d'hélice et de batterie. Le bas est encore baissé de **12 points** sous 75 % des gaz, de 8 à partir de 75 %, pour la commande de l'ESC. Ces deux nombres sont les plus grands écarts du tableau ci-dessus, bancs ajustés seulement (11,7 et 7,2), arrondis vers le haut.
- Le refus « plus de 70 % des gaz » emploie la valeur calculée, la plus sévère.
- Un drone qui ne tient pas en l'air batterie pleine : « aucune durée, trop lourd pour voler ». Une poussée hors de portée devient un plein gaz.
- L'autonomie ne passe pas par les gaz : seule la puissance à poussée donnée y compte.

## Durée de vol publiée (D1)
Montage de même masse au décollage et même batterie, pièces génériques, banc **emprunté** à un moteur voisin : le vrai moteur n'a pas de banc publié.

- **Stationnaire : 3,9 à 10,0 min, médiane 6,6.** La durée publiée est dans la fourchette, la médiane est 12 % plus courte.
- **Contrôle faible** : fourchette large, durée de vendeur arrondie, règle d'arrêt inconnue. Aucune durée publiée de promenade, freestyle ou course : ces trois chiffres restent sans vérification.
