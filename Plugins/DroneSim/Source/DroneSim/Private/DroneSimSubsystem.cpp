// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimSubsystem.h"
#include "DroneRivals.h"

#include "Async/Async.h"
#include "DroneFall.h"
#include "DroneMap.h"
#include "DronePawn.h"
#include "DroneSimBench.h"
#include "DroneSimConvert.h"
#include "DroneSimTexts.h"
#include "DroneTestOptions.h"
#include "DroneWeather.h"
#include "DroneWorld.h"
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
/** Décompte avant la reprise d'un vol, en secondes [supposé]. */
constexpr double ResumeDelay = 3;
/** Un seul joueur par compte. */
constexpr const char* PlayerProfile = "joueur";
const TCHAR* const BasePrefix = TEXT("etherfpv.base/");

FString BetaflightProgram()
{
	return DroneSim::GameFile(DroneSim::EGameFile::Betaflight);
}

/** Vol ou mesure sans pilote : le jeu donne lui-même les commandes et ne demande aucune radio,
 * qu'il prendrait sinon à un autre essai de la machine. */
bool FliesAlone()
{
	return DRONE_TEST_FLAG("DroneDemo") || DRONE_TEST_FLAG("DroneRendu") || DRONE_TEST_FLAG("DroneLatence");
}

/** Dossier des fichiers écrits pendant un vol. Un vol d'essai donne le sien par -DroneDossier= :
 * plusieurs jeux lancés ensemble n'écrivent alors jamais dans le même. */
FString FlightFolder(const TCHAR* Name)
{
	FString Own;
	return DRONE_TEST_VALUE("DroneDossier=", Own) && !Own.IsEmpty() ? Own / Name : FPaths::ConvertRelativePathToFull(FPaths::ProjectSavedDir() / TEXT("DroneSim") / Name);
}

/** Chaque drone garde ses propres réglages Betaflight. L'atelier écrit dans le dossier d'un montage : même règle que `open_workshop`. */
FString BetaflightFolder(const FString& Drone)
{
	const FString Name = Drone.StartsWith(BasePrefix) ? Drone.Mid(FCString::Strlen(BasePrefix)) : Drone;
	return FlightFolder(TEXT("betaflight")) + (FString(BasePrefix) + Name == DroneSim::DefaultDrone ? FString() : TEXT("-") + Name);
}

/** Voies calculées ici : jamais classées, sauf un vol d'essai qui le demande. Le jeu livré ne connaît pas cette option. */
uint32 CallerSource()
{
	return FliesAlone() && DRONE_TEST_FLAG("DroneEssaiClasse") ? DS_INPUT_TEST_RADIO : DS_INPUT_CALLER;
}

/** Une option qui vole directement. */
bool FliesAtOnce()
{
	const TCHAR* Line = FCommandLine::Get();
	FString Value;
	for (const TCHAR* Name : { TEXT("DroneCarte="), TEXT("DroneModele="), TEXT("DroneMeteo=") })
	{
		if (FParse::Value(Line, Name, Value))
		{
			return true;
		}
	}
	return FliesAlone();
}

/** Records et fantômes du joueur. Vide pour un vol automatique qui n'en donne pas : un essai n'écrit jamais dans les siens. */
FString ProfileFolder()
{
	FString Own;
	if (DRONE_TEST_VALUE("DroneProfil=", Own) || FliesAlone())
	{
		return Own;
	}
	Own = FPlatformMisc::GetEnvironmentVariable(TEXT("XDG_DATA_HOME"));
	return (Own.IsEmpty() ? FPlatformMisc::GetEnvironmentVariable(TEXT("HOME")) / TEXT(".local/share") : Own) / TEXT("drone-simul");
}

/** Vide : la base seule. */
FString ExtensionsFolder()
{
	const FString Folder = ProfileFolder();
	return Folder.IsEmpty() ? Folder : Folder / TEXT("extensions");
}

/** Base, extensions et atelier du joueur ; vide : la base seule. Attend le disque. Tout thread. */
FDroneLibrary ReadLibrary(const FString& Player)
{
	const DsApi* Api = DroneSim::Api();
	FDroneLibrary Out;
	const double Start = FPlatformTime::Seconds();
	char Why[512] = {};
	const FTCHARToUTF8 Extensions(*(Player / TEXT("extensions"))), Root(*Player);
	const bool bPlayer = !Player.IsEmpty();
	if (Api->open_player_library(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), bPlayer ? (const char*)Extensions.Get() : nullptr, bPlayer ? (const char*)Root.Get() : nullptr, &Out.Catalog, Why, sizeof(Why)) != DS_OK)
	{
		UE_LOG(LogDroneSim, Error, TEXT("Contenu du jeu refusé : %s"), UTF8_TO_TCHAR(Why));
		return Out;
	}
	Out.Contents = DroneSim::ReadContents(*Out.Catalog);
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CATALOGUE contenus=%d ms=%.2f"), Out.Contents.Num(), 1000 * (FPlatformTime::Seconds() - Start));
	for (const FDroneContent& One : Out.Contents)
	{
		UE_CLOG(One.State != EDroneContentState::Available, LogDroneSim, Warning, TEXT("%s : %s"), *One.Id, *One.Problem);
	}
	DsExtensionsView View = {};
	Api->catalog_extensions(Out.Catalog, &View);
	for (const DsExtension& One : MakeArrayView(View.extensions, View.count))
	{
		UE_CLOG(One.state != DS_CONTENT_AVAILABLE, LogDroneSim, Warning, TEXT("Extension %s : %s"), UTF8_TO_TCHAR(One.id), UTF8_TO_TCHAR(One.problem));
	}
	return Out;
}

/** Attend le disque. Tout thread, tant que le catalogue reste ouvert. */
FDroneRecords ReadBest(const DsCatalog* Catalog, const FString& Folder, const FDroneFlightChoice& Choice)
{
	const DsApi* Api = DroneSim::Api();
	FDroneRecords Out;
	FDroneReadMap Read = FDroneReadMap::Read(Choice.Map, Catalog);
	DsPackageView View = {};
	if (!Read.Package || Api->package_view(Read.Package, &View) != DS_OK)
	{
		// Le vol dira pourquoi au pilote : ici, la cause va au journal.
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_RECORDS carte refusée, %s : %s"), *Choice.Map, *Read.Error);
		Out.Error = DroneSim::Said(TEXT("refus.carte_courte"), DroneSim::IsEnglish());
		Read.Close();
		return Out;
	}
	Out.bHasCourse = View.map.laps > 0 && View.map.pass_count > 1;
	Read.Close();
	const FTCHARToUTF8 Drone(*Choice.Drone), Map(*Choice.Map), Weather(*Choice.Weather), Mode(*Choice.Mode), World(*Choice.World), Root(*Folder);
	const char* Planet = Choice.World.IsEmpty() ? nullptr : (const char*)World.Get();
	DsVehicle Vehicle = {};
	if (DsSession* Reader = nullptr; Api->create(nullptr, &Reader) == DS_OK)
	{
		if ((!Planet || Api->load_world(Reader, Catalog, Planet) == DS_OK) && Api->choose_vehicle(Reader, 0, Catalog, (const char*)Drone.Get()) == DS_OK && Api->get_vehicle(Reader, 0, &Vehicle) == DS_OK)
		{
			Out.bCanBeDamaged = Vehicle.can_be_damaged != 0;
		}
		Api->destroy(Reader);
	}
	DsRecordQuery Query = {};
	Query.mode = (const char*)Mode.Get();
	Query.map = (const char*)Map.Get();
	Query.drone = (const char*)Drone.Get();
	Query.weather = Choice.Weather.IsEmpty() ? nullptr : (const char*)Weather.Get();
	Query.world = Planet;
	Query.damage = Out.bCanBeDamaged ? Choice.Damage : DS_DAMAGE_OFF;
	auto Ask = [&](const char* Where)
	{
		DsOutlook Outlook = {};
		char Why[512] = {};
		const bool bAsked = Api->outlook(Catalog, Where, PlayerProfile, &Query, &Outlook, Why, sizeof(Why)) == DS_OK;
		UE_CLOG(!bAsked, LogDroneSim, Warning, TEXT("DRONESIM_RECORDS %s"), UTF8_TO_TCHAR(Why));
		return Outlook;
	};
	const DsOutlook Seen = Ask(nullptr);
	Out.bWallWind = Seen.obstacles == DS_OBSTACLES_FELT;
	Out.bTooBig = Seen.too_big != 0;
	if (!Out.bHasCourse || Folder.IsEmpty())
	{
		return Out;
	}
	// Une maison abrite du vent, et seul le décor construit le sait. La carte est la même :
	// ses records n'existent que d'un côté.
	for (const double Shelter : { 0.0, 1.0 })
	{
		Query.shelter = Shelter;
		DsRecord Found[4] = {};
		uint32_t Count = 0;
		char Why[512] = {};
		const bool bRead = Api->records_get(Catalog, (const char*)Root.Get(), PlayerProfile, &Query, Found, &Count, Why, sizeof(Why)) == DS_OK;
		// Sans échec, ce sont des notes : une fiche mise de côté, par exemple.
		UE_CLOG(Why[0] != 0, LogDroneSim, Warning, TEXT("DRONESIM_RECORDS %s"), UTF8_TO_TCHAR(Why));
		if (!bRead)
		{
			Out.Error = DroneSim::Said(TEXT("record.illisible"), DroneSim::IsEnglish());
			return Out;
		}
		for (uint32 i = 0; i < Count; ++i)
		{
			if (Found[i].lap_ns > 0)
			{
				Out.Best.Add({ Found[i].lap_ns, Found[i].flight == DS_FLIGHT_ASSISTED, Found[i].device == DS_DEVICE_GAMEPAD });
			}
		}
		if (Count > 0)
		{
			return Out;
		}
		Out.bOtherMap |= Ask((const char*)Root.Get()).other_map != 0;
	}
	return Out;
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
	return GameFile(EGameFile::Base);
}

TArray<FDroneContent> DroneSim::ReadContents(const DsCatalog& Catalog)
{
	TArray<FDroneContent> Contents;
	DsCatalogView View = {};
	Api()->catalog_view(&Catalog, &View);
	// Seule une session sait lire une météo.
	DsSession* Reader = nullptr;
	Api()->create(nullptr, &Reader);
	for (const DsContent& One : MakeArrayView(View.contents, View.count))
	{
		FDroneContent& New = Contents.Add_GetRef({ UTF8_TO_TCHAR(One.id), UTF8_TO_TCHAR(One.kind), UTF8_TO_TCHAR(One.title_fr), UTF8_TO_TCHAR(One.title_en),
			UTF8_TO_TCHAR(One.version),
			One.state == DS_CONTENT_AVAILABLE ? EDroneContentState::Available : One.state == DS_CONTENT_MISSING ? EDroneContentState::Missing : EDroneContentState::Refused, UTF8_TO_TCHAR(One.problem), One.calibrated != 0 });
		for (uint32 k = 0; k < One.look_count; ++k)
		{
			New.Looks.Add(UTF8_TO_TCHAR(One.looks[k]));
		}
		New.Drone = UTF8_TO_TCHAR(One.drone);
		New.bCommunity = One.community != 0;
		New.bCheckFailed = One.check == DS_CHECK_FAILED;
		if (New.Kind != TEXT("weather") || New.State != EDroneContentState::Available)
		{
			continue;
		}
		DsWeather Weather = {};
		if (Reader && Api()->load_weather(Reader, &Catalog, One.id, nullptr, 0) == DS_OK && Api()->get_weather(Reader, &Weather) == DS_OK)
		{
			New.Wind = Weather.wind_mps;
			New.Gust = Weather.gust_mps;
			New.Visibility = Weather.visibility_m;
			New.Density = Weather.rho;
			New.Precipitation = Weather.precipitation;
			New.PrecipitationRate = Weather.precipitation_mm_h;
			New.bOwnSky = Weather.has_sun || Weather.has_cloud_cover;
		}
		else
		{
			char Why[512] = {};
			Api()->last_error(Reader, Why, sizeof(Why));
			New.State = EDroneContentState::Refused;
			New.Problem = UTF8_TO_TCHAR(Why);
		}
	}
	Api()->destroy(Reader);
	for (FDroneContent& One : Contents)
	{
		if (One.State != EDroneContentState::Available)
		{
			continue;
		}
		if (One.Kind == TEXT("drone"))
		{
			DsVehicle Vehicle;
			One.EarthProblem = EarthProblem(Catalog, One.Id, Vehicle);
			One.Mass = Vehicle.mass_kg;
			One.Cells = (int32)Vehicle.cells;
			One.Width = Vehicle.diameter_m;
		}
		else if (One.Kind == TEXT("world") && !ReadWorld(Catalog, One.Id, One.World, One.Problem))
		{
			One.State = EDroneContentState::Refused;
		}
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
		return;
	}
	if (const FString Folder = ExtensionsFolder(); !Folder.IsEmpty())
	{
		char Why[1024] = {};
		Api->clean_extensions(TCHAR_TO_UTF8(*Folder), Why, sizeof(Why));
		Leftover = UTF8_TO_TCHAR(Why);
		if (!Leftover.IsEmpty())
		{
			UE_LOG(LogDroneSim, Warning, TEXT("Extensions : %s"), *Leftover);
		}
	}
	UseLibrary(ReadLibrary(ProfileFolder()));
}

void UDroneSimSubsystem::UseLibrary(FDroneLibrary&& New)
{
	if (Catalog)
	{
		DroneSim::Api()->close_catalog(Catalog);
	}
	Catalog = New.Catalog;
	Contents = MoveTemp(New.Contents);
	bBadCatalog = !Catalog;
	++ContentsNumber;
}

FString UDroneSimSubsystem::GetCatalogError() const
{
	const bool bEnglish = DroneSim::IsEnglish();
	return bBadCatalog ? DroneSim::Said(TEXT("refus.contenu"), bEnglish, { { TEXT("conseil"), DroneSim::Said(TEXT("module.reinstaller"), bEnglish) } }) : DroneSim::LoadError();
}

bool UDroneSimSubsystem::ReopenContents()
{
	if (!DroneSim::Api())
	{
		return true;
	}
	TakeContents();
	if (Fresh || IsCatalogRead() || Session || (Step != EDroneFlightStep::Idle && Step != EDroneFlightStep::Failed))
	{
		return false;
	}
	ForgetReadings();
	UseLibrary(ReadLibrary(ProfileFolder()));
	return true;
}

bool UDroneSimSubsystem::IsCatalogRead() const
{
	return (ReadingRecords.IsValid() && !ReadingRecords.IsReady()) || (Tuning.IsValid() && !Tuning.IsReady()) || (Benching.IsValid() && !Benching.IsReady()) || (Closing.IsValid() && !Closing.IsReady()) || (LessonReader && LessonReader->IsReading());
}

void UDroneSimSubsystem::ForgetReadings()
{
	ReadingRecords.Reset();
	RecordsFor.Reset();
	LessonReader = MakeUnique<FDroneLessonReader>();
}

int32 UDroneSimSubsystem::TakeContents()
{
	// Un vol demandé n'a encore rien pris au catalogue tant que sa carte ne se lit pas.
	const bool bFree = !Session && (Step == EDroneFlightStep::Idle || Step == EDroneFlightStep::Failed || (Step == EDroneFlightStep::Reading && !Reading.IsValid()));
	if (Fresh && bFree && !IsCatalogRead())
	{
		// Refusé, l'ancien sert encore.
		if (Fresh->Catalog)
		{
			ForgetReadings();
			UseLibrary(MoveTemp(*Fresh));
		}
		Fresh.Reset();
	}
	return ContentsNumber;
}

TUniquePtr<FDroneSimWorkshop> UDroneSimSubsystem::OpenWorkshop(FString& OutError)
{
	if (Closing.IsValid() && !Closing.IsReady())
	{
		return nullptr;
	}
	const FString Folder = ProfileFolder();
	if (Session || Folder.IsEmpty())
	{
		OutError = DroneSim::Said(Session ? TEXT("refus.occupe") : TEXT("refus.dossier"), DroneSim::IsEnglish());
		return nullptr;
	}
	return FDroneSimWorkshop::Open(Folder, DroneSim::GameFile(DroneSim::EGameFile::Headless), BetaflightProgram(), BetaflightFolder(DroneSim::DefaultDrone), OutError);
}

void UDroneSimSubsystem::CloseWorkshop(TUniquePtr<FDroneSimWorkshop> Workshop)
{
	Workshop->Do(FDroneSimWorkshop::EAction::Stop);
	if (!Workshop->HasWritten())
	{
		// Rien n'a changé : la bibliothèque sert encore, et une relecture déjà demandée aussi.
		Closing = Async(EAsyncExecution::Thread, [Before = MoveTemp(Closing), Shop = MoveTemp(Workshop)]() mutable
			{
				if (Before.IsValid())
				{
					Before.Wait();
				}
				Shop.Reset();
			});
		return;
	}
	TSharedPtr<FDroneLibrary> Unused = MoveTemp(Fresh);
	Fresh = MakeShared<FDroneLibrary>();
	Closing = Async(EAsyncExecution::Thread, [Before = MoveTemp(Closing), Old = MoveTemp(Unused), Shop = MoveTemp(Workshop), New = Fresh, Player = ProfileFolder()]() mutable
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			if (Old && Old->Catalog)
			{
				DroneSim::Api()->close_catalog(Old->Catalog);
			}
			// Jusqu'à 0,2 s pendant un calcul [Mesuré].
			Shop.Reset();
			*New = ReadLibrary(Player);
		});
}

int32 UDroneSimSubsystem::ReadPrepared(const FString& Drone, const FString& World) const
{
	// Les menus comptent sur cet ordre, sans voir l'interface C.
	static_assert(DS_PREPARED_NEVER == 0 && DS_PREPARED_READY == 1 && DS_PREPARED_CHANGED == 2 && DS_PREPARED_DAMAGED == 3 && DS_PREPARED_UNKNOWN == 4);
	uint32 Out = 0;
	return Catalog && DroneSim::Api()->drone_prepared(Catalog, TCHAR_TO_UTF8(*Drone), World.IsEmpty() ? nullptr : TCHAR_TO_UTF8(*World), TCHAR_TO_UTF8(*BetaflightFolder(Drone)), &Out) == DS_OK ? (int32)Out : INDEX_NONE;
}

FString UDroneSimSubsystem::GetPlayerFolder() const
{
	return ProfileFolder();
}

void UDroneSimSubsystem::MarkRefused(const TCHAR* Kind, const FString& Id, const FString& Why)
{
	const FString Full = DroneSim::FullId(Id);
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
	if (ReadingRecords.IsValid())
	{
		// Elle lit encore le catalogue.
		ReadingRecords.Wait();
	}
	if (Tuning.IsValid())
	{
		Tuning.Wait();
	}
	if (Benching.IsValid())
	{
		Benching.Wait();
	}
	LessonReader.Reset();
	if (Fresh && Fresh->Catalog)
	{
		DroneSim::Api()->close_catalog(Fresh->Catalog);
	}
	Fresh.Reset();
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

bool UDroneSimSubsystem::ReadyToTune(FString& OutError)
{
	if (Session || !Catalog)
	{
		OutError = Session ? DroneSim::Said(TEXT("refus.occupe"), DroneSim::IsEnglish()) : GetCatalogError();
		return false;
	}
	TakeContents();
	if (Fresh)
	{
		// Au sortir de l'atelier, le drone à régler peut n'être que dans le catalogue qui se relit.
		WaitClosed();
		TakeContents();
	}
	return true;
}

TFunction<void(const TSharedFuture<void>&)> UDroneSimSubsystem::AfterTuning()
{
	return [This = TWeakObjectPtr<UDroneSimSubsystem>(this)](const TSharedFuture<void>& End)
	{
		if (UDroneSimSubsystem* Sim = This.Get(); Sim && Sim->Catalog)
		{
			// L'atelier a pu se fermer entre-temps : son thread remplit encore `Fresh`.
			Sim->Closing = Async(EAsyncExecution::Thread, [Before = Sim->Closing, End]
				{
					if (Before.IsValid())
					{
						Before.Wait();
					}
					End.Wait();
				});
		}
		else
		{
			End.Wait();
		}
	};
}

TUniquePtr<FDroneSimTuner> UDroneSimSubsystem::OpenTuner(const FString& Drone, const FString& World, FString& OutError)
{
	if (!ReadyToTune(OutError))
	{
		return nullptr;
	}
	// Un vol qui se ferme tient encore les ports de Betaflight ; ces réglages aussi, ensuite. Sinon, personne n'attend sur le thread du jeu.
	TUniquePtr<FDroneSimTuner> Out = FDroneSimTuner::Open(Catalog, Drone, World, BetaflightProgram(), BetaflightFolder(Drone), Closing, AfterTuning());
	Tuning = Out->GetOpening();
	return Out;
}

TUniquePtr<FDroneSimBench> UDroneSimSubsystem::OpenBench(const FString& Drone, const FString& World, const FString& Device, FString& OutError)
{
	if (!ReadyToTune(OutError))
	{
		return nullptr;
	}
	TUniquePtr<FDroneSimBench> Out = FDroneSimBench::Open({ Catalog, Drone, World, Device, BetaflightProgram(), BetaflightFolder(Drone), CalibrationFolder() }, Closing, AfterTuning());
	Benching = Out->GetOpening();
	return Out;
}

const FDroneRecords* UDroneSimSubsystem::ReadRecords(const FDroneFlightChoice& Choice)
{
	TakeContents();
	if (!Catalog || Fresh)
	{
		return nullptr;
	}
	if (ReadingRecords.IsValid() && ReadingRecords.IsReady())
	{
		Records = ReadingRecords.Consume();
	}
	if (ReadingRecords.IsValid())
	{
		return nullptr;
	}
	if (RecordsFor == Choice)
	{
		return &Records;
	}
	// Un vol qui se ferme écrit encore son dernier tour.
	if (!Closing.IsValid() || Closing.IsReady())
	{
		RecordsFor = Choice;
		ReadingRecords = Async(EAsyncExecution::Thread, [Choice, Read = Catalog, Folder = ProfileFolder()] { return ReadBest(Read, Folder, Choice); });
	}
	return nullptr;
}

const TArray<FDroneLesson>* UDroneSimSubsystem::ReadLessons()
{
	// Un vol qui se ferme écrit encore son dernier essai.
	const bool bBusy = Session || (Closing.IsValid() && !Closing.IsReady());
	return Catalog && LessonReader && !bBusy ? LessonReader->Get(*Catalog, ProfileFolder(), PlayerProfile) : nullptr;
}

void UDroneSimSubsystem::Fly(const FDroneFlightChoice& Choice, const FDroneFlightView& View)
{
	if (!Catalog || (Step != EDroneFlightStep::Idle && Step != EDroneFlightStep::Failed))
	{
		return;
	}
	Failure.Reset();
	Wanted = { Choice, View };
	Step = EDroneFlightStep::Reading;
	LastAdvance = LongestFreeze = 0;
	ReadMap();
}

void UDroneSimSubsystem::ReadMap()
{
	// Le drone vient peut-être de l'atelier : attendre la liste où il est.
	TakeContents();
	if (!Fresh)
	{
		Reading = Async(EAsyncExecution::Thread, [Map = Wanted.Choice.Map, Read = Catalog] { return FDroneReadMap::Read(Map, Read); });
	}
}

void UDroneSimSubsystem::Leave()
{
	StopFlight();
	if (Reading.IsValid() || Wanted.Read.Package)
	{
		Closing = Async(EAsyncExecution::Thread, [Before = Closing, Late = MoveTemp(Reading), Map = TakeMap()]() mutable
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
			}).Share();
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
	if (Step == EDroneFlightStep::Reading && !Reading.IsValid())
	{
		ReadMap();
	}
	else if (Step == EDroneFlightStep::Reading && Reading.IsReady() && (!Closing.IsValid() || Closing.IsReady()))
	{
		Wanted.Read = Reading.Consume();
		if (Wanted.Read.Package)
		{
			DsPackageView View = {};
			FDroneContent* Map = Contents.FindByPredicate([&](const FDroneContent& C) { return C.Id.Equals(Wanted.Choice.Map, ESearchCase::CaseSensitive); });
			if (Map && DroneSim::Api()->package_view(Wanted.Read.Package, &View) == DS_OK)
			{
				Map->bValidated = View.validated != 0;
			}
			Step = EDroneFlightStep::Building;
			OpenLevel();
		}
		else
		{
			MarkRefused(TEXT("map"), Wanted.Choice.Map, Wanted.Read.Error);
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
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_VENT drone=%.1f"), Wind.Size());
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CHARGEMENT image_figee_ms=%.0f"), 1000 * LongestFreeze);
	}
	return Step;
}

void UDroneSimSubsystem::StartChosen()
{
	if (Step == EDroneFlightStep::Building)
	{
		Step = EDroneFlightStep::Starting;
		StartFlight(Wanted.Choice.Drone);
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
		return IsMenu() ? FString() : Said(TEXT("geste.manette"));
	}
	if (ResumeAt > 0)
	{
		return Said(TEXT("geste.reprise"), { { TEXT("secondes"), FString::FromInt(FMath::Max(1, FMath::CeilToInt32(ResumeAt - FPlatformTime::Seconds()))) } });
	}
	if (!Session || !Radio.connected || Radio.owner == DS_OWNER_DRONE || (IsPaused() && !bResuming))
	{
		return FString();
	}
	auto Do = [this](const TCHAR* Key)
	{
		const FString Text = Said(Key);
		return IsMenu() ? Said(TEXT("geste.menu"), { { TEXT("geste"), Text } }) : Text;
	};
	if (bResuming)
	{
		switch (Radio.resume_block)
		{
		case DS_RESUME_THROTTLE:
			return Do(TEXT("geste.gaz"));
		case DS_RESUME_ARM_SWITCH:
			return Do(TEXT("geste.baisser"));
		case DS_RESUME_STICKS:
			return Do(TEXT("geste.centrer"));
		default:
			break;
		}
		if (Radio.resume_disarms)
		{
			return Do(TEXT("geste.lever"));
		}
	}
	switch (Radio.owner_refusal)
	{
	case DS_REFUSAL_THROTTLE:
		return Do(TEXT("geste.gaz"));
	case DS_REFUSAL_ARM_SWITCH:
		return Do(TEXT("geste.baisser"));
	default:
		return FString();
	}
}

FString UDroneSimSubsystem::GetNotice() const
{
	TArray<FString> All;
	if (!MapNotice.IsEmpty())
	{
		All.Add(MapNotice);
	}
	if (const FDroneContent* World = FindOtherWorld())
	{
		All.Add(Said(TEXT("note.monde"), { { TEXT("nom"), TitleOf(*World) } }));
	}
	if (!bCalibrated)
	{
		All.Add(Said(TEXT("note.drone")));
	}
	if (bPortsOpen)
	{
		All.Add(Said(TEXT("note.ports")));
	}
	if (bTurbulent)
	{
		All.Add(Said(TEXT("note.turbulence")));
	}
	return FString::Join(All, TEXT("   "));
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
		Closing = {};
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
	Closing = Async(EAsyncExecution::Thread, [Before = Closing, Old = Session]
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			DroneSim::Api()->destroy(Old);
		}).Share();
	Session = nullptr;
	RecordsFor.Reset();
	Lesson = {};
	if (LessonReader)
	{
		LessonReader->Forget();
	}
	State = {};
	Vehicle = {};
	Radio = {};
	PausePresses = RespawnPresses = {};
	bPauseAsked = false;
	bHasState = bHasGame = bHasRace = bHasDuel = false;
	RaceNewsEnd = BeamEnd[0] = BeamEnd[1] = 0;
	Game = {};
	Lap = {};
	Respawns = 0;
	Gates = Crossings = Impacts = 0;
	Source = DS_INPUT_NONE;
	NextOwnerRequest = 0;
	MapNotice.Reset();
	bPortsOpen = false;
	WeatherText.Reset();
	FallText.Reset();
	bWindPending = bWallWind = false;
	bTurbulent = false;
	Wind = FVector::ZeroVector;
	bResuming = bStickLost = false;
	ResumeAt = 0;
	FirstGateHeight = 1.5;
	StartHeight = 0;
}

void UDroneSimSubsystem::StartFlight(const FString& Drone)
{
	if (Session)
	{
		return;
	}
	Failure.Reset();
	Message.Reset();
	bWorldSettingsKept = false;
	if (!Catalog)
	{
		Fail(GetCatalogError());
		return;
	}
	WaitClosed();
	const DsApi* Api = DroneSim::Api();
	if (Api->create(TCHAR_TO_UTF8(*CalibrationFolder()), &Session) != DS_OK)
	{
		Session = nullptr;
		Fail(Said(TEXT("refus.ouverture")));
		return;
	}
	const double Start = FPlatformTime::Seconds();
	const FString& World = Wanted.Choice.World;
	int32 Code = World.IsEmpty() ? DS_OK : Api->load_world(Session, Catalog, TCHAR_TO_UTF8(*World));
	FString Why;
	if (Code != DS_OK)
	{
		Why = Refusal(Code, TEXT("refus.monde"), World);
		MarkRefused(TEXT("world"), World, Why);
	}
	else
	{
		// Hors de la Terre, la bibliothèque refuse tout autre drone que celui du monde.
		Code = Api->choose_vehicle(Session, 0, Catalog, TCHAR_TO_UTF8(*Drone));
		Why = Code == DS_OK ? FString() : Refusal(Code, TEXT("refus.drone"), Drone);
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DRONE choix=%s monde=%s ms=%.2f"), *Drone, World.IsEmpty() ? TEXT("terre") : *World, 1000 * (FPlatformTime::Seconds() - Start));
	// Refusé par un monde, il vole encore sur Terre.
	if (Code != DS_OK && World.IsEmpty())
	{
		MarkRefused(TEXT("drone"), Drone, Why);
	}
	Model = Drone;
	const FDroneContent* Known = Contents.FindByPredicate([&](const FDroneContent& C)
		{ return C.Kind == TEXT("drone") && (C.Id.Equals(Drone, ESearchCase::CaseSensitive) || C.Id.Equals(FString(BasePrefix) + Drone, ESearchCase::CaseSensitive)); });
	bCalibrated = Known && Known->bCalibrated;
	Model.RemoveFromStart(BasePrefix, ESearchCase::CaseSensitive);
	// La suite dans HandleEvent, quand le décor est prêt.
	if ((Code != DS_OK && !Fail(Why)) || !Require(Api->get_vehicle(Session, 0, &Vehicle)) || !LoadLevel())
	{
		StopFlight();
		return;
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_MASSE g=%.0f"), 1000 * Vehicle.mass_kg);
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
			return Fail(Said(TEXT("refus.carte_changee"), { { TEXT("nom"), Added->GetName() } }));
		}
		MapNotice = View->validated ? FString() : Said(TEXT("note.carte"));
		StartHeight = View->map.start_m[2];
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
		return Fail(Said(TEXT("refus.carte"), { { TEXT("nom"), Error } }));
	}
	TArray<uint8> Scene, Course;
	for (const auto& [Name, Bytes] : { TPair<const TCHAR*, TArray<uint8>*>(TEXT("decor.dscol"), &Scene), TPair<const TCHAR*, TArray<uint8>*>(TEXT("course.json"), &Course) })
	{
		if (!FFileHelper::LoadFileToArray(*Bytes, *(Folder / Name)))
		{
			UE_LOG(LogDroneSim, Error, TEXT("Carte illisible : %s"), *(Folder / Name));
			return Fail(Said(TEXT("refus.carte_illisible")));
		}
	}
	return Require(Api->load_map(Session, Scene.GetData(), Scene.Num(), Course.GetData(), Course.Num(), nullptr, &Request));
}

FString UDroneSimSubsystem::GetWeatherChoice() const
{
	FString Id = Wanted.Choice.Weather;
	if (!IsMenu())
	{
		FParse::Value(FCommandLine::Get(), TEXT("DroneMeteo="), Id, /*bShouldStopOnSeparator=*/false);
	}
	return Id;
}

FString UDroneSimSubsystem::GetMapChoice() const
{
	FString Id = Wanted.Choice.Map;
	if (!IsMenu())
	{
		FParse::Value(FCommandLine::Get(), TEXT("DroneCarte="), Id, /*bShouldStopOnSeparator=*/false);
	}
	return Id;
}

const FDroneContent* UDroneSimSubsystem::FindOtherWorld() const
{
	const FString& Id = Wanted.Choice.World;
	return Id.IsEmpty() ? nullptr : Contents.FindByPredicate([&](const FDroneContent& C) { return C.Kind == TEXT("world") && C.Id.Equals(Id, ESearchCase::CaseSensitive); });
}

FDroneFlightView UDroneSimSubsystem::GetFlightView() const
{
	FDroneFlightView View = Wanted.View;
	if (!IsMenu())
	{
		DRONE_TEST_VALUE("DroneAmbiance=", View.Look);
		View.bManga |= DRONE_TEST_FLAG("DroneManga");
		View.bEnglish |= DRONE_TEST_FLAG("DroneAnglais");
	}
	// Le style manga peint le ciel de la Terre.
	View.bManga &= !FindOtherWorld();
	return View;
}

bool UDroneSimSubsystem::ReadWeather(const FString& Id, DsWeather& Out) const
{
	const DsApi* Api = DroneSim::Api();
	DsSession* Reader = nullptr;
	if (!Catalog || Api->create(nullptr, &Reader) != DS_OK)
	{
		return false;
	}
	const bool bRead = Api->load_weather(Reader, Catalog, TCHAR_TO_UTF8(*Id), nullptr, 0) == DS_OK && Api->get_weather(Reader, &Out) == DS_OK;
	Api->destroy(Reader);
	return bRead;
}

bool UDroneSimSubsystem::LoadWeather()
{
	const FString Id = GetWeatherChoice();
	if (Id.IsEmpty())
	{
		return true;
	}
	const DsApi* Api = DroneSim::Api();
	uint64 Seed = 0;
	const bool bSeed = DRONE_TEST_VALUE("DroneGraine=", Seed);
	// Même taille, mais deux types pour le compilateur.
	const uint64_t Given = Seed;
	const TActorIterator<ADroneGeneratedMap> Map(GetWorld());
	const bool bIndoors = Map && Map->IsIndoors();
	const int32 Code = Api->load_weather(Session, Catalog, TCHAR_TO_UTF8(*Id), bSeed ? &Given : nullptr, bIndoors);
	if (Code != DS_OK)
	{
		const FString Why = Refusal(Code, TEXT("refus.meteo"), Id);
		MarkRefused(TEXT("weather"), Id, Why);
		return Fail(Why);
	}
	return ReadWind();
}

bool UDroneSimSubsystem::ReadWind()
{
	const FString Id = GetWeatherChoice();
	if (Id.IsEmpty())
	{
		return true;
	}
	DsWeather Weather = {};
	if (!Require(DroneSim::Api()->get_weather(Session, &Weather)))
	{
		return false;
	}
	bWindPending = Weather.obstacles == DS_OBSTACLES_PENDING;
	if (bWindPending)
	{
		return true;
	}
	bWallWind = Weather.obstacles == DS_OBSTACLES_FELT;
	// Dans une maison fermée, ni vent ni pluie : rien à dire. Sur un autre monde, rien ne tombe.
	FallText = Weather.closed || FindOtherWorld() ? FString() : DroneSim::FallText(Weather, GetFlightView().bEnglish);
	WeatherText = DroneSim::WindText(Weather, GetFlightView().bEnglish);
	bTurbulent = !Weather.closed && Weather.gust_mps > 0 && Weather.turbulence > 0;
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_METEO choix=%s graine=%llu vent=%.1f rafale=%.1f air=%.3f visibilite=%.0f abri=%.0f murs=%d ferme=%d texte=%s"), *Id, Weather.seed, Weather.wind_mps, Weather.gust_mps, Weather.rho, Weather.visibility_m, Weather.shelter, bWallWind, Weather.closed, *WeatherText);
	return true;
}

bool UDroneSimSubsystem::OpenProfile()
{
	const FString Folder = ProfileFolder();
	if (!Folder.IsEmpty())
	{
		if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map)
		{
			Check(DroneSim::Api()->note_map(Session, TCHAR_TO_UTF8(*GetMapChoice())), TEXT("refus.profil"));
		}
		// Refusé : expliqué au pilote, et le vol part sans records.
		Check(DroneSim::Api()->open_profile(Session, TCHAR_TO_UTF8(*Folder), PlayerProfile), TEXT("refus.profil"));
		Check(DroneSim::Api()->note_view(Session, GetFlightView().bManga ? "manga" : "realistic", TCHAR_TO_UTF8(*ShownLook)), TEXT("refus.profil"));
	}
	return true;
}

bool UDroneSimSubsystem::LoadMode()
{
	FString Id = Wanted.Choice.Mode;
	if (!IsMenu())
	{
		FParse::Value(FCommandLine::Get(), TEXT("DroneMode="), Id, /*bShouldStopOnSeparator=*/false);
	}
	if (Id.IsEmpty())
	{
		Id = FString(BasePrefix) + TEXT("vol-libre");
	}
	const int32 Code = DroneSim::Api()->load_mode(Session, Catalog, TCHAR_TO_UTF8(*Id));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_MODE choix=%s"), *Id);
	return Require(Code, TEXT("refus.mode"), Id);
}

FString UDroneSimSubsystem::GetUnrankedText(uint32 Bits) const
{
	return DroneSim::UnrankedText(Bits, GetFlightView().bEnglish);
}

TArray<FVector> UDroneSimSubsystem::SampleWind(TConstArrayView<FVector> Points) const
{
	TArray<double> Numbers;
	for (const FVector& Point : Points)
	{
		double At[3];
		DroneSim::ToMetres(Point, At);
		Numbers.Append(At, 3);
	}
	TArray<FVector> Winds;
	if (Session && DroneSim::Api()->sample_wind(Session, Numbers.GetData(), Points.Num(), SampleDelay, Numbers.GetData()) == DS_OK)
	{
		for (int32 i = 0; i < Numbers.Num(); i += 3)
		{
			Winds.Add(FVector(Numbers[i], Numbers[i + 1], Numbers[i + 2]));
		}
	}
	return Winds;
}

double UDroneSimSubsystem::GetAirSpeed() const
{
	return (FVector(State.velocity_mps[0], State.velocity_mps[1], State.velocity_mps[2]) - Wind).Size();
}

void UDroneSimSubsystem::Launch()
{
	const DsApi* Api = DroneSim::Api();
	// Vol libre sans menu : dégâts réalistes.
	const uint32 Damage = IsMenu() ? (uint32)Wanted.Choice.Damage : CallerSource() == DS_INPUT_TEST_RADIO ? DS_DAMAGE_OFF : DS_DAMAGE_REALISTIC;
	const uint32 First = FliesAlone() ? CallerSource() : DS_INPUT_RADIO;
	const bool bReady = Require(Api->choose_device(Session, TCHAR_TO_UTF8(*Options.Device)), TEXT("refus.appareil"))
		&& Require(Api->set_input_source(Session, 0, First))
		&& Require(Api->set_damage(Session, Vehicle.can_be_damaged ? Damage : DS_DAMAGE_OFF))
		&& LoadWeather()
		&& LoadMode()
		// Un duel impose l'inclinaison de la caméra.
		&& Require(Api->get_vehicle(Session, 0, &Vehicle))
		&& AddRivals(FlightFolder(TEXT("adversaire")))
		&& OpenProfile();
	if (bReady)
	{
		Source = First;
		Say(Said(Damage != DS_DAMAGE_OFF && !Vehicle.can_be_damaged ? TEXT("vol.betaflight_sans_degats") : TEXT("vol.betaflight")), 5);
		if (!bWindPending)
		{
			Start();
		}
	}
}

void UDroneSimSubsystem::Start()
{
	if (bNewWorldSettings)
	{
		bNewWorldSettings = false;
		// Refusé sur Terre, où il n'y a rien à reprendre : le vol part quand même.
		DroneSim::Api()->reset_world_settings(Session);
	}
	Require(DroneSim::Api()->start(Session, TCHAR_TO_UTF8(*BetaflightProgram()), nullptr, TCHAR_TO_UTF8(*BetaflightFolder(Model)), 1));
}

void UDroneSimSubsystem::HandleEvent(const DsEvent& Event)
{
	Lesson.Handle(Session, Event);
	// Le détail du simulateur, en français : pour le journal seulement.
	const FString Raw = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Event.text));
	if (!Raw.IsEmpty())
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_NOUVELLE genre=%u objet=%llu texte=%s"), Event.kind, Event.object, *Raw);
	}
	FString Name;
	if (Event.kind == DS_EVENT_RADIO)
	{
		// Lue plus tard dans Update : la nouvelle peut arriver avant.
		DsRadioState Found = {};
		DroneSim::Api()->get_radio_state(Session, &Found);
		Name = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Found.name));
	}
	else if (const FDroneContent* World = Event.kind == DS_EVENT_WORLD ? FindOtherWorld() : nullptr)
	{
		Name = TitleOf(*World);
	}
	const FString Text = DroneSim::EventText(Event, GetFlightView().bEnglish, Name);
	const bool bOpened = Event.kind == DS_EVENT_NETWORK && Event.object == DS_NETWORK_OPEN;
	// Un message suivant peut remplacer l'avertissement : la note, elle, reste tout le vol.
	bPortsOpen |= bOpened;
	if (!Text.IsEmpty())
	{
		// Ports ouverts au réseau : le temps de le lire et de quitter le vol.
		Say(Text, bOpened ? 15 : 5);
	}
	switch (Event.kind)
	{
	case DS_EVENT_FC_CRASHED:
	case DS_EVENT_FAILED:
	case DS_EVENT_SETTINGS:
	case DS_EVENT_REQUEST_FAILED:
		Fail(Text);
		break;
	case DS_EVENT_REQUEST_DONE:
		Launch();
		break;
	case DS_EVENT_GATE:
		++Crossings;
		if (Event.data[1] > 0)
		{
			++Gates;
			const FString Passed = Said(TEXT("vol.portique"), { { TEXT("numero"), FString::FromInt(int32(Event.object) + 1) } });
			if (bHasGame && (Game.kind == DS_MODE_RACE || Game.kind == DS_MODE_VERSUS))
			{
				// En course, l'écran montre déjà le suivant.
				UE_LOG(LogDroneSim, Display, TEXT("%s"), *Passed);
			}
			else
			{
				Say(Passed, 1.5);
			}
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
	case DS_EVENT_WORLD:
		bWorldSettingsKept |= Event.object == DS_WORLD_SETTINGS_KEPT;
		break;
	case DS_EVENT_RACE:
		HandleRace(Event, Raw);
		break;
	case DS_EVENT_DUEL:
		HandleDuel(Event, Raw);
		break;
	case DS_EVENT_GAME:
		HandleGame(Event);
		break;
	case DS_EVENT_DAMAGE:
		// `piece` : DS_PART_* plus le rang du rotor.
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DEGAT piece=%llu pale=%.0f avant=%.2f apres=%.2f energie=%.2f"),
			Event.object, Event.data[7], Event.data[0], Event.data[1], Event.data[2]);
		break;
	default:
		break;
	}
}

FString DroneSim::GameText(const DsEvent& Event, bool bEnglish)
{
	const double Added = Event.data[0];
	switch (Event.object)
	{
	case DS_GAME_UPRIGHT:
		return Added > 0 ? Said(TEXT("droit.ajout"), bEnglish, { { TEXT("ajout"), FString::Printf(TEXT("%.0f"), Added) } }) : Said(TEXT("droit.remis"), bEnglish);
	case DS_GAME_NO_ROOM:
		// 1 : revenu au départ. 0, en vol libre : il reste où il est.
		return Said(Added > 0 ? TEXT("droit.pas_la_place") : TEXT("droit.reste"), bEnglish);
	case DS_GAME_ON_BACK:
		return Said(TEXT("droit.desarme"), bEnglish);
	default:
		return {};
	}
}

void UDroneSimSubsystem::HandleGame(const DsEvent& Event)
{
	if (const FString Text = DroneSim::GameText(Event, GetFlightView().bEnglish); !Text.IsEmpty())
	{
		Say(Text, 5);
	}
	switch (Event.object)
	{
	case DS_GAME_LAP:
		// Quatre secondes, sans prendre les manches.
		// Le noyau recompte à chaque retour au départ ; le pilote compte les tours de son vol.
		Lap = { Lap.Number + 1, uint64(FMath::RoundToDouble(1e9 * Event.data[1])), uint32(Event.data[2]), FPlatformTime::Seconds() + 4 };
		break;
	case DS_GAME_RESPAWN:
		++Respawns;
		// Un dégât annoncé avant le retour est déjà réparé.
		MessageEnd = 0;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_REAPPARITION"));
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
	if (bWindPending && ReadWind() && !bWindPending)
	{
		Start();
	}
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
	bHasGame = Api->get_game_state(Session, SampleDelay, &Game) == DS_OK;
	// Reste affiché tant que l'état dure : un message plus récent ne l'efface pas.
	DsText Told;
	const bool bTold = Api->get_damage_text(Session, 0, &Told) == DS_OK;
	const uint8* const State8 = GetFlightView().bEnglish ? Told.en : Told.fr;
	DamageText = bTold ? FString(UTF8_TO_TCHAR(reinterpret_cast<const char*>(State8))) : FString();
	if (Api->get_damage(Session, 0, &Wear) != DS_OK)
	{
		Wear = {};
	}
	// Un duel a ses stands et ses règles : ni réparation ni drone retourné à la main.
	bFreeFlight = !bHasDuel && (!bHasGame || (Game.kind == DS_MODE_FREE && !IsLesson()));
	bWorn = Wear.strap >= 1;
	for (const auto& Blades : Wear.blade_missing)
	{
		for (const double Missing : Blades)
		{
			bWorn |= Missing > 0;
		}
	}
	// Demandés depuis la pause : faits une fois le vol repris. Un refus est dit au pilote.
	if ((bTurnAsked || bRepairAsked) && bHasState && State.phase == DS_PHASE_FLYING)
	{
		// Un geste par image : retourné, le drone attend que Betaflight ait recalé son horizon, et la
		// réparation se fait ensuite. Un geste devenu inutile entre-temps n'est pas un refus à dire.
		if (bTurnAsked)
		{
			bTurnAsked = false;
			if (Wear.overturned == 2)
			{
				// Encore armé : le pilote ne s'approche pas des hélices.
				Say(Said(TEXT("droit.desarme")), 10);
			}
			else if (CanTurnDroneOver())
			{
				// Posé, arrêté, désarmé : il ne reste qu'une raison de refuser, la place.
				Check(Api->upright(Session, 0), TEXT("droit.reste"));
			}
		}
		else
		{
			bRepairAsked = false;
			if (CanRepairOnSite())
			{
				Check(Api->mend(Session, 0));
			}
		}
	}
	const bool bPause = PausePresses.Update(Radio.connected != 0, Radio.pause_presses), bRespawn = RespawnPresses.Update(Radio.connected != 0, Radio.respawn_presses);
	if (bHasState && !bAlone && !IsPaused())
	{
		if (bRespawn)
		{
			Respawn();
		}
		if (bPause && IsMenu())
		{
			bPauseAsked = true;
		}
		else if (bPause)
		{
			TogglePause();
		}
	}
	if (IsLesson())
	{
		Lesson.Update(Session, Game, State);
	}
	bHasRace = Api->get_race(Session, SampleDelay, &Race) == DS_OK;
	bHasDuel = Api->get_duel(Session, SampleDelay, &Duel) == DS_OK;
	const TArray<FVector> Here = bHasState ? SampleWind({ DroneSim::ToUnreal(State.position_m) }) : TArray<FVector>();
	Wind = Here.Num() ? Here[0] : FVector::ZeroVector;

	// Une manette rebranchée est désarmée, et sans elle le clavier l'est aussi : reprendre ferait tomber le drone.
	if (IsPaused() && Source == DS_INPUT_RADIO && !Radio.connected)
	{
		bStickLost = true;
	}
	bResuming &= !bStickLost;
	const double Now = FPlatformTime::Seconds();
	// Le noyau ne contrôle que les gaz : manches penchées ou moteurs qui se couperaient, attendre aussi. Tout écart recommence le décompte.
	const bool bBlocked = Radio.connected && (Radio.resume_block != DS_RESUME_NONE || Radio.resume_disarms);
	if (!bResuming || !IsPaused() || bBlocked)
	{
		ResumeAt = 0;
	}
	else if (ResumeAt == 0)
	{
		ResumeAt = Now + ResumeDelay;
	}
	const bool bReady = bResuming && (!IsPaused() || (ResumeAt > 0 && Now >= ResumeAt));
	// Les manches vont au drone en vol, au menu pendant une pause et son décompte.
	const uint32 Owner = IsPaused() && !bReady ? DS_OWNER_MENU : DS_OWNER_DRONE;
	if (bReady && (!Radio.connected || (Radio.owner == DS_OWNER_DRONE && !Radio.owner_pending)) && Check(Api->set_paused(Session, false)))
	{
		bResuming = false;
	}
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
	const uint32 Caller = CallerSource();
	if (Source != Caller && Check(Api->set_input_source(Session, 0, Caller)))
	{
		Source = Caller;
	}
	Api->set_channels(Session, 0, Channels);
}

void UDroneSimSubsystem::ResetDrone()
{
	if (Session)
	{
		bStickLost = false;
		Check(DroneSim::Api()->game_command(Session, DS_COMMAND_RESTART));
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

FString UDroneSimSubsystem::Said(const TCHAR* Key, const TMap<FString, FString>& Values) const
{
	return DroneSim::Said(Key, GetFlightView().bEnglish, Values);
}

FString UDroneSimSubsystem::TitleOf(const FDroneContent& Content) const
{
	return GetFlightView().bEnglish && !Content.TitleEn.IsEmpty() ? Content.TitleEn : Content.TitleFr;
}

FString UDroneSimSubsystem::Refusal(int32 Code, const TCHAR* Key, const FString& Id) const
{
	UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_RAISON code=%d %s"), Code, *LastError());
	return DroneSim::RefusalText(Code, Key, GetFlightView().bEnglish, Id.IsEmpty() ? Id : DroneSim::FullId(Id));
}

bool UDroneSimSubsystem::Check(int32 Code, const TCHAR* Key)
{
	if (Code != DS_OK)
	{
		Say(Refusal(Code, Key), 10);
	}
	return Code == DS_OK;
}

bool UDroneSimSubsystem::Require(int32 Code, const TCHAR* Key, const FString& Id)
{
	return Code == DS_OK || Fail(Refusal(Code, Key, Id));
}

bool UDroneSimSubsystem::Fail(const FString& Why)
{
	if (!HasFailed())
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ECHEC %s"), *Why);
		Failure = Why.IsEmpty() ? Said(TEXT("refus.inconnu")) : Why;
	}
	return false;
}

void UDroneSimSubsystem::Say(const FString& Text, double Seconds)
{
	UE_LOG(LogDroneSim, Display, TEXT("%s"), *Text);
	Message = Text;
	MessageEnd = FPlatformTime::Seconds() + Seconds;
}
