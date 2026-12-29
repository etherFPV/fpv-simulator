// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Réglages Betaflight du vrai simulateur, et presse-papiers. */
#include "DroneSimTuner.h"
#include "DroneUiSimBackend.h"
#include "HAL/PlatformApplicationMisc.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiTuner, Log, All);

static_assert(sizeof(FDroneUiTuning) == sizeof(FDroneSimTuner::FNumbers) && (int32)EDroneUiTunerAction::Repair == (int32)FDroneSimTuner::EAction::Repair);

static const FDroneSimTuner::FNumbers& ToSim(const FDroneUiTuning& In)
{
	return In;
}

static FDroneUiTuning FromSim(const FDroneSimTuner::FNumbers& In)
{
	FDroneUiTuning Out;
	static_cast<FDroneSimTuner::FNumbers&>(Out) = In;
	return Out;
}

void FDroneUiSimBackend::KeepTuner(bool bKeep, const FString& Drone, const FString& World)
{
	Bench.Reset();
	if (bKeep)
	{
		FString Error;
		Bench = Sim.OpenTuner(Drone, World, Error);
		// Ce texte peut porter un chemin de la machine : au journal seulement.
		UE_CLOG(!Bench, LogDroneUiTuner, Warning, TEXT("DRONEUI_BETAFLIGHT %s"), *Error);
	}
}

FDroneUiTuner FDroneUiSimBackend::Tuner() const
{
	FDroneUiTuner Out;
	const FDroneSimTuner::FView View = Bench ? Bench->Read() : FDroneSimTuner::FView{ .bFailed = true };
	if (View.bFailed)
	{
		// DS_TUNING_FILES ou DS_TUNING_MISSING
		Out.Problem = Sim.HasBetaflight() ? 13 : 14;
		return Out;
	}
	Out.bBusy = View.bBusy;
	Out.bHasTuning = View.bHasTuning;
	Out.Now = FromSim(View.Now);
	Out.Problem = View.Problem;
	Out.Value = View.Value;
	Out.Min = View.Min;
	Out.Max = View.Max;
	Out.Name = View.Name;
	Out.Done = View.Done;
	Out.bOpenNetwork = View.bOpenNetwork;
	for (const FDroneSimTuner::FVersion& One : View.Versions)
	{
		Out.Versions.Add({ One.Number, One.Reason, One.Unix });
	}
	return Out;
}

void FDroneUiSimBackend::ApplyTuning(const FDroneUiTuning& Wanted)
{
	if (Bench)
	{
		Bench->Apply(ToSim(Wanted));
	}
}

void FDroneUiSimBackend::TunerDo(EDroneUiTunerAction Action, int32 Value)
{
	if (Bench)
	{
		Bench->Do((FDroneSimTuner::EAction)Action, Value);
	}
}

FDroneUiTuning FDroneUiSimBackend::TuningPreset(int32 Type, int32 Preset, const FDroneUiTuning& From) const
{
	return FromSim(FDroneSimTuner::Preset(Type, Preset, ToSim(From)));
}

double FDroneUiSimBackend::FullStick(const FDroneUiTuning& Tuning, int32 Axis) const
{
	return FDroneSimTuner::FullStick(ToSim(Tuning), Axis);
}

void FDroneUiSimBackend::TuningBounds(int32 Type, FDroneUiTuning& OutLow, FDroneUiTuning& OutHigh) const
{
	FDroneSimTuner::FNumbers Low, High;
	FDroneSimTuner::Bounds(Type, Low, High);
	OutLow = FromSim(Low);
	OutHigh = FromSim(High);
}

void FDroneUiSimBackend::Copy(const FString& Text)
{
	FPlatformApplicationMisc::ClipboardCopy(*Text);
}
