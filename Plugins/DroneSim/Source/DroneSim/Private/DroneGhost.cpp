// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneGhost.h"

#include "Camera/CameraComponent.h"
#include "Components/LineBatchComponent.h"
#include "DroneSimConvert.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"

/** Assez clair pour se voir sur l'herbe, assez pâle pour ne pas cacher un portique [supposé]. */
static constexpr float Opacity = 0.7f;
/** De près, en cm. */
static constexpr double LineWidth = 0.8;
static constexpr double TooNearCm = 50;

TArray<FVector> DroneSim::GhostLines(double DiameterCm)
{
	const double Radius = 0.18 * DiameterCm, Arm = DiameterCm / 2 - Radius;
	TArray<FVector> Out;
	for (int32 Rotor = 0; Rotor < 4; ++Rotor)
	{
		const FVector Hub = FRotator(0, 45 + 90 * Rotor, 0).Vector() * Arm;
		Out.Append({ FVector::ZeroVector, Hub });
		constexpr int32 Sides = 12;
		for (int32 i = 0; i < Sides; ++i)
		{
			auto At = [&](int32 k) { return Hub + FRotator(0, 360.0 * k / Sides, 0).Vector() * Radius; };
			Out.Append({ At(i), At(i + 1) });
		}
	}
	// Une flèche vers l'avant : elle montre où va le fantôme.
	const FVector Nose(0.45 * DiameterCm, 0, 0);
	Out.Append({ FVector::ZeroVector, Nose, Nose, Nose + FVector(-0.12, 0.08, 0) * DiameterCm, Nose, Nose + FVector(-0.12, -0.08, 0) * DiameterCm });
	return Out;
}

double DroneSim::CmPerPixel(const UCameraComponent& Camera)
{
	FVector2D Size(1920, 1080);
	if (GEngine && GEngine->GameViewport)
	{
		GEngine->GameViewport->GetViewportSize(Size);
	}
	return 2 * FMath::Tan(FMath::DegreesToRadians(Camera.FieldOfView / 2)) / FMath::Max(Size.X, 1.0);
}

double DroneSim::GhostLineWidth(double DistanceCm, double CmPerPixel)
{
	return FMath::Max(LineWidth, GhostPixels * CmPerPixel * DistanceCm);
}

ADroneGhost::ADroneGhost()
{
	// Ce composant n'a ni collision ni ombre.
	RootComponent = Lines = CreateDefaultSubobject<ULineBatchComponent>(TEXT("Traits"));
	Lines->SetCastShadow(false);
}

void ADroneGhost::Follow(const DsGameState& Game, double DiameterCm, const FColor& Color, const FVector& Eye, double CmPerPixel)
{
	Lines->Flush();
	if (!Game.has_ghost)
	{
		return;
	}
	const FTransform Place(DroneSim::ToUnreal(Game.ghost_attitude_wxyz), DroneSim::ToUnreal(Game.ghost_position_m));
	SetActorTransform(Place);
	const double Distance = FVector::Dist(Eye, Place.GetLocation());
	if (Distance < TooNearCm)
	{
		return;
	}
	const TArray<FVector> Ends = DroneSim::GhostLines(DiameterCm);
	const FLinearColor Shade = FLinearColor(Color).CopyWithNewOpacity(Opacity);
	const float Width = DroneSim::GhostLineWidth(Distance, CmPerPixel);
	TArray<FBatchedLine> Drawn;
	for (int32 i = 0; i < Ends.Num(); i += 2)
	{
		// Durée nulle : reste jusqu'à l'image suivante. Caché par les murs, comme un vrai drone.
		Drawn.Emplace(Place.TransformPosition(Ends[i]), Place.TransformPosition(Ends[i + 1]), Shade, 0.f, Width, SDPG_World);
	}
	Lines->DrawLines(Drawn);
}
