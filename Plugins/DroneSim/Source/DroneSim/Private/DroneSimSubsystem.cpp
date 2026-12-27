// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimSubsystem.h"

#include "Async/Async.h"
#include "DroneMap.h"
#include "DronePawn.h"
#include "DroneSimConvert.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformTime.h"
#include "Kismet/GameplayStatics.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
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

FString BetaflightProgram()
{
	return InProject(TEXT("external/betaflight/obj/main/betaflight_SITL.elf"));
}

/** Vol ou mesure sans pilote : le jeu donne lui-même les commandes et ne demande aucune radio,
 * qu'il prendrait sinon à un autre essai de la machine. */
bool FliesAlone()
{
	const TCHAR* Line = FCommandLine::Get();
	return FParse::Param(Line, TEXT("DroneDemo")) || FParse::Param(Line, TEXT("DroneRendu")) || FParse::Param(Line, TEXT("DroneLatence"));
}

/** Dossier des fichiers écrits pendant un vol. Un vol d'essai donne le sien par -DroneDossier= :
 * plusieurs jeux lancés ensemble n'écrivent alors jamais dans le même. */
FString FlightFolder(const TCHAR* Name)
{
	FString Own;
	return FParse::Value(FCommandLine::Get(), TEXT("DroneDossier="), Own) && !Own.IsEmpty() ? Own / Name : InProject(*(FString(TEXT("Saved/DroneSim/")) + Name));
}

/** Une option qui vole directement. */
bool FliesAtOnce()
{
	const TCHAR* Line = FCommandLine::Get();
	FString Value;
	for (const TCHAR* Name : { TEXT("DroneCarte="), TEXT("DroneModele=") })
	{
		if (FParse::Value(Line, Name, Value))
		{
			return true;
		}
	}
	return FParse::Param(Line, TEXT("DroneDemo")) || FParse::Param(Line, TEXT("DroneRendu")) || FParse::Param(Line, TEXT("DroneLatence"));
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

IDroneSimFlight* IDroneSimFlight::Get(const UGameInstance* Game)
{
	return Game ? Game->GetSubsystem<UDroneSimSubsystem>() : nullptr;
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
			UTF8_TO_TCHAR(One.version),
			One.state == DS_CONTENT_AVAILABLE ? EDroneContentState::Available : One.state == DS_CONTENT_MISSING ? EDroneContentState::Missing : EDroneContentState::Refused, UTF8_TO_TCHAR(One.problem), One.calibrated != 0 });
	}
	return Contents;
}

void UDroneSimSubsystem::Initialize(FSubsystemCollectionBase& Collection)
{
	Super::Initialize(Collection);
	bMenu = !FliesAtOnce();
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
		UE_CLOG(One.State != EDroneContentState::Available, LogDroneSim, Warning, TEXT("%s : %s"), *One.Id, *One.Problem);
	}
}

void UDroneSimSubsystem::MarkRefused(const TCHAR* Kind, const FString& Id, const FString& Why)
{
	const FString Full = Id.Contains(TEXT("/")) ? Id : BasePrefix + Id;
	// « == » ignore la casse, pas le catalogue.
	FDroneContent* One = Contents.FindByPredicate([&](const FDroneContent& C) { return C.Id.Equals(Full, ESearchCase::CaseSensitive) && C.Kind == Kind; });
	if (One && One->State == EDroneContentState::Available)
	{
		One->State = EDroneContentState::Refused;
		One->Problem = Why;
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_REFUS %s : %s"), *Full, *Why);
	}
}

void UDroneSimSubsystem::Deinitialize()
{
	bMenu = false;
	Leave();
	WaitClosed();
	if (Catalog)
	{
		DroneSim::Api()->close_catalog(Catalog);
		Catalog = nullptr;
	}
	Super::Deinitialize();
}

bool UDroneSimSubsystem::HasBetaflight() const
{
	return FPaths::FileExists(BetaflightProgram());
}

FString UDroneSimSubsystem::GetSettingsFolder() const
{
	return CalibrationFolder();
}

void UDroneSimSubsystem::Fly(const FString& Drone, const FString& Map, int32 Damage)
{
	if (!Catalog || (Step != EDroneFlightStep::Idle && Step != EDroneFlightStep::Failed))
	{
		return;
	}
	Failure.Reset();
	Wanted = { Drone, Map, Damage };
	Step = EDroneFlightStep::Reading;
	LastAdvance = LongestFreeze = 0;
	Reading = Async(EAsyncExecution::Thread, [Map, Read = Catalog] { return FDroneReadMap::Read(Map, Read); });
}

void UDroneSimSubsystem::Leave()
{
	StopFlight();
	if (Reading.IsValid() || Wanted.Read.Package)
	{
		Closing = Async(EAsyncExecution::Thread, [Before = MoveTemp(Closing), Late = MoveTemp(Reading), Map = TakeMap()]() mutable
			{
				if (Before.IsValid())
				{
					Before.Wait();
				}
				if (Late.IsValid())
				{
					Late.Consume().Close();
				}
				Map.Close();
			});
	}
	const bool bEmpty = Step == EDroneFlightStep::Idle || Step == EDroneFlightStep::Reading;
	Step = EDroneFlightStep::Idle;
	if (!bEmpty)
	{
		OpenLevel();
	}
}

EDroneFlightStep UDroneSimSubsystem::Advance()
{
	if (Step == EDroneFlightStep::Idle || Step == EDroneFlightStep::Failed)
	{
		return Step;
	}
	if (Step != EDroneFlightStep::Flying)
	{
		const double Now = FPlatformTime::Seconds();
		LongestFreeze = FMath::Max(LongestFreeze, LastAdvance > 0 ? Now - LastAdvance : 0);
		LastAdvance = Now;
	}
	if (Step == EDroneFlightStep::Reading && Reading.IsReady() && (!Closing.IsValid() || Closing.IsReady()))
	{
		Wanted.Read = Reading.Consume();
		if (Wanted.Read.Package)
		{
			DsPackageView View = {};
			FDroneContent* Map = Contents.FindByPredicate([&](const FDroneContent& C) { return C.Id.Equals(Wanted.Map, ESearchCase::CaseSensitive); });
			if (Map && DroneSim::Api()->package_view(Wanted.Read.Package, &View) == DS_OK)
			{
				Map->bValidated = View.validated != 0;
			}
			Step = EDroneFlightStep::Building;
			OpenLevel();
		}
		else
		{
			MarkRefused(TEXT("map"), Wanted.Map, Wanted.Read.Error);
			Fail(Wanted.Read.Error);
			Step = EDroneFlightStep::Failed;
		}
	}
	else if (HasFailed())
	{
		const FString Why = Failure;
		Leave();
		Failure = Why;
		Step = EDroneFlightStep::Failed;
	}
	else if (Step == EDroneFlightStep::Starting && IsFlying())
	{
		Step = EDroneFlightStep::Flying;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CHARGEMENT image_figee_ms=%.0f"), 1000 * LongestFreeze);
	}
	return Step;
}

void UDroneSimSubsystem::StartChosen()
{
	if (Step == EDroneFlightStep::Building)
	{
		Step = EDroneFlightStep::Starting;
		StartFlight(Wanted.Drone);
	}
}

void UDroneSimSubsystem::SetPaused(bool bPaused)
{
	// La reprise se fait dans Update, quand le pilote a les manches.
	bResuming = !bPaused;
	NextOwnerRequest = 0;
	if (Session && bPaused)
	{
		Check(DroneSim::Api()->set_paused(Session, true));
	}
}

FString UDroneSimSubsystem::GetStickHint() const
{
	if (bStickLost)
	{
		// Le menu de pause, s'il existe, le dit lui-même.
		return IsMenu() ? FString() : FString(TEXT("Manette débranchée : Réapparaître ou Quitter"));
	}
	if (!Session || !Radio.connected || Radio.owner == DS_OWNER_DRONE || (IsPaused() && !bResuming))
	{
		return FString();
	}
	const TCHAR* Exit = IsMenu() ? TEXT(" (menu : Options ou Échap)") : TEXT("");
	switch (Radio.owner_refusal)
	{
	case DS_REFUSAL_THROTTLE:
		return FString(TEXT("Remets les gaz au repère")) + Exit;
	case DS_REFUSAL_ARM_SWITCH:
		return FString(TEXT("Baisse l'interrupteur d'armement")) + Exit;
	default:
		return FString();
	}
}

FString UDroneSimSubsystem::GetNotice() const
{
	const FString Drone = bCalibrated ? FString() : FString(TEXT("Drone non calé"));
	return MapNotice + (MapNotice.IsEmpty() || Drone.IsEmpty() ? TEXT("") : TEXT("   ")) + Drone;
}

void UDroneSimSubsystem::Respawn()
{
	if (const TActorIterator<ADronePawn> Drone(GetWorld()); Drone)
	{
		Drone->Respawn(*this);
	}
}

/** Le petit niveau vide du moteur : tout le décor vient de ADroneGameMode. */
void UDroneSimSubsystem::OpenLevel()
{
	if (bMenu)
	{
		UGameplayStatics::OpenLevel(this, TEXT("/Engine/Maps/Entry"), true, TEXT("game=/Script/DroneSim.DroneGameMode"));
	}
}

void UDroneSimSubsystem::WaitClosed()
{
	if (Closing.IsValid())
	{
		Closing.Wait();
		Closing.Reset();
	}
}

void UDroneSimSubsystem::StopFlight()
{
	if (!Session)
	{
		return;
	}
	LogStats();
	// Betaflight peut mettre 3 s à s'arrêter.
	Closing = Async(EAsyncExecution::Thread, [Before = MoveTemp(Closing), Old = Session]
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			DroneSim::Api()->destroy(Old);
		});
	Session = nullptr;
	State = {};
	Vehicle = {};
	Radio = {};
	bHasState = false;
	Gates = Crossings = Impacts = 0;
	Source = DS_INPUT_NONE;
	NextOwnerRequest = 0;
	MapNotice.Reset();
	bResuming = bStickLost = false;
	FirstGateHeight = 1.5;
}

void UDroneSimSubsystem::StartFlight(const FString& Drone)
{
	if (Session)
	{
		return;
	}
	Failure.Reset();
	Message.Reset();
	if (!Catalog)
	{
		Fail(CatalogError);
		return;
	}
	WaitClosed();
	const DsApi* Api = DroneSim::Api();
	if (Api->create(TCHAR_TO_UTF8(*CalibrationFolder()), &Session) != DS_OK)
	{
		Session = nullptr;
		Fail(TEXT("Le simulateur n'a pas pu s'ouvrir"));
		return;
	}
	const double Start = FPlatformTime::Seconds();
	const int32 Code = Api->choose_vehicle(Session, 0, Catalog, TCHAR_TO_UTF8(*Drone));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DRONE choix=%s ms=%.2f"), *Drone, 1000 * (FPlatformTime::Seconds() - Start));
	if (Code != DS_OK)
	{
		MarkRefused(TEXT("drone"), Drone, LastError());
	}
	Model = Drone;
	const FDroneContent* Known = Contents.FindByPredicate([&](const FDroneContent& C)
		{ return C.Kind == TEXT("drone") && (C.Id.Equals(Drone, ESearchCase::CaseSensitive) || C.Id.Equals(FString(BasePrefix) + Drone, ESearchCase::CaseSensitive)); });
	bCalibrated = Known && Known->bCalibrated;
	Model.RemoveFromStart(BasePrefix, ESearchCase::CaseSensitive);
	// La suite dans HandleEvent, quand le décor est prêt.
	if (!Require(Code) || !Require(Api->get_vehicle(Session, 0, &Vehicle)) || !LoadLevel())
	{
		StopFlight();
	}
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
			return Fail(Map->GetError());
		}
		if (const AActor* Added = DroneSim::FindAddedSolid(*GetWorld()))
		{
			return Fail(FString::Printf(TEXT("Vol refusé : %s a été ajouté à une carte générée"), *Added->GetName()));
		}
		MapNotice = View->validated ? FString() : FString(TEXT("Carte non contrôlée"));
		if (View->map.pass_count > 0)
		{
			FirstGateHeight = View->map.gates[View->map.passes[0].gate].center_m[2];
		}
		return Require(Api->load_map(Session, View->dscol, View->dscol_len, View->course, View->course_len, View->map_hash, &Request));
	}
	const FString Folder = FlightFolder(TEXT("carte"));
	FString Error;
	if (!DroneSim::ExportMap(*GetWorld(), Folder, Error))
	{
		return Fail(FString::Printf(TEXT("Carte refusée : %s"), *Error));
	}
	TArray<uint8> Scene, Course;
	for (const auto& [Name, Bytes] : { TPair<const TCHAR*, TArray<uint8>*>(TEXT("decor.dscol"), &Scene), TPair<const TCHAR*, TArray<uint8>*>(TEXT("course.json"), &Course) })
	{
		if (!FFileHelper::LoadFileToArray(*Bytes, *(Folder / Name)))
		{
			return Fail(FString::Printf(TEXT("Carte illisible : %s"), *(Folder / Name)));
		}
	}
	return Require(Api->load_map(Session, Scene.GetData(), Scene.Num(), Course.GetData(), Course.Num(), nullptr, &Request));
}

void UDroneSimSubsystem::Launch()
{
	const DsApi* Api = DroneSim::Api();
	// Chaque drone garde ses propres réglages Betaflight.
	const FString Workdir = FlightFolder(TEXT("betaflight")) + (FString(BasePrefix) + Model == DroneSim::DefaultDrone ? FString() : TEXT("-") + Model);
	// Vol libre sans menu : dégâts réalistes.
	const uint32 Damage = IsMenu() ? (uint32)Wanted.Damage : DS_DAMAGE_REALISTIC;
	const uint32 First = FliesAlone() ? DS_INPUT_CALLER : DS_INPUT_RADIO;
	const bool bStarted = Require(Api->set_input_source(Session, 0, First))
		&& Require(Api->set_damage(Session, Vehicle.can_be_damaged ? Damage : DS_DAMAGE_OFF))
		&& Require(Api->start(Session, TCHAR_TO_UTF8(*BetaflightProgram()), nullptr, TCHAR_TO_UTF8(*Workdir), 1));
	if (bStarted)
	{
		Source = First;
		Say(Damage != DS_DAMAGE_OFF && !Vehicle.can_be_damaged ? TEXT("Betaflight démarre. Ce drone ne peut pas s'abîmer") : TEXT("Betaflight démarre"), 5);
	}
}

void UDroneSimSubsystem::HandleEvent(const DsEvent& Event)
{
	const FString Text = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Event.text));
	if (!Text.IsEmpty())
	{
		Say(Text, 5);
	}
	switch (Event.kind)
	{
	case DS_EVENT_FC_CRASHED:
		// Le noyau donne la fin du programme, sans dire lequel.
		Fail(TEXT("Betaflight s'est arrêté en vol : ") + Text);
		break;
	case DS_EVENT_FAILED:
	case DS_EVENT_SETTINGS:
	case DS_EVENT_REQUEST_FAILED:
		Fail(Text.IsEmpty() ? FString(TEXT("Le vol s'est arrêté")) : Text);
		break;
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
		// `piece` : DS_PART_* plus le rang du rotor.
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DEGAT piece=%llu pale=%.0f avant=%.2f apres=%.2f energie=%.2f"),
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
	if (HasFailed() && !bHasState)
	{
		// Jamais parti : rien à garder, et un nouveau départ doit être possible.
		StopFlight();
		return;
	}

	Api->get_radio_state(Session, &Radio);
	// Vol automatique : le jeu garde ses propres commandes, même si une manette est branchée.
	static const bool bAlone = FliesAlone();
	const uint32 Next = Radio.connected && !bAlone ? DS_INPUT_RADIO : Source;
	if (Next != Source && Check(Api->set_input_source(Session, 0, Next)))
	{
		Source = Next;
	}
	bHasState = Api->sample(Session, 0, SampleDelay, &State) == DS_OK;

	// Une manette rebranchée est désarmée, et sans elle le clavier l'est aussi : reprendre ferait tomber le drone.
	if (IsPaused() && Source == DS_INPUT_RADIO && !Radio.connected)
	{
		bStickLost = true;
	}
	bResuming &= !bStickLost;
	// Les manches vont au drone en vol, au menu pendant une pause.
	const uint32 Owner = IsPaused() && !bResuming ? DS_OWNER_MENU : DS_OWNER_DRONE;
	if (bResuming && (!Radio.connected || (Radio.owner == DS_OWNER_DRONE && !Radio.owner_pending)) && Check(Api->set_paused(Session, false)))
	{
		bResuming = false;
	}
	const double Now = FPlatformTime::Seconds();
	if (Radio.connected && Radio.owner != Owner && !Radio.owner_pending && Now > NextOwnerRequest)
	{
		Api->set_input_owner(Session, Owner);
		NextOwnerRequest = Now + 0.25;
	}
}

FString UDroneSimSubsystem::GetMessage() const
{
	return FPlatformTime::Seconds() < MessageEnd ? Message : Failure;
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
		bStickLost = false;
		Check(DroneSim::Api()->reset(Session, 0));
	}
}

void UDroneSimSubsystem::TogglePause()
{
	SetPaused(!IsPaused() || bResuming);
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

FString UDroneSimSubsystem::LastError() const
{
	char Text[512] = {};
	DroneSim::Api()->last_error(Session, Text, sizeof(Text));
	return UTF8_TO_TCHAR(Text);
}

bool UDroneSimSubsystem::Check(int32 Code)
{
	if (Code != DS_OK)
	{
		Say(LastError(), 10);
	}
	return Code == DS_OK;
}

bool UDroneSimSubsystem::Require(int32 Code)
{
	return Code == DS_OK || Fail(LastError());
}

bool UDroneSimSubsystem::Fail(const FString& Why)
{
	if (!HasFailed())
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ECHEC %s"), *Why);
		Failure = Why.IsEmpty() ? FString(TEXT("Erreur inconnue")) : Why;
	}
	return false;
}

void UDroneSimSubsystem::Say(const FString& Text, double Seconds)
{
	UE_LOG(LogDroneSim, Display, TEXT("%s"), *Text);
	Message = Text;
	MessageEnd = FPlatformTime::Seconds() + Seconds;
}
