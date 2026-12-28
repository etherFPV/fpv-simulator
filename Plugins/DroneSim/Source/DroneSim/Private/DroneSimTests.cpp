// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneFall.h"
#include "DroneGeneratedMap.h"
#include "DroneGhost.h"
#include "DroneLook.h"
#include "DroneMap.h"
#include "DroneNight.h"
#include "DronePawn.h"
#include "DroneRaceOsd.h"
#include "DroneSimConvert.h"
#include "DroneSimLibrary.h"
#include "DroneSimSubsystem.h"
#include "DroneSound.h"
#include "DroneWeather.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Misc/AutomationTest.h"
#include "Misc/Paths.h"

#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/GameInstance.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "Materials/MaterialInterface.h"
#include "Math/RandomStream.h"
#include "Misc/PackageName.h"

double DroneSimSignedVolume(const UStaticMesh& Mesh, const FVector& Scale);

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimConvertTest, "DroneSim.Conversions",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FDroneSimConvertTest::RunTest(const FString&)
{
	const double Point[3] = { 1, 2, 3 };
	TestEqual(TEXT("position"), DroneSim::ToUnreal(Point), FVector(100, -200, 300));
	// Chaque quart de tour, comparé à la rotation calculée côté simulateur sur l'avant, la gauche et le haut.
	const double H = UE_DOUBLE_INV_SQRT_2;
	struct FCase
	{
		double Wxyz[4];
		double Forward[3], Left[3], Up[3];
	};
	const FCase Cases[] = {
		{ { H, 0, 0, H }, { 0, 1, 0 }, { -1, 0, 0 }, { 0, 0, 1 } }, // lacet : nez vers le nord
		{ { H, 0, H, 0 }, { 0, 0, -1 }, { 0, 1, 0 }, { 1, 0, 0 } }, // nez vers le bas
		{ { H, H, 0, 0 }, { 1, 0, 0 }, { 0, 0, 1 }, { 0, -1, 0 } }, // côté droit vers le bas
	};
	for (const FCase& C : Cases)
	{
		const FQuat Q = DroneSim::ToUnreal(C.Wxyz);
		TestEqual(TEXT("avant"), 100 * Q.GetForwardVector(), DroneSim::ToUnreal(C.Forward), 1e-6);
		TestEqual(TEXT("droite"), -100 * Q.GetRightVector(), DroneSim::ToUnreal(C.Left), 1e-6);
		TestEqual(TEXT("haut"), 100 * Q.GetUpVector(), DroneSim::ToUnreal(C.Up), 1e-6);
	}
	double Back[3], Wxyz[4];
	DroneSim::ToMetres(FVector(100, -200, 300), Back);
	TestEqual(TEXT("retour position"), FVector(Back[0], Back[1], Back[2]), FVector(1, 2, 3));
	DroneSim::ToWxyz(DroneSim::ToUnreal(Cases[1].Wxyz), Wxyz);
	TestEqual(TEXT("retour rotation"), Wxyz[2], H, 1e-9);
	TestEqual(TEXT("azimut"), DroneSim::ToAzimuth(-90), 90.0);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimExportTest, "DroneSim.Triangles",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Volume exact, et positif : triangles antihoraires vus du dehors, même sur un objet retourné. */
bool FDroneSimExportTest::RunTest(const FString&)
{
	const UStaticMesh* Cube = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube"));
	if (TestNotNull(TEXT("cube"), Cube))
	{
		TestEqual(TEXT("pavé 2 x 3 x 0,5"), DroneSimSignedVolume(*Cube, FVector(2, 3, 0.5)), 3.0, 1e-4);
		TestEqual(TEXT("pavé retourné"), DroneSimSignedVolume(*Cube, FVector(-2, 3, 0.5)), 3.0, 1e-4);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimSurfaceTest, "DroneSim.Surfaces",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le haut de l'image reste en haut du mur, sur ses deux faces ; une image fait la même taille partout. */
bool FDroneSimSurfaceTest::RunTest(const FString&)
{
	for (const FVector& Normal : { FVector(1, 0, 0), FVector(-1, 0, 0), FVector(0, 1, 0), FVector(0, -1, 0) })
	{
		const DroneSim::FSurfaceAxes Axes(Normal);
		const FVector Along = Normal ^ FVector::UpVector;
		TestEqual(TEXT("haut du mur"), Axes.At(FVector(0, 0, 300)).Y, -3.f, 1e-6f);
		TestEqual(TEXT("longueur du mur"), FMath::Abs(Axes.At(200 * Along).X), 2.f, 1e-6f);
	}
	const FVector2f Floor = DroneSim::FSurfaceAxes(FVector(0.1, 0, 0.99)).At(FVector(100, 200, 50));
	TestEqual(TEXT("sol"), Floor, FVector2f(1, 2));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimCameraTest, "DroneSim.Vue",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Collé à un mur, dans n'importe quelle direction, on ne voit jamais derrière. */
bool FDroneSimCameraTest::RunTest(const FString&)
{
	const DsApi* Api = DroneSim::Api();
	if (!TestNotNull(TEXT("bibliothèque"), Api))
	{
		return false;
	}
	DsCatalog* Catalog = nullptr;
	if (!TestEqual(TEXT("catalogue"), Api->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, nullptr, 0), int32(DS_OK)))
	{
		return false;
	}
	int32 Drones = 0;
	for (const FDroneContent& One : DroneSim::ReadContents(*Catalog))
	{
		if (One.Kind != TEXT("drone"))
		{
			continue;
		}
		++Drones;
		DsSession* Session = nullptr;
		DsVehicle V = {};
		TestEqual(TEXT("session"), Api->create(nullptr, &Session), int32(DS_OK));
		TestEqual(*One.Id, Api->choose_vehicle(Session, 0, Catalog, TCHAR_TO_UTF8(*One.Id)), int32(DS_OK));
		TestEqual(TEXT("caméra"), Api->get_vehicle(Session, 0, &V), int32(DS_OK));
		Api->destroy(Session);
		// Coin du plan proche, en 4:3, le format le plus haut. Les essais de drone-core tiennent la
		// caméra à 1,2 cm au moins sous la surface du drone.
		const double Side = FMath::Tan(V.camera_fov_rad / 2);
		const double Corner = ADronePawn::NearPlaneCm * FVector(1, Side, Side * 3 / 4).Size();
		TestTrue(FString::Printf(TEXT("%s : coin à %.3f cm"), *One.Id, Corner), V.camera_fov_rad > 0 && Corner < 1.2);
	}
	Api->close_catalog(Catalog);
	TestEqual(TEXT("drones"), Drones, 3);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimContentsTest, "DroneSim.Contenus",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le contenu livré arrive entier jusqu'à Unreal ; un identifiant inconnu n'est jamais remplacé. */
bool FDroneSimContentsTest::RunTest(const FString&)
{
	const DsApi* Api = DroneSim::Api();
	DsCatalog* Catalog = nullptr;
	if (!TestNotNull(TEXT("bibliothèque"), Api) || !TestEqual(TEXT("catalogue"), Api->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, nullptr, 0), int32(DS_OK)))
	{
		return false;
	}
	const TArray<FDroneContent> Contents = DroneSim::ReadContents(*Catalog);
	TestEqual(TEXT("contenus"), Contents.Num(), 25);
	TestTrue(TEXT("vent d'une météo"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/venteux") && C.Kind == TEXT("weather") && C.Wind == 6 && C.Gust == 9 && C.Visibility == 20000; }));
	TestTrue(TEXT("ambiances d'une carte, dans l'ordre"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/bando") && C.Looks == TArray<FString>{ TEXT("overcast"), TEXT("evening"), TEXT("night") }; }));
	TestTrue(TEXT("pluie d'une météo"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/averse") && C.Precipitation == DS_PRECIPITATION_RAIN && C.PrecipitationRate == 20; }));
	TestTrue(TEXT("temps sec"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/brume") && C.Precipitation == DS_PRECIPITATION_NONE; }));
	TestTrue(TEXT("mode que les menus proposent"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/contre-la-montre") && C.Kind == TEXT("mode"); }));
	TestTrue(TEXT("drone par défaut"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == DroneSim::DefaultDrone && C.Kind == TEXT("drone"); }));
	TestTrue(TEXT("accents"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.TitleFr == TEXT("Première pièce"); }));
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	for (const FDroneContent& One : Contents)
	{
		TestTrue(*One.Id, One.State == EDroneContentState::Available && One.Problem.IsEmpty() && One.Version == TEXT("1.7.0") && !One.bCalibrated);
		if (One.Kind == TEXT("map"))
		{
			auto* Map = World->SpawnActor<ADroneGeneratedMap>();
			Map->Load(One.Id, Catalog);
			TestTrue(*(One.Id + Map->GetError()), Map->GetView() && One.Id == UTF8_TO_TCHAR(Map->GetView()->content_id));
			// Le bout arrondi d'un poteau, touché par le simulateur, se voit aussi.
			for (uint32 i = 0; Map->GetView() && i < Map->GetView()->map.capsule_count; ++i)
			{
				const DsCapsule& Rod = Map->GetView()->map.capsules[i];
				const double Gap = Map->DistanceToSurface(DroneSim::ToUnreal(Rod.ends_m[0]) + FVector(0, 0, 100 * Rod.radius_m));
				TestTrue(FString::Printf(TEXT("%s, bout %u invisible à %.1f cm"), *One.Id, i, Gap), Gap <= 5);
			}
			Map->Destroy();
		}
	}
	auto* Unknown = World->SpawnActor<ADroneGeneratedMap>();
	Unknown->Load(TEXT("absente"), Catalog);
	TestTrue(TEXT("carte inconnue"), !Unknown->GetView() && Unknown->GetError().Contains(TEXT("etherfpv.base/absente")));
	World->DestroyWorld(false);
	Api->close_catalog(Catalog);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimPathsTest, "DroneSim.Chemins",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Dans l'éditeur, les fichiers viennent du dépôt. Le jeu empaqueté est essayé par scripts/empaqueter.sh. */
bool FDroneSimPathsTest::RunTest(const FString&)
{
	const FString Project = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
	const FString Library = DroneSim::GameFile(DroneSim::EGameFile::Library), Betaflight = DroneSim::GameFile(DroneSim::EGameFile::Betaflight), Base = DroneSim::GameFile(DroneSim::EGameFile::Base);
	TestEqual(TEXT("simulateur"), Library, Project / TEXT("rust/target/release/libdrone_cabi.so"));
	TestEqual(TEXT("Betaflight"), Betaflight, Project / TEXT("external/betaflight/obj/main/betaflight_SITL.elf"));
	TestEqual(TEXT("contenus"), Base, Project / TEXT("extensions/etherfpv.base"));
	TestTrue(TEXT("simulateur présent"), FPaths::FileExists(Library));
	TestTrue(TEXT("Betaflight présent"), FPaths::FileExists(Betaflight));
	TestTrue(TEXT("contenus présents"), FPaths::FileExists(Base / TEXT("extension.toml")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimStopTest, "DroneSim.Arret",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un refus garde sa raison et n'empêche pas le vol suivant ; un arrêt rend tout à zéro. */
bool FDroneSimStopTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	auto* Sim = Game->GetSubsystem<UDroneSimSubsystem>();
	auto IsAvailable = [&](const TCHAR* Id)
	{
		return Sim->GetContents().ContainsByPredicate([&](const FDroneContent& C) { return C.Id == Id && C.State == EDroneContentState::Available; });
	};
	auto* Map = Game->GetWorld()->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("piece"), Sim->GetCatalog());
	Sim->StartFlight(TEXT("absent"));
	TestTrue(TEXT("refus nommé"), Sim->HasFailed() && Sim->GetFailure().Contains(TEXT("etherfpv.base/absent")));
	TestEqual(TEXT("raison toujours montrée"), Sim->GetMessage(), Sim->GetFailure());
	Sim->StartFlight(TEXT("5INCH-6S"));
	TestTrue(TEXT("autre casse : refusé"), Sim->GetFailure().Contains(TEXT("5INCH-6S")));
	TestTrue(TEXT("le bon drone reste disponible"), IsAvailable(DroneSim::DefaultDrone));
	Sim->StartFlight(TEXT("whoop-65-1s"));
	TestTrue(TEXT("vol possible après deux refus"), !Sim->HasFailed() && Sim->GetVehicle().diameter_m > 0);
	const double Small = Sim->GetVehicle().diameter_m;
	Sim->StopFlight();
	TestEqual(TEXT("plus de drone"), Sim->GetVehicle().diameter_m, 0.0);
	Sim->StartFlight(DroneSim::DefaultDrone);
	TestTrue(TEXT("autre drone"), Sim->GetVehicle().diameter_m > 2 * Small);
	Map->Destroy();
	Sim->StopFlight();
	Map = Game->GetWorld()->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("absente"), Sim->GetCatalog());
	Sim->StartFlight(DroneSim::DefaultDrone);
	TestTrue(TEXT("carte refusée : aucun vol"), Sim->HasFailed() && Sim->GetVehicle().diameter_m == 0 && IsAvailable(DroneSim::DefaultDrone));
	UWorld* World = Game->GetWorld();
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimMapTest, "DroneSim.Carte",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un obstacle ajouté à la main est trouvé ; un paquet absent est refusé avec une explication. */
bool FDroneSimMapTest::RunTest(const FString&)
{
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("/absent"), nullptr);
	TestTrue(TEXT("paquet absent"), !Map->GetView() && !Map->GetError().IsEmpty());
	World->SpawnActor<AActor>();
	TestNull(TEXT("rien d'ajouté"), DroneSim::FindAddedSolid(*World));
	AActor* Wall = World->SpawnActor<AActor>();
	Wall->Tags.Add(DroneSim::CollisionTag);
	TestTrue(TEXT("mur ajouté"), DroneSim::FindAddedSolid(*World) == Wall);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimSoundTest, "DroneSim.Son",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Force d'une fréquence dans une seconde de son, pour une oreille. */
static double Loudness(const TArray<float>& Samples, int32 Ear, double Hertz, double Rate)
{
	double Real = 0, Imaginary = 0;
	const int32 Count = Samples.Num() / 2;
	for (int32 i = 0; i < Count; ++i)
	{
		// Fenêtre de Hann : une note forte ne déborde pas sur ses voisines.
		const double Window = 0.5 - 0.5 * FMath::Cos(UE_DOUBLE_TWO_PI * i / Count);
		const double Angle = UE_DOUBLE_TWO_PI * Hertz * i / Rate;
		Real += Window * Samples[2 * i + Ear] * FMath::Cos(Angle);
		Imaginary += Window * Samples[2 * i + Ear] * FMath::Sin(Angle);
	}
	return FMath::Sqrt(Real * Real + Imaginary * Imaginary) / Count;
}

/** Chaque moteur s'entend à la fréquence de passage de ses pales, à 1 % près, et de son côté. */
bool FDroneSimSoundTest::RunTest(const FString&)
{
	constexpr float Rate = 48000;
	auto Render = [](FRotorSound& Sound, double Seconds)
	{
		TArray<float> Out;
		Out.SetNumZeroed(2 * int32(Seconds * Rate));
		for (int32 i = 0; i < Out.Num(); i += 1024)
		{
			Sound.OnGenerateAudio(&Out[i], FMath::Min(1024, Out.Num() - i));
		}
		return Out;
	};
	for (int32 Rotor = 0; Rotor < 4; ++Rotor)
	{
		for (const double Speed : { 230.0, 1055.0, 2700.0 })
		{
			FRotorSound Sound(Rate);
			double Speeds[4] = {};
			Speeds[Rotor] = Speed;
			Sound.SetSpeeds(Speeds);
			Render(Sound, 0.2);
			const TArray<float> Heard = Render(Sound, 1);
			const double Expected = 3 * Speed / UE_DOUBLE_TWO_PI;
			const int32 Ear = Rotor < 2 ? 1 : 0;
			double Best = 0, Strongest = 0;
			for (double Ratio = 0.8; Ratio < 1.2; Ratio += 0.0025)
			{
				const double Force = Loudness(Heard, Ear, Ratio * Expected, Rate);
				if (Force > Strongest)
				{
					Strongest = Force;
					Best = Ratio;
				}
			}
			TestEqual(FString::Printf(TEXT("moteur %d à %.0f rad/s"), Rotor, Speed), Best, 1.0, 0.01);
			TestTrue(TEXT("plus fort de son côté"), Strongest > 1.2 * Loudness(Heard, 1 - Ear, Best * Expected, Rate));
		}
	}
	FRotorSound Sound(Rate);
	Sound.SetSpeeds({ 5000, 5000, 5000, 5000 });
	Render(Sound, 1);
	TestTrue(TEXT("à fond, sans saturer"), Sound.GetPeak() > 0.3f && Sound.GetPeak() < 1);
	// Un petit drone tourne trois fois plus vite : même niveau en stationnaire.
	float Hovers[2] = {};
	for (int32 i = 0; i < 2; ++i)
	{
		const double Hover = i ? 3385 : 1063;
		FRotorSound Drone(Rate);
		Drone.SetSpeeds({ Hover, Hover, Hover, Hover }, Hover);
		Render(Drone, 1);
		Hovers[i] = Drone.GetPeak();
	}
	TestTrue(FString::Printf(TEXT("niveaux %.3f et %.3f"), Hovers[0], Hovers[1]), Hovers[1] > 0.7f * Hovers[0] && Hovers[1] < 1.3f * Hovers[0]);
	Sound.SetSpeeds({ NAN, 0, -0.0, 0 });
	Render(Sound, 0.5);
	float Rest = 0;
	for (const float Value : Render(Sound, 0.1))
	{
		Rest = FMath::Max(Rest, FMath::Abs(Value));
	}
	TestTrue(TEXT("silence à l'arrêt"), Rest < 1e-4f);
	// Le vent seul : rien à 3 m/s, puis de plus en plus fort, et jamais saturé avec les moteurs à fond.
	float Winds[3] = {};
	for (int32 i = 0; i < 3; ++i)
	{
		FRotorSound Air(Rate);
		Air.SetAir(i == 0 ? 3 : i == 1 ? 9 : 18);
		Render(Air, 1);
		Winds[i] = Air.GetPeak();
	}
	TestTrue(FString::Printf(TEXT("souffle %.4f, %.4f, %.4f"), Winds[0], Winds[1], Winds[2]), Winds[0] == 0 && Winds[1] > 0.001f && Winds[2] > 3 * Winds[1]);
	FRotorSound Storm(Rate);
	Storm.SetSpeeds({ 5000, 5000, 5000, 5000 });
	Storm.SetAir(100);
	Render(Storm, 1);
	TestTrue(FString::Printf(TEXT("moteurs et vent : %.2f"), Storm.GetPeak()), Storm.GetPeak() < 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimWeatherTest, "DroneSim.Meteo",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Du vent de la physique jusqu'aux objets montrés : manche à air, drapeaux et soleil, dans un vrai vol, au sol. */
bool FDroneSimWeatherTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Sim = Game->GetSubsystem<UDroneSimSubsystem>();
	World->SpawnActor<ADroneGeneratedMap>()->Load(TEXT("anneau-10"), Sim->GetCatalog());
	Sim->StartFlight(DroneSim::DefaultDrone);
	auto Run = [&](double Seconds, TFunctionRef<bool()> Done)
	{
		for (const double End = FPlatformTime::Seconds() + Seconds; !Done() && FPlatformTime::Seconds() < End;)
		{
			FPlatformProcess::Sleep(0.01f);
			Sim->Update();
		}
		return Done();
	};
	if (TestTrue(TEXT("vol lancé"), Run(15, [&] { return Sim->IsFlying() && Sim->GetState().phase == DS_PHASE_FLYING; })))
	{
		// Vent venu de cet azimut, et direction d'Unreal où il va : X est l'est, -Y le nord.
		struct FCase
		{
			double From;
			FVector Goes;
		};
		for (const FCase& C : { FCase{ 0, { 0, 1, 0 } }, FCase{ 90, { -1, 0, 0 } }, FCase{ 180, { 0, -1, 0 } }, FCase{ 270, { 1, 0, 0 } }, FCase{ 240, { 0.8660254, -0.5, 0 } } })
		{
			// Sans turbulence : la direction est exacte.
			const FTCHARToUTF8 Toml(*FString::Printf(TEXT("schema = 1\nid = \"essai\"\nseed = 1\nmode = \"fixed\"\nturbulence_height_m = 3.0\nsun = { elevation_deg = 30.0, azimuth_deg = %.1f }\n[[step]]\nt_s = 0.0\nwind_mps = 6.0\nwind_from_deg = %.1f\ngust_mps = 9.0\ngust_interval_s = 20.0\ngust_length_m = 40.0\nturbulence = 0.0\nroughness_m = 0.03\nvisibility_m = 20000.0\ncloud_cover = 0.2\n"), C.From, C.From));
			DsWeather W = {};
			TestEqual(TEXT("météo"), DroneSim::Api()->set_weather(Sim->Session, reinterpret_cast<const uint8*>(Toml.Get()), Toml.Length(), nullptr, 0), int32(DS_OK));
			// La boucle prend la nouvelle météo, puis la pose affichée la suit.
			const double Until = FPlatformTime::Seconds() + 0.3;
			Run(1, [&] { return FPlatformTime::Seconds() > Until; });
			TestEqual(TEXT("lecture"), DroneSim::Api()->get_weather(Sim->Session, &W), int32(DS_OK));
			auto* Sun = World->SpawnActor<ADirectionalLight>();
			Sun->SetMobility(EComponentMobility::Movable);
			auto* Shown = World->SpawnActor<ADroneWeather>();
			Shown->Show(W, *Sun, false);
			// Assez long pour que la toile ait suivi le vent.
			Shown->Tick(10);
			const double Close = FMath::Cos(FMath::DegreesToRadians(1.0));
			int32 Socks = 0, Flags = 0;
			TArray<UStaticMeshComponent*> Parts;
			Shown->GetComponents(Parts);
			for (const UStaticMeshComponent* Part : Parts)
			{
				// Première bande de chaque toile : la seule qui ne bat pas. Le mât est vertical et plus long qu'une bande.
				const bool bFlag = Part->GetStaticMesh()->GetName() == TEXT("Cube");
				const FVector Way = bFlag ? Part->GetForwardVector() : Part->GetUpVector();
				if (Part->GetComponentScale().Z > 1 || (bFlag ? Flags++ % 4 : Socks++ % 5) != 0)
				{
					continue;
				}
				TestTrue(FString::Printf(TEXT("%s, vent de %.0f° : va vers %s"), bFlag ? TEXT("drapeau") : TEXT("manche à air"), C.From, *Way.ToString()), Way.GetSafeNormal2D().Dot(C.Goes) > Close);
			}
			TestTrue(TEXT("une manche à air, deux drapeaux"), Socks == 5 && Flags == 8);
			// Soleil dans la même direction : sa lumière va au même endroit, vers le bas.
			const FVector Light = Sun->GetActorForwardVector();
			TestTrue(TEXT("soleil"), Light.GetSafeNormal2D().Dot(C.Goes) > Close && FMath::IsNearlyEqual(Light.Z, -0.5, 1e-4));
			if (C.From == 240)
			{
				TestEqual(TEXT("texte"), DroneSim::WindText(W), FString(TEXT("Vent supposé : 6 m/s de l'ouest-sud-ouest, rafales vers 9, à 10 m")));
			}
			Shown->Destroy();
			Sun->Destroy();
		}
	}
	// Une météo du jeu n'écrit pas de soleil : celui de la carte ne bouge pas.
	DsWeather Shipped = {};
	TestTrue(TEXT("venteux lu, sans soleil ni nuages"), Sim->ReadWeather(TEXT("venteux"), Shipped) && !Shipped.has_sun && !Shipped.has_cloud_cover);
	auto* MapSun = World->SpawnActor<ADirectionalLight>();
	MapSun->SetMobility(EComponentMobility::Movable);
	MapSun->SetActorRotation(FRotator(-38, 30, 0));
	World->SpawnActor<ADroneWeather>()->Show(Shipped, *MapSun, false);
	TestTrue(TEXT("soleil de la carte gardé"), MapSun->GetActorRotation().Equals(FRotator(-38, 30, 0), 1e-3));
	Sim->StopFlight();
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	TestTrue(TEXT("sans vent, elle pend"), DroneSim::WindTurn(FVector(6, 0, 0), 82).Vector().Z < -0.98);
	TestEqual(TEXT("5 % de contraste à la distance de visibilité"), FMath::Pow(2.0, -DroneSim::FogDensity(1500) / 1000 * 150000), 0.05, 1e-9);
	DsWeather Calm = {};
	TestEqual(TEXT("calme"), DroneSim::WindText(Calm), FString(TEXT("Aucun vent")));
	return true;
}

/** Vrai s'il y a une dalle ou un toit juste au-dessus. Calcul à part, triangle par triangle, pour ne pas se fier à la carte des toits. */
static bool IsUnderSlab(const DsMap& Map, const FVector& Point)
{
	constexpr uint32 Ground = 0, Wood = 16;
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const DsMesh& Mesh = Map.meshes[One.mesh];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		for (uint32 t = 0; t < Mesh.triangle_count && Mesh.material != Ground && Mesh.material != Wood; ++t)
		{
			FVector P[3], Hit, Normal;
			for (int32 k = 0; k < 3; ++k)
			{
				const float* V = Mesh.vertices + 3 * Mesh.triangles[3 * t + k];
				P[k] = Place.TransformPosition(DroneSim::ToUnreal({ V[0], V[1], V[2] }));
			}
			// Plus de 2 m², à plat : une barre ou un tuyau n'abrite pas.
			const FVector Twice = (P[1] - P[0]) ^ (P[2] - P[0]);
			if (FMath::Abs(Twice.Z) > 40000 && FMath::Abs(Twice.Z) > 0.9 * Twice.Size() && FMath::SegmentTriangleIntersection(Point, Point + FVector(0, 0, 10000), P[0], P[1], P[2], Hit, Normal))
			{
				return true;
			}
		}
	}
	return false;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimFallTest, "DroneSim.Pluie",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** La pluie tombe du bon côté, jamais sous une dalle, et rien ne peut toucher le drone. */
bool FDroneSimFallTest::RunTest(const FString&)
{
	DsWeather Rain = {}, Snow = {}, Dry = {};
	Rain.precipitation = DS_PRECIPITATION_RAIN;
	Rain.precipitation_mm_h = 20;
	Snow.precipitation = DS_PRECIPITATION_SNOW;
	Snow.precipitation_mm_h = 1;
	TestEqual(TEXT("dit au pilote"), DroneSim::FallText(Rain), FString(TEXT("Pluie supposée : 20 mm/h. La pluie ne change pas le vol")));
	TestTrue(TEXT("rien par temps sec"), DroneSim::FallText(Dry).IsEmpty());
	FDroneFallField Drops, Flakes;
	Drops.Start(Rain);
	Flakes.Start(Snow);
	TestTrue(TEXT("budget"), Drops.Num() == 4000 && Flakes.Num() <= 4000);
	TestEqual(TEXT("goutte de 2 mm, en m/s"), -Drops.GetFall().Z, 6.55, 0.05);
	TArray<FTransform> Drawn;
	// Drone à 20 m/s vers l'est, sans vent : la pluie vient de face, 18° au-dessus de l'horizon.
	const FVector Eye(300, 200, 5000), Seen(-2000, 0, -655);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Drawn);
	int32 Shown = 0, Wrong = 0;
	for (const FTransform& One : Drawn)
	{
		if (One.GetScale3D().X > 0)
		{
			++Shown;
			Wrong += One.GetUnitAxis(EAxis::X).Dot(Seen.GetSafeNormal()) < FMath::Cos(FMath::DegreesToRadians(5.0));
		}
	}
	TestTrue(FString::Printf(TEXT("%d traits, %d de travers"), Shown, Wrong), Shown > 3000 && Wrong == 0);
	// Le vent de la physique emporte les gouttes : 3 m/s vers le nord, donc vers -Y, pendant 0,1 s.
	TArray<FTransform> Later;
	Drops.Move(FVector(0, 3, 0), 0.1);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Later);
	int32 Followed = 0;
	for (int32 i = 0; i < Drawn.Num(); ++i)
	{
		Followed += (Later[i].GetLocation() - Drawn[i].GetLocation()).Equals(FVector(0, -30, -65.5), 1);
	}
	TestTrue(FString::Printf(TEXT("%d gouttes suivies"), Followed), Followed > 3000);
	// Pause : le temps du vol ne passe plus, l'image non plus.
	Drops.Move(FVector(0, 3, 0), 0);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Drawn);
	TestTrue(TEXT("arrêtée en pause"), Drawn[7].Equals(Later[7]));

	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("bando"), Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog());
	FDroneRoofs Roofs;
	if (TestTrue(TEXT("bando et ses toits"), Map->GetView() && Roofs.Read(*Map)))
	{
		const FBox& Box = Map->GetSceneryBox();
		FRandomStream Random(7);
		int32 Under = 0, Missed = 0, Open = 0, Rained = 0;
		for (int32 i = 0; i < 20000 && Under < 100; ++i)
		{
			const FVector Point(Random.FRandRange(Box.Min.X, Box.Max.X), Random.FRandRange(Box.Min.Y, Box.Max.Y), Random.FRandRange(50, 300));
			if (!IsUnderSlab(Map->GetView()->map, Point))
			{
				Open += !Roofs.Covers(Point);
				continue;
			}
			++Under;
			Missed += !Roofs.Covers(Point);
			if (Under % 20 == 0)
			{
				// Ce qui est vraiment dessiné autour d'une caméra à l'abri.
				Drops.Draw(Point, FVector::ForwardVector, FVector(0, 0, -655), 0.0018, Roofs, Drawn);
				for (int32 k = 0; k < Drawn.Num(); k += 40)
				{
					Rained += Drawn[k].GetScale3D().X > 0 && IsUnderSlab(Map->GetView()->map, Drawn[k].GetLocation());
				}
			}
		}
		TestTrue(FString::Printf(TEXT("sous une dalle : %d points, %d mouillés, %d gouttes dessinées"), Under, Missed, Rained), Under == 100 && Missed == 0 && Rained == 0);
		TestTrue(FString::Printf(TEXT("à découvert : %d points"), Open), Open > 100);
		const FVector Outside = Box.Max + FVector(1000, 1000, -Box.Max.Z);
		TestFalse(TEXT("il pleut hors du décor"), Roofs.Covers(Outside));
	}
	auto* Actor = World->SpawnActor<ADroneFall>();
	Actor->Show(Rain, 1);
	TArray<UPrimitiveComponent*> Parts;
	Actor->GetComponents(Parts);
	for (const UPrimitiveComponent* Part : Parts)
	{
		TestTrue(TEXT("ni choc, ni ombre"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Part->CastShadow);
	}
	TestEqual(TEXT("traits, si le décor est installé"), Parts.Num(), FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Pluie")) ? 1 : 0);
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimNightTest, "DroneSim.Nuit",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Les portiques s'allument sans changer de forme ni de place, avec huit lampes au plus, sans ombre ni choc. */
bool FDroneSimNightTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("anneau-10"), Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog());
	const FBox Before = Map->GetSceneryBox();
	auto* Night = World->SpawnActor<ADroneNight>();
	Night->Show();
	TArray<UPointLightComponent*> Lamps;
	Night->GetComponents(Lamps);
	TestEqual(TEXT("dix portiques, huit lampes"), Lamps.Num(), ADroneNight::MaxLamps);
	for (const UPointLightComponent* Lamp : Lamps)
	{
		TestFalse(TEXT("sans ombre"), Lamp->CastShadows != 0);
	}
	TArray<UInstancedStaticMeshComponent*> Shapes;
	Map->GetComponents(Shapes);
	int32 Lit = 0, Dark = 0;
	for (const UInstancedStaticMeshComponent* Shape : Shapes)
	{
		TestTrue(TEXT("sans collision"), Shape->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
		const UMaterialInterface* Now = Shape->GetMaterial(0);
		(Now && Now->GetName() == TEXT("M_Portique") ? Lit : Dark) += 1;
	}
	TestTrue(FString::Printf(TEXT("%d formes allumées, %d non"), Lit, Dark), (Lit > 0) == FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Portique")) && Dark > 0);
	TestTrue(TEXT("même décor"), Map->GetSceneryBox() == Before);
	TestTrue(TEXT("rien de solide"), !Night->ActorHasTag(DroneSim::CollisionTag) && !Night->ActorHasTag(DroneSim::CableTag));
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLookTest, "DroneSim.Ambiance",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Style, ambiance et sol lointain sont une image : rien de solide ni de brumeux ne s'ajoute, et la météo garde le dernier mot sur le ciel. */
bool FDroneSimLookTest::RunTest(const FString&)
{
	DsWeather Plain = {}, Sunny = {}, Cloudy = {};
	Plain.visibility_m = Sunny.visibility_m = Cloudy.visibility_m = 20000;
	Sunny.has_sun = 1;
	Cloudy.has_cloud_cover = 1;
	auto IdOf = [](const TCHAR* Id, const DsWeather* Weather) { return FString(DroneSim::ChooseLook(Id, Weather).Id); };
	TestEqual(TEXT("inconnue : clair"), IdOf(TEXT("aurore"), nullptr), FString());
	const bool bInstalled = FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_CielSoir"));
	for (const TCHAR* Id : { TEXT("overcast"), TEXT("evening") })
	{
		TestEqual(TEXT("choisie, ou clair sans décor installé"), IdOf(Id, &Plain), FString(bInstalled ? Id : TEXT("")));
		TestTrue(TEXT("la météo impose tout le ciel"), IdOf(Id, &Sunny).IsEmpty() && IdOf(Id, &Cloudy).IsEmpty());
	}
	TestEqual(TEXT("nuit"), IdOf(TEXT("night"), &Plain), FString(FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_CielNuit")) ? TEXT("night") : TEXT("")));
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	const DsCatalog* Catalog = Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog();
	auto* Before = World->SpawnActor<ADroneGeneratedMap>();
	Before->Load(TEXT("bando"), Catalog);
	auto* After = World->SpawnActor<ADroneGeneratedMap>();
	After->bManga = true;
	After->Load(TEXT("bando"), Catalog);
	After->AddHorizon();
	auto* Sun = World->SpawnActor<ADirectionalLight>();
	Sun->SetMobility(EComponentMobility::Movable);
	DroneSim::ShowLook(DroneSim::ChooseLook(TEXT("evening"), nullptr), *Sun, *World->SpawnActor<ASkyLight>());
	DroneSim::ShowInk(*World, DroneSim::ChooseLook(FString(), nullptr));
	TestTrue(TEXT("aucune brume ajoutée"), !TActorIterator<AExponentialHeightFog>(World));
	TestNull(TEXT("rien de solide ajouté"), DroneSim::FindAddedSolid(*World));
	const FVector Middle = Before->GetSceneryBox().GetCenter(), Half = Before->GetSceneryBox().GetExtent();
	TestTrue(TEXT("même boîte du décor"), Before->GetSceneryBox() == After->GetSceneryBox());
	for (int32 i = 0; i < 20; ++i)
	{
		// Dedans, puis loin dehors, au-dessus du sol prolongé.
		const FVector Point = Middle + (i < 15 ? 1.0 : 5.0) * Half * FVector(FMath::Cos(1.7 * i), FMath::Sin(2.3 * i), FMath::Cos(3.1 * i));
		TestEqual(TEXT("même distance aux obstacles"), After->DistanceToSurface(Point), Before->DistanceToSurface(Point));
	}
	TArray<UPrimitiveComponent*> Parts;
	After->GetComponents(Parts);
	int32 Added = 0;
	// Bando : 140 m sur 100, et les 50 m de sol que le générateur pose autour (MARGIN_M). Le nord est vers -Y.
	const FBox Soil(FVector(-5000, -15000, 0), FVector(19000, 5000, 0));
	for (const UPrimitiveComponent* Part : Parts)
	{
		TestTrue(TEXT("sans collision"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
		if (Part->GetName() == TEXT("Raccord") || Part->GetName() == TEXT("Lointain"))
		{
			++Added;
			const FBox Box = Part->Bounds.GetBox();
			const double Out = Part->GetName() == TEXT("Raccord") ? 20000 : 4000000;
			TestTrue(FString::Printf(TEXT("%s dépasse de %.0f m : %s"), *Part->GetName(), Out / 100, *Box.ToString()), FMath::IsNearlyEqual(Box.Min.X, Soil.Min.X - Out, 200) && FMath::IsNearlyEqual(Box.Max.X, Soil.Max.X + Out, 200) && FMath::IsNearlyEqual(Box.Min.Y, Soil.Min.Y - Out, 200) && FMath::IsNearlyEqual(Box.Max.Y, Soil.Max.Y + Out, 200));
		}
	}
	TestEqual(TEXT("raccord et lointain"), Added, FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_SolLoin")) ? 2 : 0);
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimGhostTest, "DroneSim.Fantome",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le fantôme a la taille du drone, son nez devant, et rien ne peut le toucher. */
bool FDroneSimGhostTest::RunTest(const FString&)
{
	const TArray<FVector> Ends = DroneSim::GhostLines(35);
	double Far = 0;
	FBox Box(ForceInit);
	for (const FVector& End : Ends)
	{
		Far = FMath::Max(Far, End.Size());
		Box += End;
	}
	TestTrue(TEXT("des traits entiers"), Ends.Num() > 0 && Ends.Num() % 2 == 0);
	TestEqual(TEXT("taille du drone"), 2 * Far, 35.0, 0.5);
	TestTrue(TEXT("nez à l'avant"), Box.Max.X > -Box.Min.X + 1 && FMath::IsNearlyEqual(Box.Max.Y, -Box.Min.Y, 1e-6));
	TestEqual(TEXT("de près, un trait fin"), DroneSim::GhostLineWidth(100, 0.0018), 0.8, 1e-9);
	TestEqual(TEXT("de loin, toujours visible"), DroneSim::GhostLineWidth(6000, 0.0018) / (6000 * 0.0018), DroneSim::GhostPixels, 1e-9);
	const ADroneGhost* Ghost = GetDefault<ADroneGhost>();
	const UPrimitiveComponent* Lines = Cast<UPrimitiveComponent>(Ghost->GetRootComponent());
	TestTrue(TEXT("ni choc, ni ombre"), Lines && Lines->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Lines->CastShadow);
	TestEqual(TEXT("aucun son"), Ghost->GetComponents().Num(), 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimRaceTest, "DroneSim.Chrono",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Temps écrits sans arrondi flatteur, et cadre posé sur le portique, du bon côté. */
bool FDroneSimRaceTest::RunTest(const FString&)
{
	TestEqual(TEXT("millième, jamais arrondi vers le haut"), DroneSim::LapText(24318999999), FString(TEXT("24.318")));
	TestEqual(TEXT("minutes"), DroneSim::LapText(64005000000), FString(TEXT("1:04.005")));
	TestEqual(TEXT("retard"), DroneSim::DeltaText(213000000), FString(TEXT("+0.213")));
	TestEqual(TEXT("avance"), DroneSim::DeltaText(-61002000000), FString(TEXT("-1:01.002")));
	// Vers le nord : en haut à gauche, vu de l'arrière, c'est l'ouest.
	DsGate Gate = {};
	Gate.center_m[0] = 10;
	Gate.center_m[2] = 2;
	Gate.azimuth_deg = 90;
	Gate.width_m = 2;
	Gate.height_m = 1;
	const TStaticArray<FVector, 4> Corners = DroneSim::GateCorners(Gate);
	TestTrue(TEXT("haut gauche"), Corners[0].Equals(FVector(900, 0, 250), 1e-6));
	TestTrue(TEXT("bas droite"), Corners[2].Equals(FVector(1100, 0, 150), 1e-6));
	const FVector South(1000, 300, 200), North(1000, -300, 200);
	TestTrue(TEXT("au sud, on arrive"), !DroneSim::IsBehindGate(Gate, true, South) && DroneSim::IsBehindGate(Gate, false, South));
	TestTrue(TEXT("au nord, il faut faire le tour"), DroneSim::IsBehindGate(Gate, true, North) && !DroneSim::IsBehindGate(Gate, false, North));
	Gate.tilt_deg = 90;
	TestTrue(TEXT("couché : à plat"), DroneSim::GateCorners(Gate)[0].Equals(FVector(900, 50, 200), 1e-6));
	return true;
}
#endif
