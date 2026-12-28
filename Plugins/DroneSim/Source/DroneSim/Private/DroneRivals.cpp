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

FString DroneSim::SeatName(int32 Seat, uint32 Level, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	if (Seat == 0)
	{
		return Said(TEXT("Toi"), TEXT("You"));
	}
	return RivalName(Level, bEnglish).Replace(TEXT(","), *FString::Printf(TEXT(" %d,"), Seat));
}

FString DroneSim::RivalName(uint32 Level, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	const TCHAR* Name = Level == DS_LEVEL_BEGINNER ? Said(TEXT("débutant"), TEXT("beginner")) : Level == DS_LEVEL_MEDIUM ? Said(TEXT("moyen"), TEXT("medium")) : Said(TEXT("bon"), TEXT("good"));
	return FString::Printf(TEXT("%s, %s"), Said(TEXT("Ordinateur"), TEXT("Computer")), Name);
}

FString DroneSim::RaceNews(const DsEvent& Event, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return FString(bEnglish ? En : Fr); };
	const FString Rival = Said(TEXT("Ordinateur "), TEXT("Computer ")) + FString::FromInt(Event.seat);
	switch (Event.object)
	{
	case DS_RACE_SIGNAL:
		return Said(TEXT("Partez !"), TEXT("Go!"));
	case DS_RACE_TOO_EARLY:
		return Said(TEXT("Attends le départ"), TEXT("Wait for the start"));
	case DS_RACE_FALSE_START:
		return Said(TEXT("Faux départ : on recommence. Au second, dernière place"), TEXT("False start: we start again. A second one means last place"));
	case DS_RACE_PENALTY:
		return Said(TEXT("Second faux départ : tu seras dernier"), TEXT("Second false start: you will be last"));
	case DS_RACE_OUT:
		return Rival
			+ (Event.data[0] == DS_OUT_CRASHED		  ? Said(TEXT(" : abandon après un choc"), TEXT(": out after a crash"))
					: Event.data[0] == DS_OUT_NOT_READY ? Said(TEXT(" : absent au départ"), TEXT(": missing at the start"))
														: Said(TEXT(" : abandon"), TEXT(": out")));
	case DS_RACE_LATE:
		return Event.seat == 0 ? Said(TEXT("La machine ne suit pas : ton temps est faussé"), TEXT("This computer is too slow: your time is wrong"))
							   : Rival + Said(TEXT(" ralenti par la machine : course faussée"), TEXT(" slowed down by this machine: unfair race"));
	case DS_RACE_FINISHED:
		return Event.seat == 0 ? Said(TEXT("Arrivée !"), TEXT("Finished!")) : Rival + Said(TEXT(" : arrivé"), TEXT(": finished"));
	case DS_RACE_OVER_NEWS:
		return Said(TEXT("Course finie"), TEXT("Race over"));
	default:
		return FString();
	}
}

FString DroneSim::RaceRefusal(int32 Code, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return FString(bEnglish ? En : Fr); };
	switch (Code)
	{
	case DS_ERROR_RACE_WIND:
		return Said(TEXT("Trop de vent pour l'ordinateur : choisis un temps plus calme"), TEXT("Too windy for the computer: choose calmer weather"));
	case DS_ERROR_RACE_CONTENT:
		return Said(TEXT("L'ordinateur ne connaît pas cette carte avec ce drone"), TEXT("The computer does not know this map with this drone"));
	case DS_ERROR_RACE_WEATHER:
		return Said(TEXT("L'ordinateur ne connaît pas cette météo"), TEXT("The computer does not know this weather"));
	case DS_ERROR_RACE_PROGRAM:
		return Said(TEXT("Le programme des adversaires ne démarre pas : réinstalle le jeu"), TEXT("The opponents' program does not start: reinstall the game"));
	default:
		return FString();
	}
}

FString DroneSim::SeatLine(const DsRace& Race, int32 Seat, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	const DsRaceSeat& S = Race.seats[Seat];
	FString Line = FString::Printf(TEXT("%u  %s  "), S.rank, *SeatName(Seat, S.level, bEnglish));
	if (S.state == DS_SEAT_OUT)
	{
		Line += Said(TEXT("abandon"), TEXT("out"));
	}
	else if (S.state == DS_SEAT_FINISHED)
	{
		Line += LapText(S.time_ns);
	}
	else if (Race.phase == DS_RACE_OVER)
	{
		Line += Said(TEXT("pas arrivé"), TEXT("not finished"));
	}
	else
	{
		Line += FString::Printf(TEXT("%s %u/%u"), Said(TEXT("tour"), TEXT("lap")), FMath::Min(S.laps + 1, Race.laps), Race.laps);
		if (S.has_gap)
		{
			Line += TEXT("  ") + DeltaText(S.gap_ns);
		}
	}
	return S.late ? Line + Said(TEXT("  temps faussé"), TEXT("  wrong time")) : Line;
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

void ADroneRivals::Add(TArray<FBatchedLine>& Out, int32 Seat, const FTransform& Place, double DiameterCm, const FVector& Eye, double CmPerPixel) const
{
	/** Plus épais que le fantôme : un adversaire est un vrai drone [supposé]. */
	constexpr double Thicker = 2.5;
	const TArray<FVector> Ends = DroneSim::GhostLines(DiameterCm);
	const double Distance = FVector::Dist(Eye, Place.GetLocation());
	const FLinearColor Shade = FLinearColor(DroneSim::RivalColor(Seat)).CopyWithNewOpacity(DroneSim::RivalOpacity(Distance));
	const float Width = Thicker * DroneSim::GhostLineWidth(Distance, CmPerPixel);
	for (int32 i = 0; i < Ends.Num(); i += 2)
	{
		// Durée nulle : reste jusqu'à l'image suivante. Caché par les murs, comme un vrai drone.
		Out.Emplace(Place.TransformPosition(Ends[i]), Place.TransformPosition(Ends[i + 1]), Shade, 0.f, Width, SDPG_World);
	}
}

void ADroneRivals::Follow(const DsRace& Race, double DiameterCm, const FVector& Eye, double CmPerPixel)
{
	Lines->Flush();
	TArray<FBatchedLine> Drawn;
	for (uint32 Seat = 1; Seat < FMath::Min<uint32>(Race.seat_count, DS_MAX_RACE_SEATS); ++Seat)
	{
		if (const DsRaceSeat& S = Race.seats[Seat]; S.shown)
		{
			Add(Drawn, Seat, FTransform(DroneSim::ToUnreal(S.attitude_wxyz), DroneSim::ToUnreal(S.position_m)), DiameterCm, Eye, CmPerPixel);
		}
	}
	Lines->DrawLines(Drawn);
}

void ADroneRivals::Follow(const DsDuel& Duel, bool bGiven, bool bTaken, double DiameterCm, const FVector& Eye, double CmPerPixel)
{
	Lines->Flush();
	const DsDuelSeat& Rival = Duel.seats[1];
	if (!Rival.shown)
	{
		return;
	}
	const FVector There = DroneSim::ToUnreal(Rival.position_m);
	TArray<FBatchedLine> Drawn;
	Add(Drawn, 1, FTransform(DroneSim::ToUnreal(Rival.attitude_wxyz), There), DiameterCm, Eye, CmPerPixel);
	// Sous la caméra : vu d'elle, un trait qui part de l'œil ne serait qu'un point.
	const FVector Here = Eye - FVector(0, 0, 0.5 * DiameterCm);
	// Par morceaux, de plus en plus larges avec la distance : d'un seul trait, il couvrirait le bas de l'écran.
	constexpr int32 Parts = 16;
	const double Ratio = FMath::Max(1.01, FVector::Dist(Eye, There) / FVector::Dist(Eye, Here));
	auto At = [&](int32 i) { return FMath::Lerp(Here, There, (FMath::Pow(Ratio, double(i) / Parts) - 1) / (Ratio - 1)); };
	for (int32 i = 0; (bGiven || bTaken) && i < Parts; ++i)
	{
		const FVector From = At(i), To = At(i + 1);
		const float Width = 4 * DroneSim::GhostPixels * CmPerPixel * FVector::Dist(Eye, From);
		Drawn.Emplace(From, To, bGiven ? FLinearColor::Green : FLinearColor::Red, 0.f, Width, SDPG_World);
	}
	Lines->DrawLines(Drawn);
}
