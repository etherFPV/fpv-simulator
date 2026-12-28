// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimFlight.h"
#include "DroneSimLibrary.h"

class ADirectionalLight;
class ASkyAtmosphere;
class ASkyLight;

namespace DroneSim
{
/** Faux si le monde est refusé, avec la raison. Attend le disque. */
bool ReadWorld(const DsCatalog& Catalog, const FString& Id, FDroneWorld& Out, FString& OutWhy);
/** Pourquoi ce drone ne part pas de la Terre, demandé comme au départ d'un vol, ou vide. `Out` : ses mesures, à zéro s'il est refusé. Attend le disque. */
FString EarthProblem(const DsCatalog& Catalog, const FString& Drone, DsVehicle& Out);
/** Part du son qui porte dans cet air, de 0 à 1. */
float SoundLevel(double Density, double SoundSpeed);
/** Teinte du sol d'un monde ; vide : garder celle de la carte. */
TOptional<FLinearColor> GroundColor(const FString& Sky);
/** Ciel, lumière et sol lointain, sans aucun effet sur le vol. `GroundCm` : altitude sous tout le sol de la carte. Un ciel inconnu laisse celui de la Terre. */
void ShowWorld(UWorld& World, const FString& Sky, double GroundCm, ADirectionalLight& Sun, ASkyLight& Light, ASkyAtmosphere& Air);
}
