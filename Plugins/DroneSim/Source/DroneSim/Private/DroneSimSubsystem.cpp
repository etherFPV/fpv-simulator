// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimSubsystem.h"

#include "DroneGeneratedMap.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformTime.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace
{
/** Petit retard : la pose tombe toujours entre deux pas calculés, le mouvement reste fluide. */
constexpr double SampleDelay = 0.002;
const TCHAR* const BasePrefix = TEXT("etherfpv.base/");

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

FString DroneSim::BaseFolder()
{
	return InProject(TEXT("extensions/etherfpv.base"));
}

TArray<FDroneContent> DroneSim::ReadContents(const DsCatalog& Catalog)
{
	TArray<FDroneContent> Contents;
	DsCatalogView View = {};
	Api()->catalog_view(&Catalog, &View);
	for (const DsContent& One : MakeArrayView(View.contents, View.count))
	{
		Contents.Add({ UTF8_TO_TCHAR(One.id), UTF8_TO_TCHAR(One.kind), UTF8_TO_TCHAR(One.title_fr), UTF8_TO_TCHAR(One.title_en),
			UTF8_TO_TCHAR(One.version), One.state, UTF8_TO_TCHAR(One.problem), One.calibrated != 0 });
	}
	return Contents;
}

void UDroneSimSubsystem::Initialize(FSubsystemCollectionBase& Collection)
{
	Super::Initialize(Collection);
	const DsApi* Api = DroneSim::Api();
	if (!Api)
	{
		CatalogError = DroneSim::LoadError();
		return;
	}
	const double Start = FPlatformTime::Seconds();
	char Why[512] = {};
	if (Api->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, Why, sizeof(Why)) != DS_OK)
	{
		CatalogError = FString::Printf(TEXT("Contenu du jeu refusé : %s"), UTF8_TO_TCHAR(Why));
		UE_LOG(LogDroneSim, Error, TEXT("%s"), *CatalogError);
		return;
	}
	Contents = DroneSim::ReadContents(*Catalog);
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CATALOGUE contenus=%d ms=%.2f"), Contents.Num(), 1000 * (FPlatformTime::Seconds() - Start));
	for (const FDroneContent& One : Contents)
	{
		UE_CLOG(One.State != DS_CONTENT_AVAILABLE, LogDroneSim, Warning, TEXT("%s : %s"), *One.Id, *One.Problem);
	}
}

void UDroneSimSubsystem::MarkRefused(const TCHAR* Kind, const FString& Id, const FString& Why)
{
	const FString Full = Id.Contains(TEXT("/")) ? Id : BasePrefix + Id;
	FDroneContent* One = Contents.FindByPredicate([&](const FDroneContent& C) { return C.Id == Full && C.Kind == Kind; });
	if (One && One->State == DS_CONTENT_AVAILABLE)
	{
		One->State = DS_CONTENT_REFUSED;
		One->Problem = Why;
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_REFUS %s : %s"), *Full, *Why);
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
	if (Catalog)
	{
		DroneSim::Api()->close_catalog(Catalog);
		Catalog = nullptr;
	}
	Super::Deinitialize();
}

void UDroneSimSubsystem::StartFlight(const FString& Drone)
{
	const DsApi* Api = DroneSim::Api();
	if (!Catalog)
	{
		Say(CatalogError, 1e9);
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
	const double Start = FPlatformTime::Seconds();
	const int32 Code = Api->choose_vehicle(Session, 0, Catalog, TCHAR_TO_UTF8(*Drone));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DRONE choix=%s ms=%.2f"), *Drone, 1000 * (FPlatformTime::Seconds() - Start));
	if (!Check(Code, 1e9))
	{
		MarkRefused(TEXT("drone"), Drone, Message);
		return;
	}
	if (!Check(Api->get_vehicle(Session, 0, &Vehicle), 1e9))
	{
		return;
	}
	// La suite dans HandleEvent, quand le décor est prêt.
	Model = Drone;
	Model.RemoveFromStart(BasePrefix, ESearchCase::CaseSensitive);
	LoadLevel();
}

bool UDroneSimSubsystem::LoadLevel()
{
	const DsApi* Api = DroneSim::Api();
	uint32 Request = 0;
	if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map)
	{
		const DsPackageView* View = Map->GetView();
		if (!View)
		{
			Say(Map->GetError(), 1e9);
			return false;
		}
		if (const AActor* Added = DroneSim::FindAddedSolid(*GetWorld()))
		{
			Say(FString::Printf(TEXT("Vol refusé : %s a été ajouté à une carte générée"), *Added->GetName()), 1e9);
			return false;
		}
		MapNotice = View->validated ? FString() : FString(TEXT("Carte non contrôlée"));
		if (View->map.pass_count > 0)
		{
			FirstGateHeight = View->map.gates[View->map.passes[0].gate].center_m[2];
		}
		return Check(Api->load_map(Session, View->dscol, View->dscol_len, View->course, View->course_len, View->map_hash, &Request));
	}
	const FString Folder = InProject(TEXT("Saved/DroneSim/carte"));
	FString Error;
	if (!DroneSim::ExportMap(*GetWorld(), Folder, Error))
	{
		Say(FString::Printf(TEXT("Carte refusée : %s"), *Error), 1e9);
		return false;
	}
	TArray<uint8> Scene, Course;
	return FFileHelper::LoadFileToArray(Scene, *(Folder / TEXT("decor.dscol"))) && FFileHelper::LoadFileToArray(Course, *(Folder / TEXT("course.json")))
		&& Check(Api->load_map(Session, Scene.GetData(), Scene.Num(), Course.GetData(), Course.Num(), nullptr, &Request));
}

void UDroneSimSubsystem::Launch()
{
	const DsApi* Api = DroneSim::Api();
	// Chaque drone garde ses propres réglages Betaflight.
	const FString Workdir = InProject(TEXT("Saved/DroneSim/betaflight")) + (FString(BasePrefix) + Model == DroneSim::DefaultDrone ? FString() : TEXT("-") + Model);
	const bool bStarted = Check(Api->set_input_source(Session, 0, DS_INPUT_RADIO))
		&& Check(Api->set_damage(Session, Vehicle.can_be_damaged ? DS_DAMAGE_SIMPLIFIED : DS_DAMAGE_OFF)) // vol libre
		&& Check(Api->start(Session, TCHAR_TO_UTF8(*InProject(TEXT("external/betaflight/obj/main/betaflight_SITL.elf"))),
			nullptr, TCHAR_TO_UTF8(*Workdir), 1));
	if (bStarted)
	{
		Source = DS_INPUT_RADIO;
		Say(TEXT("Betaflight démarre"), 5);
	}
}

void UDroneSimSubsystem::HandleEvent(const DsEvent& Event)
{
	const FString Text = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Event.text));
	if (!Text.IsEmpty())
	{
		// Ces trois-là arrêtent le vol : le message reste.
		const bool bStays = Event.kind == DS_EVENT_FAILED || Event.kind == DS_EVENT_FC_CRASHED || Event.kind == DS_EVENT_SETTINGS || Event.kind == DS_EVENT_REQUEST_FAILED;
		Say(Text, bStays ? 1e9 : 5);
	}
	switch (Event.kind)
	{
	case DS_EVENT_REQUEST_DONE:
		Launch();
		break;
	case DS_EVENT_GATE:
		++Crossings;
		if (Event.data[1] > 0)
		{
			++Gates;
			Say(FString::Printf(TEXT("Portique %llu"), Event.object + 1), 1.5);
		}
		break;
	case DS_EVENT_IMPACT:
	{
		const double At[3] = { Event.data[0], Event.data[1], Event.data[2] };
		++Impacts;
		const TActorIterator<ADroneGeneratedMap> Map(GetWorld());
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CHOC objet=%llu cable=%d vitesse=%.2f x=%.3f y=%.3f z=%.3f ecart_cm=%.2f"),
			Event.object, Map && Map->IsCable(Event.object), Event.data[6], At[0], At[1], At[2], DroneSim::DistanceToSurface(*GetWorld(), DroneSim::ToUnreal(At)));
		break;
	}
	case DS_EVENT_DAMAGE:
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DEGAT rotor=%llu pale=%.0f avant=%.2f apres=%.2f energie=%.2f"),
			Event.object, Event.data[7], Event.data[0], Event.data[1], Event.data[2]);
		break;
	default:
		break;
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
			HandleEvent(Events[i]);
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

bool UDroneSimSubsystem::Check(int32 Code, double Seconds)
{
	if (Code == DS_OK)
	{
		return true;
	}
	char Text[512] = {};
	DroneSim::Api()->last_error(Session, Text, sizeof(Text));
	Say(UTF8_TO_TCHAR(Text), Seconds);
	return false;
}

void UDroneSimSubsystem::Say(const FString& Text, double Seconds)
{
	UE_LOG(LogDroneSim, Display, TEXT("%s"), *Text);
	Message = Text;
	MessageEnd = FPlatformTime::Seconds() + Seconds;
}
