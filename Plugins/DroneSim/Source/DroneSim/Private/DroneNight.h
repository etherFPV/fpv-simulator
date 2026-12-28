// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "GameFramework/Actor.h"

#include "DroneNight.generated.h"

class UMaterialInterface;
class UPointLightComponent;

/** La nuit : portiques lumineux, bandes et lampe au départ. Rien de solide, rien n'est ajouté à la carte. */
UCLASS()
class ADroneNight : public AActor
{
	GENERATED_BODY()

public:
	/** Autant de lampes au plus, sans ombre : limite du budget d'image. */
	static constexpr int32 MaxLamps = 8;

	ADroneNight();
	/** Après la carte, avant le vol. */
	void Show();
	virtual void Tick(float DeltaSeconds) override;

private:
	/** De chaque côté du départ, dans le sens du vol. */
	void LightStart(const FVector& Start, double Heading);

	/** Portiques, puis le départ. */
	TArray<FVector> Spots;
	bool bStarted = false;
	UPROPERTY()
	TArray<TObjectPtr<UPointLightComponent>> Lamps;
	UPROPERTY()
	TObjectPtr<UMaterialInterface> Glow;
};
