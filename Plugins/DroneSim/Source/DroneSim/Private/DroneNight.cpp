// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneNight.h"

#include "Components/PointLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "Engine/CollisionProfile.h"
#include "Engine/GameInstance.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Misc/PackageName.h"

static TAutoConsoleVariable<bool> CVarNight(TEXT("DroneSim.Nuit"), true, TEXT("La nuit, allume les portiques et le départ. Lu au début du vol."));

/** Lueur d'un portique sur ce qui l'entoure, supposée : au sol, deux fois la lune environ. */
static constexpr float LampLumens = 60, LampReachCm = 1000;
static const FLinearColor Orange(1, 0.45f, 0.15f);

ADroneNight::ADroneNight()
{
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.TickGroup = TG_PostPhysics;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Centre"));
}

void ADroneNight::Show()
{
	if (!CVarNight.GetValueOnGameThread())
	{
		SetActorTickEnabled(false);
		return;
	}
	const TCHAR* Path = TEXT("/Game/Decor/M_Portique");
	Glow = FPackageName::DoesPackageExist(Path) ? LoadObject<UMaterialInterface>(nullptr, Path) : nullptr;
	if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map && Map->GetView())
	{
		const DsMap& Now = Map->GetView()->map;
		for (uint32 i = 0; i < Now.gate_count; ++i)
		{
			Spots.Add(DroneSim::ToUnreal(Now.gates[i].center_m));
		}
		if (Glow)
		{
			Map->LightGates(*Glow);
		}
	}
	for (TActorIterator<ADroneGate> Gate(GetWorld()); Gate; ++Gate)
	{
		Spots.Add(Gate->GetActorLocation());
		TArray<UStaticMeshComponent*> Bars;
		Gate->GetComponents(Bars);
		for (UStaticMeshComponent* Bar : Bars)
		{
			if (Glow)
			{
				Bar->SetMaterial(0, Glow);
			}
		}
	}
	// Une de plus que les portiques : le départ.
	for (int32 i = 0; i < FMath::Min(MaxLamps, Spots.Num() + 1); ++i)
	{
		auto* Lamp = NewObject<UPointLightComponent>(this);
		Lamp->SetupAttachment(RootComponent);
		Lamp->SetMobility(EComponentMobility::Movable);
		Lamp->SetCastShadows(false);
		Lamp->SetIntensityUnits(ELightUnits::Lumens);
		Lamp->SetIntensity(LampLumens);
		Lamp->SetLightColor(Orange);
		Lamp->SetAttenuationRadius(LampReachCm);
		Lamp->SetVisibility(false);
		Lamp->RegisterComponent();
		Lamps.Add(Lamp);
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_NUIT portiques=%d lampes=%d lueur=%s"), Spots.Num(), Lamps.Num(), Glow ? TEXT("oui") : TEXT("non"));
}

void ADroneNight::LightStart(const FVector& Start, double Heading)
{
	Spots.Add(Start + FVector(0, 0, 150));
	const FRotator Turn(0, Heading, 0);
	for (const double Side : { -100.0, 100.0 })
	{
		auto* Strip = NewObject<UStaticMeshComponent>(this);
		Strip->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube")));
		Strip->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
		Strip->SetCastShadow(false);
		if (Glow)
		{
			Strip->SetMaterial(0, Glow);
		}
		else
		{
			DroneSim::Paint(*Strip, FLinearColor(1, 0.25f, 0));
		}
		Strip->SetupAttachment(RootComponent);
		Strip->RegisterComponent();
		Strip->SetWorldLocationAndRotation(Start + Turn.RotateVector(FVector(100, Side, 0)), Turn);
		Strip->SetWorldScale3D(FVector(3, 0.05, 0.04));
	}
}

void ADroneNight::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	const auto* Sim = GetGameInstance() ? GetGameInstance()->GetSubsystem<UDroneSimSubsystem>() : nullptr;
	if (!bStarted && Sim && Sim->IsFlying())
	{
		bStarted = true;
		LightStart(DroneSim::ToUnreal(Sim->GetState().position_m), DroneSim::ToUnreal(Sim->GetState().attitude_wxyz).Rotator().Yaw);
	}
	const APlayerController* Player = GetWorld()->GetFirstPlayerController();
	if (const APawn* Pawn = Player ? Player->GetPawn() : nullptr)
	{
		// Les lampes vont aux places les plus proches ; plus loin, le portique lumineux suffit.
		const FVector Here = Pawn->GetActorLocation();
		TArray<FVector> Near = Spots;
		Near.Sort([&Here](const FVector& A, const FVector& B) { return FVector::DistSquared(A, Here) < FVector::DistSquared(B, Here); });
		for (int32 i = 0; i < Lamps.Num(); ++i)
		{
			Lamps[i]->SetVisibility(Near.IsValidIndex(i));
			if (Near.IsValidIndex(i))
			{
				Lamps[i]->SetWorldLocation(Near[i]);
			}
		}
	}
}
