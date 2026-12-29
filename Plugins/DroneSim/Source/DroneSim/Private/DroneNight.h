// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLamps.h"
#include "GameFramework/Actor.h"

#include "DroneNight.generated.h"

class UMaterialInterface;
class UPointLightComponent;

/** La nuit : portiques lumineux, bandes et lampe au départ, lampes de la carte. Rien de solide, rien n'est ajouté à la carte. */
UCLASS()
class ADroneNight : public AActor
{
	GENERATED_BODY()

public:
	static constexpr int32 MaxLamps = FDroneLampShare::MaxLit;

	ADroneNight();
	/** Après la carte, avant le vol. */
	void Show();
	virtual void Tick(float DeltaSeconds) override;

private:
	/** De chaque côté du départ, dans le sens du vol. */
	void LightStart(const FVector& Start, double Heading);

	void AddSpot(const FVector& At, float Lumens, float ReachCm, const FLinearColor& Color);

	struct FGlow
	{
		float Lumens, ReachCm;
		FLinearColor Color;
	};
	/** Portiques, lampes de la carte, puis le départ ; et ce que chacun éclaire. */
	TArray<FVector> Spots;
	TArray<FGlow> Glows;
	FDroneLampShare Share;
	bool bStarted = false;
	UPROPERTY()
	TArray<TObjectPtr<UPointLightComponent>> Lamps;
	UPROPERTY()
	TObjectPtr<UMaterialInterface> Glow;
};
