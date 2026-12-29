// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLamps.h"

void FDroneLampShare::Move(TConstArrayView<FVector> Spots, const FVector& Here, float Seconds)
{
	// Une place déjà éclairée compte pour un dixième plus proche : pas d'aller-retour entre deux lampes à égale distance.
	constexpr double Kept = 0.9 * 0.9;
	struct FNear
	{
		double Far;
		int32 Spot;
	};
	TArray<FNear, TInlineAllocator<MaxLit + 1>> Wanted;
	for (int32 i = 0; i < Spots.Num() && Slots.Num(); ++i)
	{
		const bool bHeld = Slots.ContainsByPredicate([i](const FSlot& Slot) { return Slot.Spot == i; });
		const double Far = FVector::DistSquared(Spots[i], Here) * (bHeld ? Kept : 1);
		if (Wanted.Num() == Slots.Num() && Far >= Wanted.Last().Far)
		{
			continue;
		}
		int32 At = Wanted.Num();
		while (At > 0 && Wanted[At - 1].Far > Far)
		{
			--At;
		}
		Wanted.Insert({ Far, i }, At);
		Wanted.SetNum(FMath::Min(Wanted.Num(), Slots.Num()));
	}
	const bool bFirst = !Slots.ContainsByPredicate([](const FSlot& Slot) { return Slot.Spot != INDEX_NONE; });
	const float Step = bFirst ? 1 : Seconds / FadeSeconds;
	// D'abord celles qui restent ou s'en vont ; ce qui n'est pas retiré de la liste attend une lumière libre.
	for (FSlot& Slot : Slots)
	{
		if (Slot.Spot == INDEX_NONE)
		{
			continue;
		}
		const bool bStays = Wanted.RemoveAll([&Slot](const FNear& One) { return One.Spot == Slot.Spot; }) > 0;
		Slot.Strength = FMath::Clamp(Slot.Strength + (bStays ? Step : -Step), 0.f, 1.f);
		if (!bStays && Slot.Strength == 0)
		{
			Slot.Spot = INDEX_NONE;
		}
	}
	int32 Next = 0;
	for (FSlot& Slot : Slots)
	{
		if (Slot.Spot == INDEX_NONE && Next < Wanted.Num())
		{
			Slot = { Wanted[Next++].Spot, FMath::Min(Step, 1.f) };
		}
	}
}
