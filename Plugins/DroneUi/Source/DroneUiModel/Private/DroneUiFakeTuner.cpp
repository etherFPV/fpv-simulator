// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Faux Betaflight : répond aussitôt. Nombres inventés, mais refus avec les mêmes codes que `DS_TUNING_*`. */
#include "DroneUiFakeBackend.h"

using namespace DroneUiTune;

void FDroneUiFakeBackend::KeepTuner(bool bKeep, const FString& Drone, const FString& World)
{
	check(!bKeep || BenchDrone.IsEmpty());
	bTunerKept = bKeep;
	FakeTuner.Done = 0;
	TunedDrone = bKeep ? Drone : FString();
	TunedWorld = bKeep ? World : FString();
}

void FDroneUiFakeBackend::KeepBench(bool bKeep, const FString& Drone, const FString& World, const FString& Device)
{
	// Le même Betaflight : l'un doit être rendu avant l'autre.
	check(!bKeep || !bTunerKept);
	BenchDrone = bKeep ? Drone + TEXT("|") + World : FString();
}

FDroneUiTuning FDroneUiFakeBackend::TuningPreset(int32 Type, int32 Preset, const FDroneUiTuning& From) const
{
	FDroneUiTuning Out = From;
	Out[DroneUiTune::Type] = Type;
	for (int32 Axis = 0; Axis < 3; ++Axis)
	{
		const int32 Numbers[] = { 10 + 10 * Type, 45 + 20 * Preset, 0, 1998 };
		for (int32 i = 0; i < 4; ++i)
		{
			Out[Axes + 4 * Axis + i] = Numbers[i];
		}
	}
	return Out;
}

double FDroneUiFakeBackend::FullStick(const FDroneUiTuning& Tuning, int32 Axis) const
{
	return FMath::Min(10 * Tuning[Axes + 4 * Axis + 1], Tuning[Axes + 4 * Axis + 3]);
}

void FDroneUiFakeBackend::TuningBounds(int32 Type, FDroneUiTuning& OutLow, FDroneUiTuning& OutHigh) const
{
	for (int32 Axis = 0; Axis < 3; ++Axis)
	{
		const int32 Low[] = { 1, 0, 0, 200 }, High[] = { 200, Type == 3 ? 200 : 100, 100, 1998 };
		for (int32 i = 0; i < 4; ++i)
		{
			OutLow[Axes + 4 * Axis + i] = Low[i];
			OutHigh[Axes + 4 * Axis + i] = High[i];
		}
	}
	OutLow[AngleLimit] = 10;
	OutHigh[AngleLimit] = 80;
	OutHigh[AngleGain] = 200;
	OutLow[ThrottlePercent] = 25;
	OutHigh[ThrottlePercent] = 100;
}

void FDroneUiFakeBackend::ApplyTuning(const FDroneUiTuning& Wanted)
{
	FDroneUiTuner& T = FakeTuner;
	FDroneUiTuning Low, High;
	TuningBounds(Wanted[Type], Low, High);
	T.Problem = 0;
	for (int32 i = Axes; i <= ThrottlePercent; ++i)
	{
		if (i != ThrottleType && (Wanted[i] < Low[i] || Wanted[i] > High[i]))
		{
			T.Problem = 1;
			T.Name = i == AngleLimit ? TEXT("angle_limit") : TEXT("roll_srate");
			T.Value = Wanted[i];
			T.Min = Low[i];
			T.Max = High[i];
			return;
		}
	}
	T.Now = Wanted;
	++T.Done;
	T.Versions.Insert({ T.Versions.Num() ? T.Versions[0].Number + 1 : 1, 2, 1798459200 }, 0);
	T.Versions.SetNum(FMath::Min(T.Versions.Num(), 8));
}

void FDroneUiFakeBackend::TunerDo(EDroneUiTunerAction Action, int32 Value)
{
	TunerAsked = Action;
	TunerValue = Value;
	FakeTuner.Problem = 0;
	FakeTuner.bHasTuning = true;
	FakeTuner.Done += Action != EDroneUiTunerAction::Read;
	if (Action == EDroneUiTunerAction::Reset)
	{
		FakeTuner.Now = FDroneUiFakeBackend().FakeTuner.Now;
	}
}
