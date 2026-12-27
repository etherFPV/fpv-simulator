// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "drone_sim.h"

DECLARE_LOG_CATEGORY_EXTERN(LogDroneSim, Log, All);

namespace DroneSim
{
/** Fonctions de la bibliothèque Rust, ou nul si elle n'est pas chargée. */
const DsApi* Api();
/** Pourquoi elle ne l'est pas. */
const FString& LoadError();
}
