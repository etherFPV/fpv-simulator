// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneDuel.h"

#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimDuelTest, "DroneSim.Duel",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le viseur suit le simulateur, un tir manqué ne montre rien d'une touche, et tout se dit dans les deux langues. */
bool FDroneSimDuelTest::RunTest(const FString&)
{
	DsDuel Duel = {};
	Duel.level = DS_LEVEL_MEDIUM;
	DsDuelSeat& Me = Duel.seats[0];
	TestTrue(TEXT("prêt"), DroneSim::AimOf(Duel) == EDroneAim::Ready);
	Me.gauge = 0.9;
	TestTrue(TEXT("cible tenue"), DroneSim::AimOf(Duel) == EDroneAim::Filling);
	// Elle sort juste avant la touche : le viseur redevient prêt, sans passer par la recharge.
	Me.gauge = 0;
	TestTrue(TEXT("tir manqué"), DroneSim::AimOf(Duel) == EDroneAim::Ready);
	Me.reload = 1;
	TestTrue(TEXT("après une touche"), DroneSim::AimOf(Duel) == EDroneAim::Reloading);
	Me.is_protected = 1;
	TestTrue(TEXT("protégé"), DroneSim::AimOf(Duel) == EDroneAim::Off);

	Me.score = Me.points = 2;
	Duel.seats[1].score = Duel.seats[1].points = 1;
	TestEqual(TEXT("points"), DroneSim::DuelScore(Duel, false), FString(TEXT("Toi 2 - 1 Ordinateur, moyen")));
	Duel.seats[1].idle_points = 2;
	Duel.seats[1].points = 3;
	TestEqual(TEXT("points d'inactivité, à part des touches"), DroneSim::DuelScore(Duel, false), FString(TEXT("Toi 2 - 3 (inactivité 2) Ordinateur, moyen")));
	TestEqual(TEXT("temps plein"), DroneSim::DuelClock(180000000000), FString(TEXT("3:00")));
	TestEqual(TEXT("dernière seconde"), DroneSim::DuelClock(1), FString(TEXT("0:01")));
	TestEqual(TEXT("fini"), DroneSim::DuelClock(0), FString(TEXT("0:00")));

	Me.is_protected = 0;
	TestTrue(TEXT("en jeu"), DroneSim::DuelReturn(Duel, false).IsEmpty());
	Me.idle_ns = 4100000000;
	TestEqual(TEXT("posé : prévenu"), DroneSim::DuelReturn(Duel, false), FString(TEXT("Décolle : un point perdu dans 0:05")));
	Me.fallen = 1;
	TestTrue(TEXT("tombé et posé : le geste et le délai"), DroneSim::DuelReturn(Duel, false).Contains(TEXT("interrupteur")) && DroneSim::DuelReturn(Duel, false).EndsWith(TEXT("dans 0:05")));
	Me.idle_ns = 0;
	TestTrue(TEXT("tombé : le geste est dit"), DroneSim::DuelReturn(Duel, false).Contains(TEXT("interrupteur")));
	Me.fallen = 0;
	Me.is_protected = 1;
	Me.respawn_ns = 2500000000;
	TestTrue(TEXT("attente"), DroneSim::DuelReturn(Duel, true).EndsWith(TEXT("0:03")));

	DsEvent News = {};
	TSet<FString> All;
	auto Both = [&](const FString& Fr, const FString& En)
	{
		TestTrue(Fr, !Fr.IsEmpty() && !En.IsEmpty() && Fr != En);
		All.Add(Fr);
	};
	for (uint32 Seat = 0; Seat < 2; ++Seat)
	{
		for (const uint64 What : { DS_DUEL_HIT, DS_DUEL_RESPAWN, DS_DUEL_REPAIRED, DS_DUEL_IDLE })
		{
			News.seat = Seat;
			News.object = What;
			Both(DroneSim::DuelNews(News, false), DroneSim::DuelNews(News, true));
		}
	}
	News.object = DS_DUEL_REFUSED;
	for (int32 Why = DS_REFUSED_RIVAL; Why <= DS_REFUSED_PLAYER; ++Why)
	{
		News.data[0] = Why;
		Both(DroneSim::DuelNews(News, false), DroneSim::DuelNews(News, true));
	}
	for (uint32 Result = DS_RESULT_WON; Result <= DS_RESULT_REFUSED; ++Result)
	{
		Both(DroneSim::DuelResult(Result, false), DroneSim::DuelResult(Result, true));
	}
	TestEqual(TEXT("aucune phrase en double : donnée et subie ne se confondent pas"), All.Num(), 8 + 4 + 5);
	TestTrue(TEXT("aucun titre pendant le duel"), DroneSim::DuelResult(DS_RESULT_NONE, false).IsEmpty());

	const FVector Taken[] = { { 0.45, 0.57, 0.05 }, { 0.57, 0.63, 0.2 } };
	TestEqual(TEXT("étiquette libre : à sa place"), DroneSim::ClearLabel(FVector2D(0.5, 0.4), Taken), 0.4, 1e-9);
	TestEqual(TEXT("sous le viseur, puis sous la phrase"), DroneSim::ClearLabel(FVector2D(0.5, 0.5), Taken), 0.63, 1e-9);
	TestEqual(TEXT("loin sur le côté : à sa place"), DroneSim::ClearLabel(FVector2D(0.8, 0.5), Taken), 0.5, 1e-9);

	const FVector2D Middle(100, 100);
	TestTrue(TEXT("devant : en haut"), DroneSim::OnCircle(Middle, 10, 0).Equals(FVector2D(100, 90), 1e-6));
	TestTrue(TEXT("de la droite : à droite"), DroneSim::OnCircle(Middle, 10, UE_HALF_PI).Equals(FVector2D(110, 100), 1e-6));
	return true;
}

#endif
