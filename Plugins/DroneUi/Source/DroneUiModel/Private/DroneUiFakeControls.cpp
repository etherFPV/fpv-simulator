// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Faux appareils : même suite d'étapes que l'étalonnage guidé de `drone-radio`, sans aucun geste à faire. */
#include "DroneUiFakeBackend.h"

void FDroneUiFakeBackend::KeepControls(bool bKeep, const FString& Device)
{
	bControlsKept = bKeep;
	if (bKeep)
	{
		ChooseDevice(Device);
	}
}

void FDroneUiFakeBackend::ChooseDevice(const FString& Device)
{
	FDroneUiControls& C = FakeControls;
	C.bWizard = false;
	C.Used = Device.IsEmpty() ? (C.Devices.Num() == 1 ? 0 : INDEX_NONE) : C.Devices.IndexOfByPredicate([&](const FDroneUiPilotDevice& D) { return D.Key == Device; });
	C.bHasSticks = C.Used != INDEX_NONE;
	const bool bPad = C.Device() && C.Device()->bGamepad;
	C.Mode = bPad ? 2 : 0;
	C.Buttons[0] = bPad ? 0x133 : INDEX_NONE;
	C.Buttons[1] = bPad ? 0x134 : INDEX_NONE;
	C.Note = C.bHasSticks || !C.Devices.Num() ? 0 : 2;
}

void FDroneUiFakeBackend::Control(EDroneUiControl Action, int32 Value)
{
	FDroneUiControls& C = FakeControls;
	if (!C.Device())
	{
		return;
	}
	FDroneUiPilotDevice& Device = C.Devices[C.Used];
	switch (Action)
	{
	case EDroneUiControl::Start:
		C.bWizard = true;
		C.Step = EDroneUiStep::Rest;
		C.Gesture = 0;
		C.Note = 0;
		break;
	case EDroneUiControl::Skip:
	case EDroneUiControl::Confirm:
		if (C.bWizard && C.Step != EDroneUiStep::Done && (C.bOptional || Action == EDroneUiControl::Confirm))
		{
			// Une manette n'a ni pause ni réapparition à apprendre.
			C.Step = Device.bGamepad && C.Step == EDroneUiStep::Angle ? EDroneUiStep::Done : EDroneUiStep((int32)C.Step + 1);
			C.Gesture = 0;
		}
		break;
	case EDroneUiControl::Save:
		if (C.bWizard && C.Step == EDroneUiStep::Done)
		{
			if (bSaveRefused)
			{
				C.Note = 7;
				break;
			}
			C.Note = 0;
			C.bWizard = false;
			++C.Saves;
			Device.State = EDroneUiCalibration::Calibrated;
		}
		break;
	case EDroneUiControl::Cancel:
		C.bWizard = false;
		C.Note = 0;
		break;
	case EDroneUiControl::Invert:
		C.bInverted[Value] = !C.bInverted[Value];
		break;
	case EDroneUiControl::DeadZone:
		C.DeadZone = Value;
		break;
	case EDroneUiControl::Mode:
		C.Mode = Value;
		break;
	}
	C.bOptional = C.bWizard && C.Step >= EDroneUiStep::Angle && C.Step < EDroneUiStep::Done;
}
