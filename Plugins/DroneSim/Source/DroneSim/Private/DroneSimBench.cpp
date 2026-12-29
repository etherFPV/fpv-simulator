// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimBench.h"

#include "Async/Async.h"
#include "DroneSimLibrary.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Misc/Paths.h"

static_assert((uint32)FDroneSimBench::EApp::Connected == DS_APP_CONNECTED && (uint32)FDroneSimBench::EApp::Free == DS_APP_FREE && (uint32)FDroneSimBench::ESaved::Kept == DS_SAVED_KEPT && (uint32)FDroneSimBench::ESaved::Restored == DS_SAVED_RESTORED);

TUniquePtr<FDroneSimBench> FDroneSimBench::Open(const FSetup& Setup, const TSharedFuture<void>& Before, TFunction<void(const TSharedFuture<void>&)> OnClose)
{
	TUniquePtr<FDroneSimBench> Out(new FDroneSimBench);
	Out->OnClose = MoveTemp(OnClose);
	Out->Opening = Async(EAsyncExecution::Thread, [Setup, Before]() -> DsSession*
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			const DsApi* Api = DroneSim::Api();
			DsSession* Opened = nullptr;
			if (Api->create(TCHAR_TO_UTF8(*Setup.Calibrations), &Opened) != DS_OK)
			{
				return nullptr;
			}
			// Sans carte : posé sur un sol plat.
			if ((Setup.World.IsEmpty() || Api->load_world(Opened, Setup.Catalog, TCHAR_TO_UTF8(*Setup.World)) == DS_OK)
				&& Api->choose_vehicle(Opened, 0, Setup.Catalog, TCHAR_TO_UTF8(*Setup.Drone)) == DS_OK
				&& Api->choose_device(Opened, TCHAR_TO_UTF8(*Setup.Device)) == DS_OK
				&& Api->set_input_source(Opened, 0, DS_INPUT_RADIO) == DS_OK
				&& Api->set_bench(Opened, 1) == DS_OK
				&& Api->start(Opened, TCHAR_TO_UTF8(*Setup.Betaflight), nullptr, TCHAR_TO_UTF8(*Setup.Workdir), 1) == DS_OK)
			{
				return Opened;
			}
			char Error[512] = "";
			Api->last_error(Opened, Error, sizeof Error);
			// Ce texte peut porter un chemin de la machine : au journal seulement.
			UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_ETABLI %s"), UTF8_TO_TCHAR(Error));
			Api->destroy(Opened);
			return nullptr;
		}).Share();
	return Out;
}

FDroneSimBench::~FDroneSimBench()
{
	// Arrêter Betaflight peut prendre 3 s.
	OnClose(Async(EAsyncExecution::Thread, [Opened = Opening]
		{
			if (DsSession* Old = Opened.Get())
			{
				DroneSim::Api()->destroy(Old);
			}
		}).Share());
}

const FDroneSimBench::FView& FDroneSimBench::Read()
{
	if (!Opening.IsReady() || View.bFailed)
	{
		return View;
	}
	DsSession* const S = Session();
	const DsApi* Api = DroneSim::Api();
	View.bFailed = !S;
	DsEvent Events[16];
	uint32 Count = S ? UE_ARRAY_COUNT(Events) : 0;
	while (Count == UE_ARRAY_COUNT(Events) && Api->poll_events(S, Events, UE_ARRAY_COUNT(Events), &Count) == DS_OK)
	{
		for (uint32 i = 0; i < Count; ++i)
		{
			const DsEvent& One = Events[i];
			if (One.text[0])
			{
				UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ETABLI genre=%u objet=%llu texte=%s"), One.kind, One.object, UTF8_TO_TCHAR(reinterpret_cast<const char*>(One.text)));
			}
			switch (One.kind)
			{
			case DS_EVENT_FC_SAVED:
				++View.News;
				View.Last = (ESaved)One.object;
				if (View.Last == ESaved::Kept)
				{
					View.When = FDateTime::Now();
				}
				// Relu après le redémarrage, et redit s'il manque encore.
				View.bRepair = false;
				break;
			case DS_EVENT_SETTINGS:
				View.bRepair = true;
				break;
			case DS_EVENT_NETWORK:
				(One.object == DS_NETWORK_OPEN ? View.bOpenNetwork : View.bShut) = true;
				break;
			case DS_EVENT_FC_CRASHED:
			case DS_EVENT_FAILED:
				View.bFailed = true;
				break;
			default:
				break;
			}
		}
	}
	DsRadioState Radio{};
	if (S && !View.bFailed && Api->get_radio_state(S, &Radio) == DS_OK && Radio.connected && Radio.owner != DS_OWNER_DRONE && !Radio.owner_pending && FPlatformTime::Seconds() > NextOwnerRequest)
	{
		// Une radio part toujours au menu.
		Api->set_input_owner(S, DS_OWNER_DRONE);
		NextOwnerRequest = FPlatformTime::Seconds() + 0.25;
	}
	View.bSwitch = Radio.connected && Radio.owner != DS_OWNER_DRONE && (Radio.owner_refusal == DS_REFUSAL_ARM_SWITCH || (View.bSwitch && Radio.owner_pending));
	DsSeatState State;
	DsBench Now;
	View.bReady = S && !View.bFailed && Api->sample(S, 0, 0, &State) == DS_OK && State.phase == DS_PHASE_FLYING && State.has_report && Api->get_bench(S, &Now) == DS_OK;
	View.App = View.bReady ? (EApp)Now.app : EApp::Unknown;
	for (int32 i = 0; i < 4; ++i)
	{
		View.Motors[i] = View.bReady ? Now.asked[i] : 0;
	}
	return View;
}

FString FDroneSimBench::FindApp()
{
	const FString Own = FPlatformMisc::GetEnvironmentVariable(TEXT("DRONE_BETAFLIGHT_APP"));
	if (!Own.IsEmpty())
	{
		return FPaths::FileExists(Own) ? Own : FString();
	}
#if PLATFORM_WINDOWS
	// Dossiers habituels de ce genre d'installation [supposé].
	const TCHAR* const Name = TEXT("betaflight-app.exe");
	TArray<FString> Folders = { FPlatformMisc::GetEnvironmentVariable(TEXT("LOCALAPPDATA")) / TEXT("Betaflight"), FPlatformMisc::GetEnvironmentVariable(TEXT("ProgramFiles")) / TEXT("Betaflight") };
#else
	// Nom du programme dans le paquet officiel 2026.12.2.
	const TCHAR* const Name = TEXT("betaflight-app");
	TArray<FString> Folders;
	FPlatformMisc::GetEnvironmentVariable(TEXT("PATH")).ParseIntoArray(Folders, TEXT(":"));
	Folders.Append({ TEXT("/usr/bin"), TEXT("/usr/local/bin"), FPlatformMisc::GetEnvironmentVariable(TEXT("HOME")) / TEXT(".local/bin") });
#endif
	const FString* Found = Folders.FindByPredicate([&](const FString& One) { return FPaths::FileExists(One / Name); });
	return Found ? *Found / Name : FString();
}

bool FDroneSimBench::OpenSite(const FString& Address)
{
#if PLATFORM_LINUX
	// `LaunchURL` ne dit pas que `xdg-open` manque.
	TArray<FString> Folders;
	FPlatformMisc::GetEnvironmentVariable(TEXT("PATH")).ParseIntoArray(Folders, TEXT(":"));
	Folders.Add(TEXT("/usr/bin"));
	const FString* Found = Folders.FindByPredicate([](const FString& One) { return FPaths::FileExists(One / TEXT("xdg-open")); });
	return Found && OpenApp(*Found / TEXT("xdg-open"), Address);
#else
	FString Error;
	FPlatformProcess::LaunchURL(*Address, nullptr, &Error);
	return Error.IsEmpty();
#endif
}

bool FDroneSimBench::OpenApp(const FString& App, const FString& Arguments)
{
	FProcHandle Handle = FPlatformProcess::CreateProc(*App, *Arguments, /*bLaunchDetached=*/true, false, false, nullptr, 0, nullptr, nullptr);
	const bool bOpened = Handle.IsValid();
	FPlatformProcess::CloseProc(Handle);
	return bOpened;
}
