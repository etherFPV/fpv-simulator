// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiWorlds.h"

bool DroneUiWorlds::Allows(const FDroneUiWorld* World, const FDroneUiDrone& Drone)
{
	return World ? Drone.Id.Equals(World->Drone, ESearchCase::CaseSensitive) : Drone.EarthProblem.IsEmpty();
}

bool DroneUiWorlds::Allows(const FDroneUiWorld* World, const FDroneUiWeather& Weather)
{
	return !World || FMath::Max(Weather.Wind, Weather.Gust) <= World->WindMax;
}

bool DroneUiWorlds::Allows(const FDroneUiWorld* World, EDroneUiMode Mode)
{
	return !World || Mode == EDroneUiMode::Free || (World->bAir && Mode == EDroneUiMode::TimeTrial);
}
