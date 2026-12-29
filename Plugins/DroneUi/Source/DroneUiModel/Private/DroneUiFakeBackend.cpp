// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiFakeBackend.h"

FDroneUiFakeBackend::FDroneUiFakeBackend()
{
	using enum EDroneUiEntry;
	FakeEntries = { Fly, Lessons, Workshop, Training, Settings, Problems, Quit };

	FakeControls.Devices.Add({ TEXT("0000:0001:radio"), TEXT("Radio de démonstration") });
	FakeControls.Sticks[0] = -35;

	FakeTuner.bHasTuning = true;
	FakeTuner.Now = TuningPreset(3, 1, {});
	FakeTuner.Now[DroneUiTune::AngleLimit] = 60;
	FakeTuner.Now[DroneUiTune::AngleGain] = 50;
	FakeTuner.Now[DroneUiTune::ThrottlePercent] = 100;
	FakeTuner.Now[DroneUiTune::AngleAux] = 2;
	FakeTuner.Now[DroneUiTune::AngleMin] = 1700;
	FakeTuner.Now[DroneUiTune::AngleMax] = 2100;
	// 28/12/2026, puis une date inconnue.
	FakeTuner.Versions = { { 2, 2, 1798459200 }, { 1, 0, 0 } };

	const TCHAR* const School[][4] = {
		{ TEXT("Leçon 1 : les commandes"), TEXT("Lesson 1: the controls"), TEXT("Découvre chaque commande, puis repose-toi doucement."), TEXT("Try each control, then land gently.") },
		{ TEXT("Leçon 2 : tenir une place"), TEXT("Lesson 2: holding a spot"), TEXT("Reste dans la bulle pendant dix secondes."), TEXT("Stay inside the bubble for ten seconds.") },
		{ TEXT("Leçon 3 : avancer et s'arrêter"), TEXT("Lesson 3: moving and stopping"), TEXT("Avance de 20 m, puis arrête-toi sur le point."), TEXT("Fly 20 m forward, then stop at the point.") },
		{ TEXT("Leçon 4 : tenir son altitude"), TEXT("Lesson 4: holding altitude"), TEXT("Vole tout droit sur 100 m en restant près de 3 m de haut."), TEXT("Fly straight for 100 m, staying close to 3 m high.") },
		{ TEXT("Leçon 5 : portiques larges"), TEXT("Lesson 5: wide gates"), TEXT("Passe cinq portiques de suite, sans frôler les bords."), TEXT("Fly through five gates in a row, clear of the edges.") },
	};
	for (const auto& [French, English, Goal, GoalEn] : School)
	{
		const FString Before = FakeLessons.Num() ? FakeLessons.Last().Id : FString();
		FDroneUiLesson& One = FakeLessons.AddDefaulted_GetRef();
		One.Id = FString::Printf(TEXT("etherfpv.demo/lecon-%d"), FakeLessons.Num());
		One.Name = French;
		One.NameEn = English;
		One.Goal = Goal;
		One.GoalEn = GoalEn;
		One.Requires = Before;
		One.Flight = FakeLessons.Num() < 4 ? EDroneUiFlight::Angle : EDroneUiFlight::Acro;
		One.Needed = 3;
		One.Last = 5;
	}

	FDroneUiMap& Ring = FakeMaps.AddDefaulted_GetRef();
	Ring.Id = TEXT("etherfpv.demo/anneau");
	Ring.bKnown = Ring.bValidated = true;
	Ring.Name = TEXT("Anneau, 10 portiques");
	Ring.Description = TEXT("Anneau de 10 portiques");
	Ring.Size = FVector2D(80, 60);
	Ring.Start = FVector2D(33, 10);
	Ring.Gates = { { 40, 10, 0.8 }, { 56.46, 13.82, 0.8 }, { 66.63, 23.82, 2.5 }, { 66.63, 36.18, 0.8 }, { 56.46, 46.18, 0.8 },
		{ 40, 50, 2.5 }, { 23.54, 46.18, 0.8 }, { 13.37, 36.18, 0.8 }, { 13.37, 23.82, 2.5 }, { 23.54, 13.82, 0.8 } };
	Ring.LapLength = 150;

	FDroneUiMap& Bando = FakeMaps.AddDefaulted_GetRef();
	Bando.Id = TEXT("etherfpv.demo/bando");
	Bando.bKnown = Bando.bValidated = true;
	Bando.Name = TEXT("Bando");
	Bando.Size = FVector2D(140, 100);
	Bando.Start = FVector2D(16, 48);
	Bando.Gates = { { 28, 48, 1.6 }, { 100, 48, 1.6 }, { 68, 78, 2.5 } };
	Bando.Building = FBox(FVector(50, 34, 0), FVector(86, 58, 14));

	FDroneUiDrone& Drone = FakeDrones.AddDefaulted_GetRef();
	Drone.Id = TEXT("etherfpv.demo/5-pouces");
	Drone.Name = TEXT("5 pouces 6S");
	Drone.Mass = 0.7;
	Drone.Cells = 6;
	Drone.Width = 0.31;

	for (const auto& [Id, French, English, Wind, Gust] : { TTuple<const TCHAR*, const TCHAR*, const TCHAR*, double, double>(TEXT("calme"), TEXT("Calme"), TEXT("Calm"), 0, 0), { TEXT("venteux"), TEXT("Venteux"), TEXT("Windy"), 6, 9 } })
	{
		FDroneUiWeather& Weather = FakeWeathers.AddDefaulted_GetRef();
		Weather.Id = FString(TEXT("etherfpv.demo/")) + Id;
		Weather.Name = French;
		Weather.NameEn = English;
		Weather.Wind = Wind;
		Weather.Gust = Gust;
	}
}

FDroneUiVerdict FDroneUiFakeBackend::Check(const FDroneUiChoice& Choice) const
{
	using EKind = FDroneUiVerdict::EKind;
	if (FakeDevice == EDroneUiDevice::None)
	{
		return { EKind::Refused, { TEXT("refus.appareil"), {} } };
	}
	if (!bCalibrated)
	{
		return { EKind::Refused, { TEXT("refus.etalonnage"), {} } };
	}
	if (FakeBetaflight != EDroneUiBetaflight::Ready)
	{
		return { EKind::Refused, { FakeBetaflight == EDroneUiBetaflight::Stopped ? TEXT("refus.betaflight") : TEXT("refus.reglage"), {} } };
	}
	const FDroneUiMap* Map = FakeMaps.FindByPredicate([&](const FDroneUiMap& M) { return M.Id == Choice.Map; });
	if (!Map || !FakeDrones.Num())
	{
		return { EKind::Refused, { TEXT("refus.liste"), {} } };
	}
	if (Choice.Mode != EDroneUiMode::Free && Choice.Mode != EDroneUiMode::Duel && !Map->Gates.Num())
	{
		return { EKind::Refused, { TEXT("refus.portiques"), {} } };
	}
	if (bTooHeavy)
	{
		return { EKind::Refused, { TEXT("refus.poids"), {} } };
	}
	const FDroneUiWeather* Weather = FakeWeathers.FindByPredicate([&](const FDroneUiWeather& W) { return W.Id == Choice.Weather; });
	const bool bWindy = Weather && !Weather->IsCalm();
	FDroneUiVerdict Out;
	if (Choice.Mode == EDroneUiMode::Free)
	{
		Out = { EKind::Free };
	}
	else if (Choice.Mode == EDroneUiMode::Versus)
	{
		Out = { EKind::Versus };
	}
	else if (Choice.Mode == EDroneUiMode::Duel)
	{
		return bWindy ? FDroneUiVerdict{ EKind::Refused, { TEXT("refus.duel.meteo"), {} } } : FDroneUiVerdict{ EKind::Duel };
	}
	else if (Choice.Damage != EDroneUiDamage::Off)
	{
		Out = { EKind::Unranked };
	}
	else if (bWindy)
	{
		Out = { EKind::Unranked, { TEXT("verdict.non_classe.meteo"), {} } };
	}
	else
	{
		Out = { EKind::Ranked, {}, FakeRecords, {}, Map == &FakeMaps[0] ? FakeBest : TArray<FDroneUiRecord>() };
		Out.bOtherMap = bFakeOtherMap;
	}
	Out.Walls = bWindy ? FakeWalls : FDroneUiVerdict::EWalls::Hidden;
	return Out;
}

void FDroneUiFakeBackend::StartFlight(const FDroneUiPrefs& Prefs, const FString& Look)
{
	Flown = Prefs.Choice;
	++Flights;
	Loading = 0;
}

void FDroneUiFakeBackend::StartLesson(const FDroneUiLesson& Lesson, const FDroneUiPrefs& Prefs)
{
	FlownLesson = Lesson.Id;
	FakeTry.Reset();
	if (bTries)
	{
		FakeTry = FDroneUiTryEnd{ false, TEXT("Le temps est fini : va vers le portique entouré et traverse-le."), TEXT("Time is up: go to the outlined gate and fly through it."), true, 3, 5, FDroneUiTries{ 1, 5, 12, false } };
	}
	++Flights;
	Loading = 0;
}

void FDroneUiFakeBackend::EndFlight()
{
	Loading.Reset();
	bFlying = bPaused = false;
}

TOptional<FDroneUiFlightEvent> FDroneUiFakeBackend::Poll()
{
	using EKind = FDroneUiFlightEvent::EKind;
	if (bFlying)
	{
		if (Crash)
		{
			EndFlight();
			return FDroneUiFlightEvent{ EKind::Ended, 1, *Crash };
		}
		if (Stuck)
		{
			return FDroneUiFlightEvent{ EKind::PauseAsked, -1, *Stuck };
		}
		const bool bAsked = bAskPause;
		bAskPause = false;
		return FDroneUiFlightEvent{ bAsked ? EKind::PauseAsked : EKind::Flying };
	}
	if (!Loading)
	{
		return {};
	}
	*Loading += 0.01;
	if (*Loading < 1)
	{
		return FDroneUiFlightEvent{ EKind::Loading, *Loading };
	}
	Loading.Reset();
	bFlying = bFlies;
	return bFlies ? FDroneUiFlightEvent{ EKind::Flying } : FDroneUiFlightEvent{ EKind::Ended, 1, { TEXT("demo.fin"), {} } };
}
