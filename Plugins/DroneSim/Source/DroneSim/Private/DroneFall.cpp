// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneFall.h"

#include "Camera/CameraComponent.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneGhost.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "Engine/CollisionProfile.h"
#include "Engine/GameInstance.h"
#include "Engine/PostProcessVolume.h"
#include "Engine/StaticMesh.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Math/RandomStream.h"
#include "Misc/PackageName.h"

static TAutoConsoleVariable<bool> CVarFall(TEXT("DroneSim.Pluie"), true, TEXT("Montre la pluie et la neige dans l'air. Lu au début du vol."));
static TAutoConsoleVariable<bool> CVarDrops(TEXT("DroneSim.Gouttes"), true, TEXT("Montre les gouttes sur l'objectif. Lu au début du vol."));
static TAutoConsoleVariable<bool> CVarGround(TEXT("DroneSim.SolMouille"), true, TEXT("Assombrit et lisse le sol sous la pluie. Lu au début du vol."));

namespace
{
/** Limite du budget d'image. */
constexpr int32 MaxStreaks = 1000;
/** Tout ce qui suit est supposé, sauf la vitesse des gouttes. Pluie et neige qui remplissent le compte, en mm/h. */
constexpr double FullRain = 20, FullSnow = 1;
/** Goutte de 2 mm ; flocon de 6 mm qui tombe à 1 m/s. */
constexpr double DropMm = 2, FlakeMm = 6, FlakeMps = 1;
/** Côté du cube rempli autour du regard : plus loin, une goutte fait moins d'un pixel. Et distance sous laquelle un trait barrerait l'image, en cm. */
constexpr double BoxCm = 600, NearCm = 60;
/** Temps de pose de la caméra : il fait la longueur des traits. */
constexpr double ExposureSeconds = 1.0 / 60;
/** Temps pour mouiller, puis sécher l'objectif. */
constexpr double WetSeconds = 4, DrySeconds = 6;

/** Atlas et al. 1973, d'après les mesures de Gunn et Kinzer. Diamètre en mm, vitesse en m/s. */
double DropSpeed(double Millimetres)
{
	return 9.65 - 10.3 * FMath::Exp(-0.6 * Millimetres);
}

FVector Turned(const FVector& Enu)
{
	return DroneSim::ToUnreal({ Enu.X, Enu.Y, Enu.Z });
}

UMaterialInstanceDynamic* Material(const TCHAR* Path, UObject& Owner)
{
	UMaterialInterface* Base = FPackageName::DoesPackageExist(Path) ? LoadObject<UMaterialInterface>(nullptr, Path) : nullptr;
	return Base ? UMaterialInstanceDynamic::Create(Base, &Owner) : nullptr;
}
}

FString DroneSim::FallText(const DsWeather& Weather, bool bEnglish)
{
	if (Weather.precipitation == DS_PRECIPITATION_NONE)
	{
		return FString();
	}
	const bool bSnow = Weather.precipitation == DS_PRECIPITATION_SNOW;
	if (bEnglish)
	{
		const TCHAR* Name = bSnow ? TEXT("Snow") : TEXT("Rain");
		return FString::Printf(TEXT("%s (assumed): %.0f mm/h. %s does not change the flight"), Name, Weather.precipitation_mm_h, Name);
	}
	return FString::Printf(TEXT("%s : %.0f mm/h. %s ne change pas le vol"), bSnow ? TEXT("Neige supposée") : TEXT("Pluie supposée"), Weather.precipitation_mm_h, bSnow ? TEXT("La neige") : TEXT("La pluie"));
}

bool FDroneRoofs::Read(const ADroneGeneratedMap& Map)
{
	const FBox& Box = Map.GetSceneryBox();
	if (!Map.GetPackage() || !Box.IsValid)
	{
		return true;
	}
	// Le nord est vers -Y.
	Low[0] = Box.Min.X / 100;
	Low[1] = -Box.Max.Y / 100;
	const FVector Size = Box.GetSize() / StepCm;
	Count[0] = FMath::CeilToInt32(Size.X) + 1;
	Count[1] = FMath::CeilToInt32(Size.Y) + 1;
	const uint64 Total = uint64(Count[0]) * Count[1];
	if (Total > DS_MAX_ROOFS)
	{
		return false;
	}
	Top.SetNumUninitialized(int32(Total));
	return DroneSim::Api()->package_roofs(Map.GetPackage(), Low, StepCm / 100, Count, Top.GetData()) == DS_OK;
}

bool FDroneRoofs::Covers(const FVector& Point) const
{
	double At[3];
	DroneSim::ToMetres(Point, At);
	const int32 X = FMath::FloorToInt32((At[0] - Low[0]) * 100 / StepCm), Y = FMath::FloorToInt32((At[1] - Low[1]) * 100 / StepCm);
	for (int32 j = FMath::Max(Y, 0); j <= Y + 1 && j < int32(Count[1]); ++j)
	{
		for (int32 i = FMath::Max(X, 0); i <= X + 1 && i < int32(Count[0]); ++i)
		{
			if (Top[i + j * int32(Count[0])] > At[2])
			{
				return true;
			}
		}
	}
	return false;
}

UTexture2D* FDroneRoofs::Draw(FLinearColor& Place) const
{
	UTexture2D* Image = Top.Num() ? UTexture2D::CreateTransient(Count[0], Count[1], PF_R32_FLOAT) : nullptr;
	if (Image)
	{
		Image->SRGB = false;
		FTexture2DMipMap& Mip = Image->GetPlatformData()->Mips[0];
		FMemory::Memcpy(Mip.BulkData.Lock(LOCK_READ_WRITE), Top.GetData(), Top.NumBytes());
		Mip.BulkData.Unlock();
		Image->UpdateResource();
		Place = FLinearColor(Low[0], Low[1], Count[0], Count[1]);
	}
	return Image;
}

void FDroneFallField::Start(const DsWeather& Weather)
{
	const bool bSnow = Weather.precipitation == DS_PRECIPITATION_SNOW;
	Fall = FVector(0, 0, -(bSnow ? FlakeMps : DropSpeed(DropMm)));
	Thick = (bSnow ? FlakeMm : DropMm) / 10;
	const double Share = FMath::Min(1.0, Weather.precipitation_mm_h / (bSnow ? FullSnow : FullRain));
	Places.SetNum(FMath::RoundToInt32(MaxStreaks * FMath::Sqrt(Share)));
	FRandomStream Random(1);
	for (FVector& Place : Places)
	{
		Place.X = BoxCm * Random.FRand();
		Place.Y = BoxCm * Random.FRand();
		Place.Z = BoxCm * Random.FRand();
	}
}

void FDroneFallField::Move(const FVector& Air, double Seconds)
{
	Drift += Turned(Fall + Air) * Seconds;
	// Le cube se répète : garder de petits nombres.
	Drift = FVector(FMath::Fmod(Drift.X, BoxCm), FMath::Fmod(Drift.Y, BoxCm), FMath::Fmod(Drift.Z, BoxCm));
}

void FDroneFallField::Draw(const FVector& Eye, const FVector& Ahead, const FVector& Seen, double CmPerPixel, const FDroneRoofs& Roofs, TArray<FTransform>& Out) const
{
	const FVector Middle = Eye + 0.4 * BoxCm * Ahead, Way = Seen.GetSafeNormal(UE_SMALL_NUMBER, FVector::DownVector);
	const double Trail = Seen.Size() * ExposureSeconds;
	Out.Reset(Places.Num());
	for (const FVector& Place : Places)
	{
		// Fixe dans l'air, et répété : le cube suit la caméra sans entraîner les gouttes.
		FVector At = Place + Drift - Middle;
		for (int32 k = 0; k < 3; ++k)
		{
			At[k] -= BoxCm * FMath::FloorToDouble(At[k] / BoxCm + 0.5);
		}
		At += Middle;
		const FVector Back = Eye - At;
		const double Distance = Back.Size();
		if (Distance < NearCm + Trail || Roofs.Covers(At))
		{
			Out.Emplace(FQuat::Identity, At, FVector::ZeroVector);
			continue;
		}
		// Jamais plus fin qu'un pixel : le trait clignoterait.
		const double Wide = FMath::Max(Thick, CmPerPixel * Distance);
		Out.Emplace(FRotationMatrix::MakeFromXZ(Way, Back).ToQuat(), At, FVector(FMath::Max(Wide, Trail) / 100, Wide / 100, 1));
	}
}

ADroneFall::ADroneFall()
{
	PrimaryActorTick.bCanEverTick = true;
	// Après le drone, qui met à jour la simulation et la caméra.
	PrimaryActorTick.TickGroup = TG_PostPhysics;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Centre"));
}

void ADroneFall::Show(const DsWeather& Weather, float Haze, int32 Detail)
{
	if (Weather.precipitation == DS_PRECIPITATION_NONE || Detail <= 0)
	{
		return;
	}
	const TActorIterator<ADroneGeneratedMap> Map(GetWorld());
	if (Map && !Roofs.Read(**Map))
	{
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_PLUIE toits illisibles : rien n'est montré"));
		return;
	}
	Field.Start(Weather);
	// La neige ne tient pas au sol et ne le mouille pas.
	const bool bRain = Weather.precipitation == DS_PRECIPITATION_RAIN;
	const int32 Wetted = Map && bRain && Detail >= 2 && CVarGround.GetValueOnGameThread() ? Map->WetGround(Roofs) : 0;
	UMaterialInstanceDynamic* Water = CVarFall.GetValueOnGameThread() ? Material(TEXT("/Game/Decor/M_Pluie"), *this) : nullptr;
	if (Water)
	{
		Water->SetScalarParameterValue(TEXT("Clarte"), 0.9f * Haze);
		Water->SetScalarParameterValue(TEXT("Force"), 0.6f);
		Streaks = NewObject<UInstancedStaticMeshComponent>(this, TEXT("Traits"));
		Streaks->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Plane.Plane")));
		Streaks->SetMaterial(0, Water);
		Streaks->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
		Streaks->SetCastShadow(false);
		Streaks->SetupAttachment(RootComponent);
		Streaks->RegisterComponent();
		TArray<FTransform> Hidden;
		Hidden.Init(FTransform(FQuat::Identity, FVector::ZeroVector, FVector::ZeroVector), Field.Num());
		Streaks->AddInstances(Hidden, false, true);
	}
	// Un flocon rebondit sur l'objectif ou fond peu à peu : rien n'est montré.
	if (bRain && Detail >= 3 && CVarDrops.GetValueOnGameThread())
	{
		Drops = Material(TEXT("/Game/Decor/M_Gouttes"), *this);
	}
	if (Drops)
	{
		Soaked = FMath::Sqrt(FMath::Min(1.0, Weather.precipitation_mm_h / FullRain));
		Lens = GetWorld()->SpawnActor<APostProcessVolume>();
		Lens->bUnbound = true;
		Lens->bEnabled = false;
		Lens->Settings.AddBlendable(Drops, 1);
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_PLUIE sorte=%s traits=%d sols=%d objectif=%s"), bRain ? TEXT("pluie") : TEXT("neige"), Streaks ? Field.Num() : 0, Wetted, Drops ? TEXT("oui") : TEXT("non"));
}

void ADroneFall::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	const APlayerController* Player = GetWorld()->GetFirstPlayerController();
	const APawn* Pawn = Player ? Player->GetPawn() : nullptr;
	const auto* Camera = Pawn ? Pawn->FindComponentByClass<UCameraComponent>() : nullptr;
	const auto* Sim = GetGameInstance() ? GetGameInstance()->GetSubsystem<UDroneSimSubsystem>() : nullptr;
	if (!Camera || !Sim || (!Streaks && !Drops))
	{
		return;
	}
	// Le temps du vol, arrêté en pause ; sans vol, celui du niveau, pour mesurer le coût.
	const bool bFlying = Sim->IsFlying();
	const DsSeatState& State = Sim->GetState();
	const double Now = bFlying ? State.time_s : GetWorld()->GetTimeSeconds();
	const double Step = Last < 0 ? 0 : FMath::Clamp(Now - Last, 0.0, 0.1);
	Last = Now;
	const FVector Eye = Camera->GetComponentLocation();
	if (Streaks)
	{
		const FVector Air = bFlying ? Sim->GetWind() : FVector::ZeroVector;
		const FVector Speed = bFlying ? FVector(State.velocity_mps[0], State.velocity_mps[1], State.velocity_mps[2]) : FVector::ZeroVector;
		Field.Move(Air, Step);
		Field.Draw(Eye, Camera->GetForwardVector(), Turned(Field.GetFall() + Air - Speed), DroneSim::CmPerPixel(*Camera), Roofs, Drawn);
		Streaks->BatchUpdateInstancesTransforms(0, Drawn, true, true, true);
	}
	if (Drops)
	{
		Wet = FMath::Clamp(Wet + (Roofs.Covers(Eye) ? -Step / DrySeconds : Step / WetSeconds), 0.0, 1.0);
		// Sec : l'image n'est pas relue du tout.
		Lens->bEnabled = Wet > 0;
		Drops->SetScalarParameterValue(TEXT("Mouille"), Soaked * Wet);
		Drops->SetScalarParameterValue(TEXT("Temps"), FMath::Fmod(Now, 3600.0));
	}
}
