// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRivals.h"

#include "Components/PrimitiveComponent.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimVersusTest, "DroneSim.Adversaires",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le classement dit qui est qui, et ne cache ni abandon ni machine trop lente ; rien ne peut toucher un adversaire. */
bool FDroneSimVersusTest::RunTest(const FString&)
{
	DsRace Race = {};
	Race.laps = 3;
	Race.seat_count = 4;
	const uint32 Ranks[] = { 3, 1, 4, 2 };
	for (int32 i = 0; i < 4; ++i)
	{
		Race.seats[i].rank = Ranks[i];
	}
	Race.seats[0].laps = 1;
	Race.seats[1].state = DS_SEAT_FINISHED;
	Race.seats[1].time_ns = 64250000000;
	Race.seats[1].level = DS_LEVEL_GOOD;
	Race.seats[1].late = 1;
	Race.seats[2].state = DS_SEAT_OUT;
	Race.seats[3].laps = 2;
	Race.seats[3].level = DS_LEVEL_MEDIUM;
	Race.seats[3].has_gap = 1;
	Race.seats[3].gap_ns = -1500000000;
	TestTrue(TEXT("ordre"), DroneSim::SeatOrder(Race) == TArray<int32>{ 1, 3, 0, 2 });
	TestEqual(TEXT("joueur"), DroneSim::SeatLine(Race, 0, false), FString(TEXT("3  Toi  tour 2/3")));
	TestEqual(TEXT("arrivé, machine lente"), DroneSim::SeatLine(Race, 1, false), FString(TEXT("1  Ordinateur 1, bon  1:04.250  temps faussé")));
	TestEqual(TEXT("abandon"), DroneSim::SeatLine(Race, 2, false), FString(TEXT("4  Ordinateur 2, débutant  abandon")));
	TestEqual(TEXT("devant le joueur"), DroneSim::SeatLine(Race, 3, false), FString(TEXT("2  Ordinateur 3, moyen  tour 3/3  -1.500")));
	Race.phase = DS_RACE_OVER;
	TestEqual(TEXT("fin de course avant son arrivée"), DroneSim::SeatLine(Race, 0, false), FString(TEXT("3  Toi  pas arrivé")));

	TestEqual(TEXT("en anglais"), DroneSim::SeatLine(Race, 0, true), FString(TEXT("3  You  not finished")));
	// Chaque nouvelle et chaque refus se dit dans les deux langues, sans texte commun.
	DsEvent News = {};
	News.seat = 2;
	for (uint64 What = DS_RACE_SIGNAL; What <= DS_RACE_OVER_NEWS; ++What)
	{
		News.object = What;
		const FString Fr = DroneSim::RaceNews(News, false), En = DroneSim::RaceNews(News, true);
		TestTrue(FString::Printf(TEXT("nouvelle %llu"), What), !Fr.IsEmpty() && !En.IsEmpty() && Fr != En);
	}
	News.object = DS_RACE_OUT;
	News.data[0] = DS_OUT_CRASHED;
	TestEqual(TEXT("choc"), DroneSim::RaceNews(News, false), FString(TEXT("Ordinateur 2 : abandon après un choc")));
	for (int32 Code = DS_ERROR_RACE_WIND; Code <= DS_ERROR_RACE_PROGRAM; ++Code)
	{
		const FString Fr = DroneSim::RaceRefusal(Code, false), En = DroneSim::RaceRefusal(Code, true);
		TestTrue(FString::Printf(TEXT("refus %d"), Code), !Fr.IsEmpty() && !En.IsEmpty() && Fr != En);
	}
	TestTrue(TEXT("autre erreur : son propre texte"), DroneSim::RaceRefusal(DS_ERROR_FAILED, true).IsEmpty());

	TestTrue(TEXT("transparent à moins de 3 m seulement"), DroneSim::RivalOpacity(299) < 0.5f && DroneSim::RivalOpacity(301) == 1.f);
	FBox Box(ForceInit);
	for (const DroneSim::FRivalPart& Part : DroneSim::RivalParts(35))
	{
		TestTrue(TEXT("jamais hors du diamètre"), FMath::Max(Part.From.Size2D(), Part.To.Size2D()) <= 17.5 + 1e-6);
		Box += Part.From;
		Box += Part.To;
	}
	TestTrue(TEXT("aussi grand que le vrai, et épais vu de côté"), Box.GetSize().X > 28 && Box.GetSize().Y > 28 && Box.GetSize().Z > 3);
	for (const bool bGamepad : { false, true })
	{
		const FString Fr = DroneSim::NextStep(bGamepad, false), En = DroneSim::NextStep(bGamepad, true);
		TestTrue(TEXT("fin : le bon bouton, revanche et quitter"), Fr.Contains(bGamepad ? TEXT("Options") : TEXT("Échap")) && Fr.Contains(TEXT("Revanche")) && Fr.Contains(TEXT("Quitter")) && En.Contains(TEXT("Rematch")) && En.Contains(TEXT("Leave")));
	}
	const ADroneRivals* Rivals = GetDefault<ADroneRivals>();
	const UPrimitiveComponent* Lines = Cast<UPrimitiveComponent>(Rivals->GetRootComponent());
	TestTrue(TEXT("ni choc, ni ombre"), Lines && Lines->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Lines->CastShadow);
	TestEqual(TEXT("aucun son"), Rivals->GetComponents().Num(), 1);
	return true;
}

#endif
