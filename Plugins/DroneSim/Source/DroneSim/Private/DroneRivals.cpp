// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRivals.h"

#include "Components/LineBatchComponent.h"
#include "DroneGhost.h"
#include "DroneRaceOsd.h"
#include "DroneSimConvert.h"

float DroneSim::RivalOpacity(double DistanceCm)
{
	return DistanceCm < 300 ? 0.35f : 1.f;
}

FColor DroneSim::RivalColor(int32 Seat)
{
	// Loin du cyan des portiques et du rose du fantôme. Le numéro écrit suffit sans les couleurs.
	static const FColor Colors[] = { FColor(255, 140, 0), FColor(255, 235, 59), FColor(178, 102, 255) };
	return Seat > 0 ? Colors[(Seat - 1) % UE_ARRAY_COUNT(Colors)] : FColor::White;
}

FString DroneSim::SeatName(int32 Seat, uint32 Level)
{
	if (Seat == 0)
	{
		return TEXT("Toi");
	}
	const TCHAR* Name = Level == DS_LEVEL_BEGINNER ? TEXT("débutant") : Level == DS_LEVEL_MEDIUM ? TEXT("moyen") : TEXT("bon");
	return FString::Printf(TEXT("Ordinateur %d, %s"), Seat, Name);
}

FString DroneSim::SeatLine(const DsRace& Race, int32 Seat)
{
	const DsRaceSeat& S = Race.seats[Seat];
	FString Line = FString::Printf(TEXT("%u  %s  "), S.rank, *SeatName(Seat, S.level));
	if (S.state == DS_SEAT_OUT)
	{
		Line += TEXT("abandon");
	}
	else if (S.state == DS_SEAT_FINISHED)
	{
		Line += LapText(S.time_ns);
	}
	else if (Race.phase == DS_RACE_OVER)
	{
		Line += TEXT("pas arrivé");
	}
	else
	{
		Line += FString::Printf(TEXT("tour %u/%u"), FMath::Min(S.laps + 1, Race.laps), Race.laps);
		if (S.has_gap)
		{
			Line += TEXT("  ") + DeltaText(S.gap_ns);
		}
	}
	return S.late ? Line + TEXT("  temps faussé") : Line;
}

TArray<int32> DroneSim::SeatOrder(const DsRace& Race)
{
	TArray<int32> Order;
	for (uint32 i = 0; i < FMath::Min<uint32>(Race.seat_count, DS_MAX_RACE_SEATS); ++i)
	{
		Order.Add(i);
	}
	// Stable : à rang égal, le joueur d'abord.
	Order.StableSort([&](int32 A, int32 B) { return Race.seats[A].rank < Race.seats[B].rank; });
	return Order;
}

ADroneRivals::ADroneRivals()
{
	// Ce composant n'a ni collision ni ombre.
	RootComponent = Lines = CreateDefaultSubobject<ULineBatchComponent>(TEXT("Traits"));
	Lines->SetCastShadow(false);
}

void ADroneRivals::Follow(const DsRace& Race, double DiameterCm, const FVector& Eye, double CmPerPixel)
{
	/** Plus épais que le fantôme : un adversaire est un vrai drone [supposé]. */
	constexpr double Thicker = 2.5;
	Lines->Flush();
	const TArray<FVector> Ends = DroneSim::GhostLines(DiameterCm);
	TArray<FBatchedLine> Drawn;
	for (uint32 Seat = 1; Seat < FMath::Min<uint32>(Race.seat_count, DS_MAX_RACE_SEATS); ++Seat)
	{
		const DsRaceSeat& S = Race.seats[Seat];
		if (!S.shown)
		{
			continue;
		}
		const FTransform Place(DroneSim::ToUnreal(S.attitude_wxyz), DroneSim::ToUnreal(S.position_m));
		const double Distance = FVector::Dist(Eye, Place.GetLocation());
		const FLinearColor Shade = FLinearColor(DroneSim::RivalColor(Seat)).CopyWithNewOpacity(DroneSim::RivalOpacity(Distance));
		const float Width = Thicker * DroneSim::GhostLineWidth(Distance, CmPerPixel);
		for (int32 i = 0; i < Ends.Num(); i += 2)
		{
			// Durée nulle : reste jusqu'à l'image suivante. Caché par les murs, comme un vrai drone.
			Drawn.Emplace(Place.TransformPosition(Ends[i]), Place.TransformPosition(Ends[i + 1]), Shade, 0.f, Width, SDPG_World);
		}
	}
	Lines->DrawLines(Drawn);
}
