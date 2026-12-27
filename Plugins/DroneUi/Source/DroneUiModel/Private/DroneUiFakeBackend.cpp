// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiFakeBackend.h"

FDroneUiFakeBackend::FDroneUiFakeBackend()
{
	using enum EDroneUiEntry;
	FakeEntries = { Fly, Lessons, Workshop, Training, Settings, Quit };

	FDroneUiMap& Ring = FakeMaps.AddDefaulted_GetRef();
	Ring.Name = TEXT("Anneau, 10 portiques");
	Ring.Description = TEXT("Anneau de 10 portiques");
	Ring.Size = FVector2D(80, 60);
	Ring.Start = FVector2D(33, 10);
	Ring.Gates = { { 40, 10, 0.8 }, { 56.46, 13.82, 0.8 }, { 66.63, 23.82, 2.5 }, { 66.63, 36.18, 0.8 }, { 56.46, 46.18, 0.8 },
		{ 40, 50, 2.5 }, { 23.54, 46.18, 0.8 }, { 13.37, 36.18, 0.8 }, { 13.37, 23.82, 2.5 }, { 23.54, 13.82, 0.8 } };
	Ring.LapLength = 150;

	FDroneUiMap& Bando = FakeMaps.AddDefaulted_GetRef();
	Bando.Name = Bando.Description = TEXT("Bando");
	Bando.Size = FVector2D(140, 100);
	Bando.Start = FVector2D(16, 48);
	Bando.Gates = { { 28, 48, 1.6 }, { 100, 48, 1.6 }, { 68, 78, 2.5 } };
	Bando.Building = FBox(FVector(50, 34, 0), FVector(86, 58, 14));

	FakeDrones = { { TEXT("5 pouces 6S"), 0.7, 6, false } };
}

FDroneUiVerdict FDroneUiFakeBackend::Check(const FDroneUiChoice& Choice) const
{
	using EKind = FDroneUiVerdict::EKind;
	if (FakeDevice == EDroneUiDevice::None)
	{
		return { EKind::Refused, 0, { TEXT("refus.appareil"), {} } };
	}
	if (!bCalibrated)
	{
		return { EKind::Refused, 0, { TEXT("refus.etalonnage"), {} } };
	}
	if (FakeBetaflight != EDroneUiBetaflight::Ready)
	{
		return { EKind::Refused, 0, { FakeBetaflight == EDroneUiBetaflight::Stopped ? TEXT("refus.betaflight") : TEXT("refus.reglage"), {} } };
	}
	if (!FakeMaps.IsValidIndex(Choice[EDroneUiRow::Map]) || !FakeDrones.IsValidIndex(Choice[EDroneUiRow::Drone]))
	{
		return { EKind::Refused, 0, { TEXT("refus.liste"), {} } };
	}
	if (Choice.Mode() == EDroneUiMode::TimeTrial && !FakeMaps[Choice[EDroneUiRow::Map]].Gates.Num())
	{
		return { EKind::Refused, 0, { TEXT("refus.portiques"), {} } };
	}
	if (bTooHeavy)
	{
		return { EKind::Refused, 0, { TEXT("refus.poids"), {} } };
	}
	if (Choice.Mode() == EDroneUiMode::Free)
	{
		return { EKind::Free };
	}
	if (Choice.Damage() != EDroneUiDamage::Off)
	{
		return { EKind::Unranked };
	}
	return { EKind::Ranked, Choice[EDroneUiRow::Map] == 0 ? 24.318 : 0.0 };
}

void FDroneUiFakeBackend::StartFlight(const FDroneUiChoice&)
{
	++Flights;
	Loading = 0;
}

TOptional<FDroneUiFlightEvent> FDroneUiFakeBackend::Poll()
{
	if (!Loading)
	{
		return {};
	}
	*Loading += 0.01;
	if (*Loading < 1)
	{
		return FDroneUiFlightEvent{ false, *Loading };
	}
	Loading.Reset();
	return FDroneUiFlightEvent{ true, 1, { TEXT("demo.fin"), {} } };
}
