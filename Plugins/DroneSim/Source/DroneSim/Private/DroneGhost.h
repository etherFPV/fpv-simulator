// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneGhost.generated.h"

class UCameraComponent;

namespace DroneSim
{
/** Quadricoptère en traits, dans le repère du corps : deux bouts par trait, en cm. Tient dans la sphère de ce diamètre. */
TArray<FVector> GhostLines(double DiameterCm);
/** Largeur d'un pixel de l'image, en cm, à 1 cm de la caméra. */
double CmPerPixel(const UCameraComponent& Camera);
/** Largeur d'un trait, en cm : jamais plus fin à l'écran que `GhostPixels`. */
double GhostLineWidth(double DistanceCm, double CmPerPixel);
/** Moins, un trait clignote de loin [supposé]. */
constexpr double GhostPixels = 1.5;
}

/** Drone du record à battre, en traits : ni choc, ni ombre, ni son. Le simulateur donne sa place. */
UCLASS()
class ADroneGhost : public AActor
{
	GENERATED_BODY()

public:
	ADroneGhost();
	/** À chaque image. `Eye` : la caméra ; trop près d'elle, le fantôme gênerait et disparaît. */
	void Follow(const DsGameState& Game, double DiameterCm, const FColor& Color, const FVector& Eye, double CmPerPixel);

private:
	UPROPERTY()
	TObjectPtr<class ULineBatchComponent> Lines;
};
