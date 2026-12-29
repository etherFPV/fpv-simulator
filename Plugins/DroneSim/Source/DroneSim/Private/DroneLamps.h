// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

namespace DroneSim
{
/** Teinte des lampes posées dehors, supposée : plus blanche que l'orange des portiques. */
constexpr float LampKelvin = 4000;
}

/** Partage de quelques lumières entre beaucoup de places : les plus proches les ont. Une lumière ne change de place qu'éteinte. */
struct FDroneLampShare
{
	/** Autant de lumières allumées au plus, quelle que soit la carte : limite du budget d'image. */
	static constexpr int32 MaxLit = 8;
	/** Durée pour s'allumer ou s'éteindre tout à fait, supposée. */
	static constexpr float FadeSeconds = 0.3f;

	struct FSlot
	{
		/** Rang dans `Spots`, ou INDEX_NONE. */
		int32 Spot = INDEX_NONE;
		/** De 0, éteinte, à 1. */
		float Strength = 0;
	};
	TArray<FSlot, TInlineAllocator<MaxLit>> Slots;

	/** Une image de plus, vue de `Here`. La première allume tout de suite. */
	void Move(TConstArrayView<FVector> Spots, const FVector& Here, float Seconds);
};
