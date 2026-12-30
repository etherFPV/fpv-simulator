// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Atelier avec la vraie bibliothèque, sans vol. scripts/unreal.sh essai-atelier. */
#include "DroneGeneratedMap.h"
#include "DroneSimSubsystem.h"
#include "DroneTestOptions.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS
// Pas dans « DroneSim. » : `essai` n'a pas de dossier de joueur à lui.
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneWorkshopTest, "DroneAtelier.Montage",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un drone composé se choisit sans relancer le jeu, vole avec sa dernière pièce, et fermer ne fige pas le menu. */
bool FDroneWorkshopTest::RunTest(const FString&)
{
	FString Folder;
	if (!TestTrue(TEXT("dossier d'essai, pas celui du joueur"), DRONE_TEST_VALUE("DroneProfil=", Folder) && !Folder.IsEmpty()))
	{
		return false;
	}
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	auto* Sim = Game->GetSubsystem<UDroneSimSubsystem>();
	auto Until = [&](const TCHAR* What, TFunctionRef<bool()> Done)
	{
		const double End = FPlatformTime::Seconds() + 10;
		while (!Done())
		{
			if (!TestTrue(What, FPlatformTime::Seconds() < End))
			{
				return false;
			}
			FPlatformProcess::Sleep(0.002f);
		}
		return true;
	};
	constexpr int32 Battery = 2;
	FString Id;
	double Kept = 0;
	// Garde ce drone avec une batterie plus lourde que `Above`, puis ferme pendant un autre calcul.
	auto Keep = [&](double Above)
	{
		TUniquePtr<FDroneSimWorkshop> Shop;
		FString Error;
		if (!Until(TEXT("atelier ouvert"), [&] { Shop = Shop ? MoveTemp(Shop) : Sim->OpenWorkshop(Error); return Shop || !Error.IsEmpty(); }) || !TestTrue(Error, Shop.IsValid()))
		{
			return false;
		}
		auto Idle = [&] { return Until(TEXT("calcul fini"), [&] { return !Shop->Read().bBusy; }); };
		if (!Idle() || !TestEqual(TEXT("atelier lu"), Shop->Read().Problem, 0))
		{
			return false;
		}
		const TArray<FDroneSimWorkshop::FPart> Batteries = Shop->Parts(Battery);
		const int32 Part = Batteries.IndexOfByPredicate([&](const FDroneSimWorkshop::FPart& One) { return One.Mass > Above; });
		const int32 Drone = FMath::Max(0, Shop->Drones().IndexOfByPredicate([&](const FDroneSimWorkshop::FDrone& One) { return !Id.IsEmpty() && One.Id == Id; }));
		if (!TestTrue(TEXT("batterie plus lourde"), Part != INDEX_NONE))
		{
			return false;
		}
		const int32 Wanted[] = { INDEX_NONE, INDEX_NONE, Part }, Same[] = { INDEX_NONE, INDEX_NONE, INDEX_NONE };
		Shop->Try(Drone, Wanted, Shop->Drones()[Drone].Shape);
		Idle();
		Shop->Do(FDroneSimWorkshop::EAction::Keep);
		Idle();
		const FDroneSimWorkshop::FView View = Shop->Read();
		if (!TestTrue(TEXT("gardé"), View.bKept && View.Problem == 0 && View.After.IsSet()))
		{
			return false;
		}
		Id = Shop->Drones()[View.Drone].Id;
		Kept = View.After->Mass;
		Shop->Try(0, Same, Shop->Drones()[0].Shape);
		const double Start = FPlatformTime::Seconds();
		Sim->CloseWorkshop(MoveTemp(Shop));
		const double Ms = 1000 * (FPlatformTime::Seconds() - Start);
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ATELIER fermeture_ms=%.2f"), Ms);
		return TestTrue(TEXT("fermer n'attend pas le calcul"), Ms < 5);
	};
	auto Listed = [&]
	{
		Sim->TakeContents();
		return Sim->GetContents().ContainsByPredicate([&](const FDroneContent& C) { return C.Id == Id && C.State == EDroneContentState::Available && FMath::IsNearlyEqual(C.Mass, Kept, 1e-6); });
	};
	// Regardé sans rien écrire : la bibliothèque n'est pas relue.
	{
		TUniquePtr<FDroneSimWorkshop> Shop;
		FString Error;
		const int32 Read = Sim->TakeContents();
		Until(TEXT("atelier ouvert"), [&] { Shop = Shop ? MoveTemp(Shop) : Sim->OpenWorkshop(Error); return Shop || !Error.IsEmpty(); });
		if (!TestTrue(Error, Shop.IsValid()) || !Until(TEXT("lu"), [&] { return !Shop->Read().bBusy; }))
		{
			return false;
		}
		Sim->CloseWorkshop(MoveTemp(Shop));
		// Il ne se rouvre qu'une fois fermé pour de bon.
		Until(TEXT("refermé"), [&] { Shop = Sim->OpenWorkshop(Error); return Shop.IsValid(); });
		Sim->CloseWorkshop(MoveTemp(Shop));
		Until(TEXT("refermé encore"), [&] { Shop = Sim->OpenWorkshop(Error); return Shop.IsValid(); });
		TestEqual(TEXT("bibliothèque relue pour rien"), Sim->TakeContents(), Read);
		Until(TEXT("lu"), [&] { return !Shop->Read().bBusy; });
		Sim->CloseWorkshop(MoveTemp(Shop));
	}
	auto* Map = Game->GetWorld()->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("piece"), Sim->GetCatalog());
	if (Keep(0.22) && Until(TEXT("dans la liste, avec sa masse"), Listed))
	{
		const double First = Kept;
		Sim->StartFlight(Id);
		TestEqual(TEXT("vole avec sa masse"), Sim->GetVehicle().mass_kg, First, 1e-6);
		Sim->StopFlight();
		if (Keep(0.3))
		{
			// Sans attendre la liste : c'est la dernière pièce qui vole, jamais la première.
			Sim->StartFlight(Id);
			TestTrue(TEXT("autre batterie, autre masse"), Kept > First + 0.05);
			TestEqual(TEXT("dernier montage"), Sim->GetVehicle().mass_kg, Kept, 1e-6);
			Sim->StopFlight();
			Until(TEXT("liste à jour"), Listed);
		}
	}
	UWorld* World = Game->GetWorld();
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}
#endif
