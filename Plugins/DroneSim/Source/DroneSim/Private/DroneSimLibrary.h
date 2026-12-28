// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "DroneSimFlight.h"
#include "drone_sim.h"

DECLARE_LOG_CATEGORY_EXTERN(LogDroneSim, Log, All);

namespace DroneSim
{
/** Fonctions de la bibliothèque Rust, ou nul si elle n'est pas chargée. */
const DsApi* Api();
/** Pourquoi elle ne l'est pas. */
const FString& LoadError();
/** Fichiers du jeu lus par Rust et Betaflight : dans le dépôt avec l'éditeur, à côté du programme dans le jeu empaqueté. */
enum class EGameFile : uint8 { Library, Betaflight, Base, Rival, Headless };
FString GameFile(EGameFile File);
}

/** Catalogue ouvert et sa liste, ou la raison de son refus. */
struct FDroneLibrary
{
	DsCatalog* Catalog = nullptr;
	TArray<FDroneContent> Contents;
	FString Error;
};
