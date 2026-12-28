// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Affichage en vol choisi par le pilote. Par défaut, celui que le jeu a toujours eu. */
struct FDroneOsdOptions
{
	/** Faux : il ne reste que ce qui est imposé. */
	bool bShown = true;
	bool bCurrent = true;
	/** 0 aucune, 1 en km/h, 2 en m/s. */
	int32 Speed = 1;
	bool bLaps = true;
	bool bGate = true;
	/** De 1 à 1,5. */
	float Size = 1;
	/** Fond sombre derrière les textes. */
	bool bBack = true;
	/** Couleurs que chacun distingue. */
	bool bDistinct = false;
};

/** Imposed : assistance, non classé, non calé, armement, consignes et alertes, jamais masqués. */
enum class EDroneOsdItem : uint8 { Imposed, Battery, Current, Speed, Clock, Laps, Gate };
/** Ordre de priorité, de la moins à la plus urgente : hors de la carte, le drone revient bientôt au départ, ce que la batterie ne doit pas cacher. */
enum class EDroneAlert : uint8 { None, Edge, Low, Land, Empty, Outside, Frozen };

namespace DroneSim
{
DRONESIM_API bool OsdShows(EDroneOsdItem Item, const FDroneOsdOptions& Options);
/** Une seule alerte à la fois. `Battery` : `battery_alert` ; `Place` : `DS_PLACE_*`. */
DRONESIM_API EDroneAlert WorstAlert(bool bFrozen, uint32 Battery, uint32 Place);
/** Agrandissement d'une ligne : celui du pilote, réduit s'il la ferait toucher ses voisines, mais jamais sous 1. `X`, `Y` : place, de 0 à 1. `Width` : largeur sans agrandissement, en part de l'écran. */
DRONESIM_API float OsdGrowth(float Wanted, float X, float Y, float Width);
/** Teinte d'un message : la même, ou son équivalent de la palette d'Okabe et Ito, publiée pour rester distincte avec un daltonisme. */
DRONESIM_API FColor OsdColor(const FColor& Color, bool bDistinct);
}
