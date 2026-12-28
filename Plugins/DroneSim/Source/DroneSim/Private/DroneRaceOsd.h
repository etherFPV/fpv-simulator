// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "DroneSimLibrary.h"

namespace DroneSim
{
/** Temps donné par le simulateur, au millième, sans arrondir vers le haut : « 24.318 », « 1:04.250 ». */
FString LapText(uint64 Nanoseconds);
/** Écart, toujours avec son signe. */
FString DeltaText(int64 Nanoseconds);
/** Coins du passage, dans l'ordre du contour, repère d'Unreal. */
TStaticArray<FVector, 4> GateCorners(const DsGate& Gate);
/** Vrai si l'œil est du côté de la sortie : il faut faire le tour. */
bool IsBehindGate(const DsGate& Gate, bool bForward, const FVector& Eye);
}
