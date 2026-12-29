// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimControls.h"

#include "DroneSimLibrary.h"

static_assert((uint32)FDroneSimControls::EState::Calibrated == DS_DEVICE_CALIBRATED && (uint32)FDroneSimControls::EAction::Save == DS_CONTROL_SAVE && (uint32)FDroneSimControls::EAction::DeadZone == DS_CONTROL_DEADZONE && (uint32)FDroneSimControls::EAction::Mode == DS_CONTROL_MODE);

static FString FromRust(const uint8* Text)
{
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text));
}

TUniquePtr<FDroneSimControls> FDroneSimControls::Open(const FString& Folder, const FString& Device, FString& OutError)
{
	const DsApi* Api = DroneSim::Api();
	if (!Api)
	{
		OutError = DroneSim::LoadError();
		return nullptr;
	}
	DsControls* Out = nullptr;
	char Error[256] = "";
	if (Api->open_controls(TCHAR_TO_UTF8(*Folder), TCHAR_TO_UTF8(*Device), &Out, Error, sizeof Error) != DS_OK)
	{
		OutError = UTF8_TO_TCHAR(Error);
		return nullptr;
	}
	return TUniquePtr<FDroneSimControls>(new FDroneSimControls(Out));
}

FDroneSimControls::~FDroneSimControls()
{
	DroneSim::Api()->close_controls(Controls);
}

void FDroneSimControls::Choose(const FString& Device)
{
	DroneSim::Api()->controls_choose(Controls, TCHAR_TO_UTF8(*Device));
}

void FDroneSimControls::Do(EAction Action, int32 Value)
{
	DroneSim::Api()->controls_do(Controls, (uint32)Action, (uint32)Value);
}

FDroneSimControls::FView FDroneSimControls::Read() const
{
	FView Out;
	DsControlsView View;
	if (DroneSim::Api()->controls_view(Controls, &View) != DS_OK)
	{
		return Out;
	}
	for (uint32 i = 0; i < View.device_count; ++i)
	{
		const DsDevice& One = View.devices[i];
		Out.Devices.Add({ FromRust(One.key), FromRust(One.name), One.gamepad != 0, (EState)One.state });
	}
	Out.Used = View.used < View.device_count ? (int32)View.used : INDEX_NONE;
	for (int32 i = 0; i < 4; ++i)
	{
		Out.Sticks[i] = View.sticks[i];
		Out.bInverted[i] = View.inverted[i] != 0;
		Out.Hands[i] = View.hands[i];
	}
	for (int32 i = 0; i < 2; ++i)
	{
		Out.Buttons[i] = View.buttons[i] == MAX_uint32 ? INDEX_NONE : (int32)View.buttons[i];
		Out.bHeld[i] = View.held[i] != 0;
	}
	Out.Mode = (int32)View.stick_mode;
	Out.bHasSticks = View.has_sticks != 0;
	Out.DeadZone = (int32)View.deadzone_percent;
	Out.bWizard = View.wizard_active != 0;
	Out.bOptional = View.wizard_optional != 0;
	Out.Step = (int32)View.wizard_step;
	Out.Gesture = (int32)View.wizard_error;
	Out.Saves = (int32)View.saves;
	Out.Note = (int32)View.note;
	if (const FString Detail = FromRust(View.detail); Detail != Logged)
	{
		Logged = Detail;
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_COMMANDES %s"), Detail.IsEmpty() ? TEXT("problème résolu") : *Detail);
	}
	return Out;
}
