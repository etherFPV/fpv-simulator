// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiOptions.h"

/** Fenêtre, qualité et limite d'images d'Unreal. Rien n'est écrit dans ses propres fichiers : les choix sont dans interface.toml. */
namespace DroneUiDisplay
{
FDroneUiWindow Window();
TArray<FIntPoint> Sizes(bool bFullscreen);
void SetWindow(const FDroneUiWindow& Window);
void Apply(const FDroneUiOptions& Options);
}
