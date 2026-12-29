// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Commandes, image et son du vrai simulateur. */
#include "DroneSimControls.h"
#include "DroneSimBench.h"
#include "DroneSimTuner.h"
#include "DroneSimWorkshop.h"
#include "DroneUiDisplay.h"
#include "DroneUiPrefs.h"
#include "DroneUiSimBackend.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiControls, Log, All);

static_assert((int32)EDroneUiControl::Mode == (int32)FDroneSimControls::EAction::Mode && (int32)EDroneUiCalibration::Calibrated == (int32)FDroneSimControls::EState::Calibrated);

FDroneUiSimBackend::~FDroneUiSimBackend() = default;

void FDroneUiSimBackend::KeepControls(bool bKeep, const FString& Device)
{
	Reader.Reset();
	ReaderError.Reset();
	if (bKeep)
	{
		Reader = FDroneSimControls::Open(Sim.GetSettingsFolder(), Device, ReaderError);
		UE_CLOG(!Reader, LogDroneUiControls, Warning, TEXT("DRONEUI_COMMANDES %s"), *ReaderError);
	}
}

void FDroneUiSimBackend::ChooseDevice(const FString& Device)
{
	if (Reader)
	{
		Reader->Choose(Device);
	}
}

void FDroneUiSimBackend::Control(EDroneUiControl Action, int32 Value)
{
	if (Reader)
	{
		Reader->Do((FDroneSimControls::EAction)Action, Value);
	}
}

FDroneUiControls FDroneUiSimBackend::Controls() const
{
	FDroneUiControls Out;
	if (!Reader)
	{
		// La bibliothèque manque ou refuse : aucun appareil ne se lit.
		Out.Note = ReaderError.IsEmpty() ? 0 : 9;
		return Out;
	}
	const FDroneSimControls::FView View = Reader->Read();
	for (const FDroneSimControls::FDevice& One : View.Devices)
	{
		Out.Devices.Add({ One.Key, One.Name, One.bGamepad, (EDroneUiCalibration)One.State });
	}
	for (int32 i = 0; i < 4; ++i)
	{
		Out.Sticks[i] = 5 * FMath::RoundToInt32(View.Sticks[i] / 50.0);
		Out.bInverted[i] = View.bInverted[i];
		Out.Hands[i] = 5 * FMath::RoundToInt32(View.Hands[i] / 50.0);
	}
	for (int32 i = 0; i < 2; ++i)
	{
		Out.Buttons[i] = View.Buttons[i];
		Out.bHeld[i] = View.bHeld[i];
	}
	Out.Mode = View.Mode;
	Out.Used = View.Used;
	Out.bHasSticks = View.bHasSticks;
	Out.DeadZone = View.DeadZone;
	Out.bWizard = View.bWizard;
	Out.bOptional = View.bOptional;
	Out.Step = (EDroneUiStep)View.Step;
	Out.Gesture = View.Gesture;
	Out.Saves = View.Saves;
	Out.Note = View.Note;
	return Out;
}

FDroneUiWindow FDroneUiSimBackend::Window() const
{
	return DroneUiDisplay::Window();
}

TArray<FIntPoint> FDroneUiSimBackend::WindowSizes(bool bFullscreen) const
{
	return DroneUiDisplay::Sizes(bFullscreen);
}

void FDroneUiSimBackend::SetWindow(const FDroneUiWindow& Wanted)
{
	DroneUiDisplay::SetWindow(Wanted);
}

void FDroneUiSimBackend::RestoreWindow(const FDroneUiWindow& Saved)
{
	// Une taille donnée au lancement passe devant ; un écran qui n'a plus cette définition garde la sienne.
	int32 Asked = 0;
	const TCHAR* Line = FCommandLine::Get();
	const bool bAsked = FParse::Value(Line, TEXT("ResX="), Asked) || FParse::Param(Line, TEXT("windowed")) || FParse::Param(Line, TEXT("fullscreen"));
	if (!bAsked && Saved.IsChosen() && !(Saved == Window()) && (!Saved.bFullscreen || WindowSizes(true).Contains(Saved.Size)))
	{
		SetWindow(Saved);
	}
}

void FDroneUiSimBackend::ApplyOptions(const FDroneUiOptions& Options)
{
	DroneUiDisplay::Apply(Options);
}

FDronePilotOptions FDroneUiSimBackend::ForFlight(const FDroneUiPrefs& Prefs)
{
	const FDroneUiOptions& O = Prefs.Options;
	auto Volume = [&](EDroneUiOption One) { return O[EDroneUiOption::General] * O[One] / 10000.f; };
	FDronePilotOptions Out{ Prefs.Device, Volume(EDroneUiOption::Motors), Volume(EDroneUiOption::Wind) };
	if (O[EDroneUiOption::Fov] > 0)
	{
		Out.FieldOfView = double(O[EDroneUiOption::Fov]);
	}
	if (O[EDroneUiOption::Tilt] >= 0)
	{
		Out.CameraTilt = double(O[EDroneUiOption::Tilt]);
	}
	auto Has = [&](EDroneUiOption One) { return O[One] != 0; };
	Out.Osd.bShown = Has(EDroneUiOption::Osd);
	Out.Osd.bCurrent = Has(EDroneUiOption::OsdCurrent);
	Out.Osd.Speed = O[EDroneUiOption::OsdSpeed];
	Out.Osd.bLaps = Has(EDroneUiOption::OsdLaps);
	Out.Osd.bGate = Has(EDroneUiOption::OsdGate);
	Out.Osd.Size = O[EDroneUiOption::OsdSize] / 100.f;
	Out.Osd.bBack = Has(EDroneUiOption::OsdBack);
	Out.Osd.bDistinct = Has(EDroneUiOption::Colors);
	Out.Rain = O[EDroneUiOption::Rain];
	return Out;
}
