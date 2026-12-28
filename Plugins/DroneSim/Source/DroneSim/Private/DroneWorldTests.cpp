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
#include "HAL/FileManager.h"
#include "HAL/PlatformFileManager.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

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
	const TArray<FDroneContent> Contents = DroneSim::ReadContents(*Catalog);
	const TArray<FDroneContent> Worlds = Contents.FilterByPredicate([](const FDroneContent& C) { return C.Kind == TEXT("world"); });
	TestEqual(TEXT("mondes"), Worlds.Num(), 3);
	for (const FDroneContent& Content : Worlds)
	{
		const FDroneWorld& One = Content.World;
		TestEqual(*Content.Id, Content.Problem, FString());
		TestTrue(TEXT("phrase dans les deux langues"), !One.AboutFr.IsEmpty() && !One.AboutEn.IsEmpty());
		TestTrue(TEXT("ciel connu"), DroneSim::GroundColor(One.Sky).IsSet());
		const FDroneContent* Drone = Contents.FindByPredicate([&](const FDroneContent& C) { return C.Id == One.Drone; });
		TestTrue(TEXT("drone de la Terre"), Drone && Drone->EarthProblem.IsEmpty() == (One.Sky != TEXT("mars")));
		const float Sound = DroneSim::SoundLevel(One.Density, One.SoundSpeed);
		TestTrue(TEXT("son"), One.Sky == TEXT("lune") ? Sound == 0 : One.Sky == TEXT("mars") ? Sound > 0.05f && Sound < 0.15f : Sound == 1);
	}
	FDroneWorld None;
	FString Refusal;
	TestTrue(TEXT("monde inconnu : refusé avec sa raison"), !DroneSim::ReadWorld(*Catalog, TEXT("etherfpv.base/absent"), None, Refusal) && !Refusal.IsEmpty());
	DroneSim::Api()->close_catalog(Catalog);

	// Le même contenu sans aucun monde : le drone martien, que plus rien ne nomme, reste refusé sur Terre.
	const FString Alone = FPaths::CreateTempFilename(*FPaths::ConvertRelativePathToFull(FPaths::ProjectIntermediateDir()), TEXT("sans-monde"));
	FString Toml;
	TestTrue(TEXT("copie"), IFileManager::Get().MakeDirectory(*Alone, true) && FPlatformFileManager::Get().GetPlatformFile().CopyDirectoryTree(*(Alone / TEXT("data")), *(DroneSim::BaseFolder() / TEXT("data")), true) && FFileHelper::LoadFileToString(Toml, *(DroneSim::BaseFolder() / TEXT("extension.toml"))));
	TArray<FString> Blocks;
	Toml.ParseIntoArray(Blocks, TEXT("\n\n"));
	Blocks.RemoveAll([](const FString& B) { return B.Contains(TEXT("kind = \"world\"")) || B.Contains(TEXT("data/worlds/")); });
	FFileHelper::SaveStringToFile(FString::Join(Blocks, TEXT("\n\n")) + TEXT("\n"), *(Alone / TEXT("extension.toml")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	IFileManager::Get().DeleteDirectory(*(Alone / TEXT("data/worlds")), false, true);
	Catalog = nullptr;
	if (TestEqual(TEXT("catalogue sans monde"), DroneSim::Api()->open_catalog(TCHAR_TO_UTF8(*Alone), &Catalog, Why, sizeof(Why)), int32(DS_OK)))
	{
		int32 Drones = 0;
		for (const FDroneContent& One : DroneSim::ReadContents(*Catalog))
		{
			TestTrue(TEXT("aucun monde"), One.Kind != TEXT("world"));
			Drones += One.Kind == TEXT("drone");
			TestEqual(*One.Id, One.EarthProblem.IsEmpty(), One.Id != TEXT("etherfpv.base/mars-5kg"));
		}
		TestEqual(TEXT("drones"), Drones, 4);
		DroneSim::Api()->close_catalog(Catalog);
	}
	IFileManager::Get().DeleteDirectory(*Alone, false, true);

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
