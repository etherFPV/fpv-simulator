// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimSubsystem.h"

#include "HAL/PlatformMisc.h"
#include "HAL/PlatformTime.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace
{
/** Petit retard : la pose tombe toujours entre deux pas calculés, le mouvement reste fluide. */
constexpr double SampleDelay = 0.002;

FString InProject(const TCHAR* Path)
{
	return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / Path);
}

/** Même dossier que `drone-headless radio`. */
FString CalibrationFolder()
{
	FString Base = FPlatformMisc::GetEnvironmentVariable(TEXT("XDG_CONFIG_HOME"));
	if (Base.IsEmpty())
	{
		Base = FPlatformMisc::GetEnvironmentVariable(TEXT("HOME")) / TEXT(".config");
	}
	return Base / TEXT("drone-simul");
}
}

void UDroneSimSubsystem::Deinitialize()
{
	if (Session)
	{
		LogStats();
		DroneSim::Api()->destroy(Session);
		Session = nullptr;
	}
	Super::Deinitialize();
}

void UDroneSimSubsystem::StartFlight()
{
	const DsApi* Api = DroneSim::Api();
	if (!Api)
	{
		Say(DroneSim::LoadError(), 1e9);
		return;
	}
	if (Session)
	{
		return;
	}
	if (Api->create(TCHAR_TO_UTF8(*CalibrationFolder()), &Session) != DS_OK)
	{
		Session = nullptr;
		Say(TEXT("Le simulateur n'a pas pu s'ouvrir"), 1e9);
		return;
	}
	const FString Drone = InProject(TEXT("config/drones/5inch-6s.toml"));
	TArray<uint8> Vehicle;
	if (!FFileHelper::LoadFileToArray(Vehicle, *Drone))
	{
		Say(FString::Printf(TEXT("Drone introuvable : %s"), *Drone), 1e9);
		return;
	}
	const bool bStarted = Check(Api->set_vehicle(Session, 0, Vehicle.GetData(), Vehicle.Num()))
		&& Check(Api->set_input_source(Session, 0, DS_INPUT_RADIO))
		&& Check(Api->start(Session, TCHAR_TO_UTF8(*InProject(TEXT("external/betaflight/obj/main/betaflight_SITL.elf"))),
			TCHAR_TO_UTF8(*InProject(TEXT("config/betaflight/5inch-6s.txt"))),
			TCHAR_TO_UTF8(*InProject(TEXT("Saved/DroneSim/betaflight"))), 1));
	if (bStarted)
	{
		Source = DS_INPUT_RADIO;
		Say(TEXT("Betaflight démarre"), 5);
	}
}

void UDroneSimSubsystem::Update()
{
	if (!Session)
	{
		return;
	}
	const DsApi* Api = DroneSim::Api();
	DsEvent Events[16];
	uint32 Count = 0;
	do
	{
		if (!Check(Api->poll_events(Session, Events, UE_ARRAY_COUNT(Events), &Count)))
		{
			break;
		}
		for (uint32 i = 0; i < Count; ++i)
		{
			const FString Text = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Events[i].text));
			if (!Text.IsEmpty())
			{
				// Ces trois-là arrêtent le vol : le message reste.
				const bool bStays = Events[i].kind == DS_EVENT_FAILED || Events[i].kind == DS_EVENT_FC_CRASHED || Events[i].kind == DS_EVENT_SETTINGS;
				Say(Text, bStays ? 1e9 : 5);
			}
		}
	} while (Count == UE_ARRAY_COUNT(Events));

	Api->get_radio_state(Session, &Radio);
	const uint32 Wanted = Radio.connected ? DS_INPUT_RADIO : Source;
	if (Wanted != Source && Check(Api->set_input_source(Session, 0, Wanted)))
	{
		Source = Wanted;
	}
	bHasState = Api->sample(Session, 0, SampleDelay, &State) == DS_OK;

	// Les manches vont au drone en vol, au menu pendant une pause.
	const uint32 Owner = IsPaused() ? DS_OWNER_MENU : DS_OWNER_DRONE;
	const double Now = FPlatformTime::Seconds();
	if (Radio.connected && Radio.owner != Owner && !Radio.owner_pending && Now > NextOwnerRequest)
	{
		Api->set_input_owner(Session, Owner);
		NextOwnerRequest = Now + 0.25;
	}
}

FString UDroneSimSubsystem::GetMessage() const
{
	return FPlatformTime::Seconds() < MessageEnd ? Message : FString();
}

void UDroneSimSubsystem::SetKeyboard(const uint16 (&Channels)[16])
{
	if (!Session || Radio.connected)
	{
		return;
	}
	const DsApi* Api = DroneSim::Api();
	if (Source != DS_INPUT_CALLER && Check(Api->set_input_source(Session, 0, DS_INPUT_CALLER)))
	{
		Source = DS_INPUT_CALLER;
	}
	Api->set_channels(Session, 0, Channels);
}

void UDroneSimSubsystem::ResetDrone()
{
	if (Session)
	{
		Check(DroneSim::Api()->reset(Session, 0));
	}
}

void UDroneSimSubsystem::TogglePause()
{
	if (Session)
	{
		Check(DroneSim::Api()->set_paused(Session, !IsPaused()));
	}
}

void UDroneSimSubsystem::LogStats() const
{
	DsStats S;
	if (Session && DroneSim::Api()->get_stats(Session, &S) == DS_OK)
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM pas=%llu reponses=%llu pire_seconde=%llu retards=%llu reveil_p99_us=%.0f calcul_p99_us=%.0f trou_max=%llu priorites=%u/%u"),
			S.steps, S.replies, S.worst_second_replies, S.late_steps, S.wake_p99_us, S.compute_p99_us, S.max_gap_steps, State.sim_priority, State.fc_priority);
	}
}

bool UDroneSimSubsystem::Check(int32 Code)
{
	if (Code == DS_OK)
	{
		return true;
	}
	char Text[512] = {};
	DroneSim::Api()->last_error(Session, Text, sizeof(Text));
	Say(UTF8_TO_TCHAR(Text), 10);
	return false;
}

void UDroneSimSubsystem::Say(const FString& Text, double Seconds)
{
	UE_LOG(LogDroneSim, Display, TEXT("%s"), *Text);
	Message = Text;
	MessageEnd = FPlatformTime::Seconds() + Seconds;
}
