// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Réglages Betaflight et établi du vrai simulateur, et presse-papiers. */
#include "DroneSimBench.h"
#include "DroneSimTuner.h"
#include "DroneUiSimBackend.h"
#include "HAL/PlatformApplicationMisc.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiTuner, Log, All);

static_assert(sizeof(FDroneUiTuning) == sizeof(FDroneSimTuner::FNumbers) && (int32)EDroneUiTunerAction::Repair == (int32)FDroneSimTuner::EAction::Repair);

static_assert((int32)EDroneUiApp::Connected == (int32)FDroneSimBench::EApp::Connected && (int32)EDroneUiSaved::Restored == (int32)FDroneSimBench::ESaved::Restored);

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
	TunerNow.Reset();
	if (bKeep)
	{
		FString Error;
		TunerNow = Sim.OpenTuner(Drone, World, Error);
		// Ce texte peut porter un chemin de la machine : au journal seulement.
		UE_CLOG(!TunerNow, LogDroneUiTuner, Warning, TEXT("DRONEUI_BETAFLIGHT %s"), *Error);
	}
}

FDroneUiTuner FDroneUiSimBackend::Tuner() const
{
	FDroneUiTuner Out;
	const FDroneSimTuner::FView View = TunerNow ? TunerNow->Read() : FDroneSimTuner::FView{ .bFailed = true };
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
	if (TunerNow)
	{
		TunerNow->Apply(ToSim(Wanted));
	}
}

void FDroneUiSimBackend::TunerDo(EDroneUiTunerAction Action, int32 Value)
{
	if (TunerNow)
	{
		TunerNow->Do((FDroneSimTuner::EAction)Action, Value);
	}
}

void FDroneUiSimBackend::KeepBench(bool bKeep, const FString& Drone, const FString& World, const FString& Device)
{
	BenchNow.Reset();
	if (bKeep)
	{
		FString Error;
		FindApp();
		BenchNow = Sim.OpenBench(Drone, World, Device, Error);
		UE_CLOG(!BenchNow, LogDroneUiTuner, Warning, TEXT("DRONEUI_ETABLI %s"), *Error);
	}
}

FDroneUiBench FDroneUiSimBackend::Bench()
{
	const FDroneSimBench::FView View = BenchNow ? BenchNow->Read() : FDroneSimBench::FView{ .bFailed = true };
	FDroneUiBench Out{ .bFailed = View.bFailed, .bReady = View.bReady, .App = (EDroneUiApp)View.App, .News = View.News, .Last = (EDroneUiSaved)View.Last, .When = View.When, .bRepair = View.bRepair, .bSwitch = View.bSwitch, .bShut = View.bShut, .bOpenNetwork = View.bOpenNetwork, .bInstalled = !BetaflightApp.IsEmpty() };
	for (int32 i = 0; i < 4; ++i)
	{
		Out.Motors[i] = FMath::RoundToInt32(100 * View.Motors[i]);
	}
	return Out;
}

bool FDroneUiSimBackend::FindApp()
{
	BetaflightApp = FDroneSimBench::FindApp();
	return !BetaflightApp.IsEmpty();
}

bool FDroneUiSimBackend::OpenApp()
{
	return FDroneSimBench::OpenApp(BetaflightApp);
}

bool FDroneUiSimBackend::OpenSite(const FString& Address)
{
	FString Error;
	FPlatformProcess::LaunchURL(*Address, nullptr, &Error);
	const bool bOpened = Error.IsEmpty();
	UE_CLOG(!bOpened, LogDroneUiTuner, Warning, TEXT("DRONEUI_ETABLI navigateur : %s"), *Error);
	return bOpened;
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
