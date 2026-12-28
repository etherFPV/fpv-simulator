// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneWorld.h"

#include "Components/LightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneSimSubsystem.h"
#include "Engine/DirectionalLight.h"
#include "Engine/SkyLight.h"
#include "Engine/World.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimWorldTest, "DroneSim.Mondes",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Les mondes livrés arrivent entiers jusqu'à Unreal, et chacun a son ciel. */
bool FDroneSimWorldTest::RunTest(const FString&)
{
	char Why[512] = {};
	DsCatalog* Catalog = nullptr;
	if (!TestEqual(TEXT("catalogue"), DroneSim::Api()->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, Why, sizeof(Why)), int32(DS_OK)))
	{
		return false;
	}
	const TArray<FDroneWorld> Worlds = DroneSim::ReadWorlds(*Catalog);
	TestEqual(TEXT("mondes"), Worlds.Num(), 3);
	for (const FDroneWorld& One : Worlds)
	{
		TestEqual(*One.Id, One.Problem, FString());
		TestTrue(TEXT("phrase dans les deux langues"), !One.AboutFr.IsEmpty() && !One.AboutEn.IsEmpty());
		TestTrue(TEXT("ciel connu"), DroneSim::GroundColor(One.Sky).IsSet());
		TestEqual(TEXT("drone de la Terre"), DroneSim::FliesOnEarth(*Catalog, One.Drone), One.Sky != TEXT("mars"));
		const float Sound = DroneSim::SoundLevel(One.Density, One.SoundSpeed);
		TestTrue(TEXT("son"), One.Sky == TEXT("lune") ? Sound == 0 : One.Sky == TEXT("mars") ? Sound > 0.05f && Sound < 0.15f : Sound == 1);
	}
	DroneSim::Api()->close_catalog(Catalog);

	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Sun = World->SpawnActor<ADirectionalLight>();
	auto* Light = World->SpawnActor<ASkyLight>();
	auto* Air = World->SpawnActor<ASkyAtmosphere>();
	DroneSim::ShowWorld(*World, TEXT("absent"), 0, *Sun, *Light, *Air);
	TestTrue(TEXT("ciel inconnu : rien ne change"), Air->GetComponent()->IsVisible() && Light->GetLightComponent()->IsVisible());
	DroneSim::ShowWorld(*World, TEXT("lune"), 0, *Sun, *Light, *Air);
	TestTrue(TEXT("ciel noir"), !Air->GetComponent()->IsVisible() && !Light->GetLightComponent()->IsVisible());
	TestNull(TEXT("le sol lointain n'est pas un obstacle"), DroneSim::FindAddedSolid(*World));
	World->DestroyWorld(false);
	return true;
}

#endif
