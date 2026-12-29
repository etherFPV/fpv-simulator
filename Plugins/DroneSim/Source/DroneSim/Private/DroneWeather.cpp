// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneWeather.h"

#include "Components/ExponentialHeightFogComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "DroneSimTexts.h"
#include "Engine/CollisionProfile.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/GameInstance.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/IConsoleManager.h"

static TAutoConsoleVariable<bool> CVarFog(TEXT("DroneSim.Brume"), true, TEXT("Montre la brume de la météo. Lu au début du vol."));
static TAutoConsoleVariable<bool> CVarMarks(TEXT("DroneSim.Reperes"), true, TEXT("Montre la manche à air et les drapeaux. Lu au début du vol."));

namespace
{
/** Au-delà, la brume ne se voit pas à l'échelle d'une carte : aucun coût. */
constexpr double ClearMetres = 10000;
/** La brume perd la moitié de sa densité tous les 500 m de haut. Supposé. */
constexpr float FogFalloff = 0.02f;
/** Tout ce qui suit est supposé : une image, sans effet sur le vol. */
constexpr double DistanceCm = 500, SockHeight = 300, FlagHeight = 150;
/** Retard de la toile sur le vent. */
constexpr double LagSeconds = 0.4;
/** Chaque bande demande un peu plus de vent que la précédente. La manche est droite à 7,7 m/s, comme sur un aérodrome. */
constexpr double SockBandMps = 1.54, FlagBandMps = 0.8;
constexpr int32 SockBands = 5, FlagBands = 4;
/** Une toile pendante n'est jamais tout à fait verticale. */
constexpr double FullDroop = 82;
}

FRotator DroneSim::WindTurn(const FVector& Wind, double Droop)
{
	const double Flat[3] = { Wind.X, Wind.Y, 0 };
	return FRotator(-Droop, ToUnreal(Flat).Rotation().Yaw, 0);
}

FRotator DroneSim::SunTurn(double ElevationDeg, double AzimuthDeg)
{
	const double Up = FMath::DegreesToRadians(ElevationDeg), Turn = FMath::DegreesToRadians(AzimuthDeg);
	// La lumière s'éloigne du soleil.
	const double Way[3] = { -FMath::Sin(Turn) * FMath::Cos(Up), -FMath::Cos(Turn) * FMath::Cos(Up), -FMath::Sin(Up) };
	return ToUnreal(Way).Rotation();
}

double DroneSim::FogDensity(double VisibilityMetres)
{
	// Unreal garde 2^(-densité / 1000 × distance en cm).
	return -1000 * FMath::Log2(0.05) / (100 * VisibilityMetres);
}

bool DroneSim::HasFog(const DsWeather& Weather)
{
	return Weather.visibility_m < ClearMetres && CVarFog.GetValueOnGameThread();
}

FString DroneSim::WindText(const DsWeather& Weather, bool bEnglish)
{
	if (Weather.closed)
	{
		return FString();
	}
	if (Weather.gust_mps <= 0)
	{
		return Said(TEXT("meteo.aucun_vent"), bEnglish);
	}
	static const TCHAR* const From[] = { TEXT("vent.n"), TEXT("vent.nne"), TEXT("vent.ne"), TEXT("vent.ene"), TEXT("vent.e"), TEXT("vent.ese"), TEXT("vent.se"), TEXT("vent.sse"),
		TEXT("vent.s"), TEXT("vent.sso"), TEXT("vent.so"), TEXT("vent.oso"), TEXT("vent.o"), TEXT("vent.ono"), TEXT("vent.no"), TEXT("vent.nno") };
	const int32 Rank = ((FMath::RoundToInt32(Weather.wind_from_deg / 22.5) % 16) + 16) % 16;
	return Said(TEXT("meteo.vent"), bEnglish,
		{ { TEXT("vent"), FString::Printf(TEXT("%.0f"), Weather.wind_mps) }, { TEXT("direction"), Said(From[Rank], bEnglish) }, { TEXT("rafale"), FString::Printf(TEXT("%.0f"), Weather.gust_mps) } });
}

ADroneWeather::ADroneWeather()
{
	PrimaryActorTick.bCanEverTick = true;
	// Après le drone, qui met à jour la simulation.
	PrimaryActorTick.TickGroup = TG_PostPhysics;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Centre"));
}

void ADroneWeather::Show(const DsWeather& Weather, ADirectionalLight& Sun, bool bIndoors, float Haze)
{
	if (bIndoors)
	{
		return;
	}
	// Sinon, le soleil de la carte reste.
	if (Weather.has_sun)
	{
		Sun.SetActorRotation(DroneSim::SunTurn(Weather.sun_elevation_deg, Weather.sun_azimuth_deg));
	}
	if (DroneSim::HasFog(Weather))
	{
		UExponentialHeightFogComponent* Fog = GetWorld()->SpawnActor<AExponentialHeightFog>()->GetComponent();
		Fog->SetFogDensity(DroneSim::FogDensity(Weather.visibility_m));
		Fog->SetFogHeightFalloff(FogFalloff);
		// Blanc gris dans toutes les directions, comme une vraie brume : le ciel la rendait bleue. Teinte supposée.
		Fog->SetSkyAtmosphereAmbientContributionColorScale(FLinearColor::Black);
		Fog->SetFogInscatteringColor(Haze * FLinearColor(0.55f, 0.58f, 0.62f));
	}
	bMarks = CVarMarks.GetValueOnGameThread();
}

UStaticMeshComponent* ADroneWeather::Add(const TCHAR* Shape, const FLinearColor& Color)
{
	auto* Part = NewObject<UStaticMeshComponent>(this);
	Part->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, *FString::Printf(TEXT("/Engine/BasicShapes/%s.%s"), Shape, Shape)));
	Part->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	DroneSim::Paint(*Part, Color);
	Part->SetupAttachment(RootComponent);
	Part->RegisterComponent();
	return Part;
}

void ADroneWeather::Plant(const FVector& Start, double Heading)
{
	TArray<FVector> Route = { Start };
	if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map)
	{
		for (const FVector& P : Map->GetRoute())
		{
			Route.Add(FVector(100 * P.X, -100 * P.Y, 100 * P.Z));
		}
	}
	else
	{
		TArray<ADroneGate*> Gates;
		for (TActorIterator<ADroneGate> It(GetWorld()); It; ++It)
		{
			Gates.Add(*It);
		}
		Gates.Sort([](const ADroneGate& A, const ADroneGate& B) { return A.Order < B.Order; });
		for (const ADroneGate* Gate : Gates)
		{
			Route.Add(Gate->GetActorLocation());
		}
	}
	auto IsFree = [&](const FVector& Foot, double Height)
	{
		for (int32 i = 0; i < Route.Num(); ++i)
		{
			const FVector A(Route[i].X, Route[i].Y, 0), B(Route[(i + 1) % Route.Num()].X, Route[(i + 1) % Route.Num()].Y, 0);
			if (FMath::PointDistToSegment(FVector(Foot.X, Foot.Y, 0), A, B) < 200)
			{
				return false;
			}
		}
		for (const FCloth& Other : Cloths)
		{
			if (FVector::Dist2D(Other.Top, Foot) < 300)
			{
				return false;
			}
		}
		// Rien à portée de la toile.
		return DroneSim::DistanceToSurface(*GetWorld(), Foot + FVector(0, 0, Height)) > 0.9 * FMath::Min(Height, 170.0);
	};
	// Devant le pilote d'abord, pour être vus avant de décoller.
	for (const double Turn : { 35.0, -35.0, 55.0, -55.0, 75.0, -75.0, 100.0, -100.0, 140.0, -140.0, 180.0 })
	{
		if (Cloths.Num() == 3)
		{
			break;
		}
		const bool bFlag = Cloths.Num() > 0;
		const double Height = bFlag ? FlagHeight : SockHeight;
		const FVector Foot = Start + DistanceCm * FRotator(0, Heading + Turn, 0).Vector();
		if (!IsFree(Foot, Height))
		{
			continue;
		}
		// Le pied dépasse sous le sol : le terrain n'est pas toujours plat.
		UStaticMeshComponent* Pole = Add(TEXT("Cylinder"), FLinearColor(0.6f, 0.6f, 0.6f));
		constexpr double Below = 100;
		Pole->SetWorldLocation(Foot + FVector(0, 0, (Height - Below) / 2));
		Pole->SetWorldScale3D(FVector(0.03, 0.03, (Height + Below) / 100));
		FCloth& Cloth = Cloths.AddDefaulted_GetRef();
		Cloth.Top = Foot + FVector(0, 0, Height);
		Cloth.bFlag = bFlag;
		for (int32 i = 0; i < (bFlag ? FlagBands : SockBands); ++i)
		{
			Cloth.Bands.Add(Add(bFlag ? TEXT("Cube") : TEXT("Cylinder"), bFlag || i % 2 == 0 ? FLinearColor(1, 0.2f, 0) : FLinearColor(0.9f, 0.9f, 0.9f)));
		}
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_REPERES poses=%d"), Cloths.Num());
}

void ADroneWeather::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	const UGameInstance* Game = GetGameInstance();
	auto* Sim = Game ? Game->GetSubsystem<UDroneSimSubsystem>() : nullptr;
	if (!bMarks || !Sim || !Sim->IsFlying())
	{
		return;
	}
	const DsSeatState& State = Sim->GetState();
	if (!bPlanted)
	{
		bPlanted = true;
		Plant(DroneSim::ToUnreal(State.position_m), DroneSim::ToUnreal(State.attitude_wxyz).Rotator().Yaw);
	}
	TArray<FVector> Places;
	for (const FCloth& Cloth : Cloths)
	{
		Places.Add(Cloth.Top);
	}
	const TArray<FVector> Winds = Sim->SampleWind(Places);
	const double Blend = 1 - FMath::Exp(-DeltaSeconds / LagSeconds);
	for (int32 k = 0; k < Winds.Num(); ++k)
	{
		FCloth& Cloth = Cloths[k];
		Cloth.Wind += Blend * (Winds[k] - Cloth.Wind);
		const double Speed = Cloth.Wind.Size2D(), Length = Cloth.bFlag ? 18 : 30;
		FVector At = Cloth.Top;
		for (int32 i = 0; i < Cloth.Bands.Num(); ++i)
		{
			const double Lift = FMath::Min(1.0, Speed / ((Cloth.bFlag ? FlagBandMps : SockBandMps) * (i + 1)));
			FRotator Turn = DroneSim::WindTurn(Cloth.Wind, FullDroop * (1 - Lift));
			// La toile bat, de plus en plus vers son bout. Le temps du vol : arrêtée en pause.
			Turn.Yaw += (Cloth.bFlag ? 6 : 2) * i * Lift * FMath::Sin(State.time_s * (4 + Speed) - 1.3 * i + k);
			const FVector Way = Turn.Vector();
			UStaticMeshComponent* Band = Cloth.Bands[i];
			if (Cloth.bFlag)
			{
				Band->SetWorldLocationAndRotation(At + Way * Length / 2 - Turn.RotateVector(FVector(0, 0, 20)), Turn);
				Band->SetWorldScale3D(FVector(Length / 100, 0.008, 0.4));
			}
			else
			{
				const double Wide = 0.34 - 0.04 * i;
				Band->SetWorldLocationAndRotation(At + Way * Length / 2, FRotationMatrix::MakeFromZ(Way).ToQuat());
				Band->SetWorldScale3D(FVector(Wide, Wide, Length / 100));
			}
			At += Way * Length;
		}
	}
}
