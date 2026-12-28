// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"

namespace DroneUiWorlds
{
/** Ce contenu convient à ce monde ; nul : la Terre. Le simulateur refuse les autres au départ. */
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, const FDroneUiDrone& Drone);
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, const FDroneUiWeather& Weather);
DRONEUIMODEL_API bool Allows(const FDroneUiWorld* World, EDroneUiMode Mode);
}
