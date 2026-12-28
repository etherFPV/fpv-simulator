// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"

/** Un autre monde que la Terre, dans la première ligne d'« Avant le vol ». */
struct FDroneUiWorld : FDroneUiContent
{
	/** Seul drone permis. */
	FString Drone;
	/** Phrase entière, derrière « En savoir plus ». La ligne courte est la clé `monde.court`. */
	FString AboutFr, AboutEn;
	/** Une météo plus forte n'est pas proposée, rafales comprises, en m/s. */
	double WindMax = 0;
	/** Faux : vol libre seulement. */
	bool bAir = true;
};

namespace DroneUiWorlds
{
/** Contenus à proposer sur ce monde ; nul : la Terre. Le simulateur refuserait les autres. */
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, const FDroneUiDrone& Drone, bool bFliesOnEarth);
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, const FDroneUiWeather& Weather);
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, EDroneUiMode Mode);
}
