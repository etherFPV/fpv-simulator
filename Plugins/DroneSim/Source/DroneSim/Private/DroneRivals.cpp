// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRivals.h"

#include "Components/LineBatchComponent.h"
#include "DroneGhost.h"
#include "DroneRaceOsd.h"
#include "DroneSimConvert.h"
#include "DroneSimTexts.h"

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

/** « Ordinateur 2 ». */
static FString RivalName(int32 Seat, bool bEnglish)
{
	return DroneSim::Said(TEXT("course.ordinateur"), bEnglish, { { TEXT("place"), FString::FromInt(Seat) } });
}

FString DroneSim::SeatName(int32 Seat, uint32 Level, bool bEnglish)
{
	if (Seat == 0)
	{
		return Said(TEXT("course.toi"), bEnglish);
	}
	const TCHAR* Skill = Level == DS_LEVEL_BEGINNER ? TEXT("course.debutant") : Level == DS_LEVEL_MEDIUM ? TEXT("course.moyen") : TEXT("course.bon");
	return Said(TEXT("course.nom"), bEnglish, { { TEXT("nom"), RivalName(Seat, bEnglish) }, { TEXT("niveau"), Said(Skill, bEnglish) } });
}

FString DroneSim::RaceNews(const DsEvent& Event, bool bEnglish)
{
	auto Key = [&]() -> const TCHAR*
	{
		switch (Event.object)
		{
		case DS_RACE_SIGNAL:
			return TEXT("course.partez");
		case DS_RACE_TOO_EARLY:
			return TEXT("course.trop_tot");
		case DS_RACE_FALSE_START:
			return TEXT("course.faux_depart");
		case DS_RACE_PENALTY:
			return TEXT("course.penalite");
		case DS_RACE_OUT:
			return Event.data[0] == DS_OUT_CRASHED ? TEXT("course.choc") : Event.data[0] == DS_OUT_NOT_READY ? TEXT("course.absent") : TEXT("course.abandon");
		case DS_RACE_LATE:
			return Event.seat == 0 ? TEXT("course.machine") : TEXT("course.machine_adversaire");
		case DS_RACE_FINISHED:
			return Event.seat == 0 ? TEXT("course.arrivee") : TEXT("course.arrivee_adversaire");
		case DS_RACE_OVER_NEWS:
			return TEXT("course.finie");
		default:
			return nullptr;
		}
	};
	const TCHAR* Known = Key();
	return Known ? Said(Known, bEnglish, { { TEXT("nom"), RivalName(Event.seat, bEnglish) } }) : FString();
}

FString DroneSim::SeatLine(const DsRace& Race, int32 Seat, bool bEnglish)
{
	const DsRaceSeat& S = Race.seats[Seat];
	FString Line = FString::Printf(TEXT("%u  %s  "), S.rank, *SeatName(Seat, S.level, bEnglish));
	if (S.state == DS_SEAT_OUT)
	{
		Line += Said(TEXT("course.ligne_abandon"), bEnglish);
	}
	else if (S.state == DS_SEAT_FINISHED)
	{
		Line += LapText(S.time_ns);
	}
	else if (Race.phase == DS_RACE_OVER)
	{
		Line += Said(TEXT("course.ligne_pas_arrive"), bEnglish);
	}
	else
	{
		Line += Said(TEXT("course.ligne_tour"), bEnglish, { { TEXT("tour"), FString::FromInt(FMath::Min(S.laps + 1, Race.laps)) }, { TEXT("tours"), FString::FromInt(Race.laps) } });
		if (S.has_gap)
		{
			Line += TEXT("  ") + DeltaText(S.gap_ns);
		}
	}
	return S.late ? Said(TEXT("course.ligne_faussee"), bEnglish, { { TEXT("ligne"), Line } }) : Line;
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
