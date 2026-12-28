// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLook.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneWeather.h"
#include "Engine/CollisionProfile.h"
#include "Engine/DirectionalLight.h"
#include "Engine/PostProcessVolume.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/PackageName.h"

static const FDroneLook AllLooks[] = {
	// Clair : les valeurs d'avant les ambiances. Le soleil éclaire l'ouest et le nord.
	{ TEXT(""), FRotator(-38, 30, 0), 10, 0, FLinearColor(0.16f, 0.155f, 0.14f), nullptr, FLinearColor(0.74f, 0.80f, 0.83f), FLinearColor(0.74f, 0.80f, 0.83f), 0, 1, 1, 0, 0, { FColor(0xd8, 0xf1, 0xfb), FColor(0x8f, 0xd0, 0xf5), FColor(0x4d, 0x9f, 0xe6) } },
	// Couvert : aucun soleil direct, la lumière vient de tout le ciel.
	{ TEXT("overcast"), FRotator(-55, 30, 0), 0, 0, FLinearColor(0.34f, 0.33f, 0.31f), TEXT("/Game/Decor/M_CielCouvert"), FLinearColor(1.28f, 1.312f, 1.344f), FLinearColor(1.28f, 1.312f, 1.344f), 0, 0.85f, 1.05f, 1, 250, { FColor(0xee, 0xf1, 0xf6), FColor(0xcd, 0xd5, 0xe2), FColor(0xaa, 0xb6, 0xcb) } },
	{ TEXT("evening"), FRotator(-15, 38, 0), 7, 4300, FLinearColor(0.20f, 0.15f, 0.10f), TEXT("/Game/Decor/M_CielSoir"), FLinearColor(0.336f, 0.32f, 0.368f), FLinearColor(0.84f, 0.496f, 0.256f), -0.3f, 0.98f, 1.05f, 0.8f, 120, { FColor(0xff, 0xe3, 0xb0), FColor(0xf9, 0xb3, 0x8a), FColor(0x8f, 0x7f, 0xc0) } },
	// Nuit : la lune à la place du soleil, quarante fois plus faible, à 40° de haut comme dans le ciel peint. Tout est à régler dans le jeu.
	{ TEXT("night"), FRotator(-40, 30, 0), 0.25f, 8000, FLinearColor(0.004f, 0.005f, 0.007f), TEXT("/Game/Decor/M_CielNuit"), FLinearColor(0.012f, 0.015f, 0.024f), FLinearColor(0.012f, 0.015f, 0.024f), 0, 0.85f, 1.05f, 0.8f, 120, { FColor(0x4a, 0x58, 0x86), FColor(0x2c, 0x37, 0x63), FColor(0x18, 0x1f, 0x42) }, 0.03f, 0.125f, 0.5f },
};

const FDroneLook& DroneSim::ChooseLook(const FString& Id, const DsWeather* Weather)
{
	FString Wanted = Id;
	if (Weather && (Weather->has_sun || Weather->has_cloud_cover))
	{
		// Le jeu ne dessine que deux ciels : à partir de cinq huitièmes de nuages, le couvert. Seuil supposé.
		Wanted = Weather->has_cloud_cover && Weather->cloud_cover >= 0.625 ? TEXT("overcast") : TEXT("");
	}
	const FDroneLook* Found = Algo::FindByPredicate(AllLooks, [&Wanted](const FDroneLook& One) { return Wanted.Equals(One.Id, ESearchCase::CaseSensitive); });
	// Sans ciel peint installé, l'ambiance serait un ciel noir.
	return Found && (!Found->Dome || FPackageName::DoesPackageExist(Found->Dome)) ? *Found : AllLooks[0];
}

static APostProcessVolume& AddImage(UWorld& World)
{
	auto* Image = World.SpawnActor<APostProcessVolume>();
	Image->bUnbound = true;
	return *Image;
}

void DroneSim::ShowLook(const FDroneLook& Look, ADirectionalLight& Sun, ASkyLight& Sky)
{
	UWorld& World = *Sun.GetWorld();
	auto* Light = Cast<UDirectionalLightComponent>(Sun.GetLightComponent());
	// L'angle donné à la création s'ajoute à celui de l'objet : on le remplace.
	Sun.SetActorRotation(Look.Sun);
	Light->SetIntensity(Look.SunLight);
	Light->SetVisibility(Look.SunLight > 0);
	if (Look.SunKelvin > 0)
	{
		Light->SetUseTemperature(true);
		Light->SetTemperature(Look.SunKelvin);
	}
	Sky.GetLightComponent()->SetLowerHemisphereColor(Look.Ground);
	if (!Look.Dome)
	{
		World.SpawnActor<ASkyAtmosphere>();
		return;
	}
	// 100 km de rayon : plus loin que le sol lointain.
	auto* Dome = World.SpawnActor<AStaticMeshActor>();
	Dome->SetMobility(EComponentMobility::Movable);
	UStaticMeshComponent* Shape = Dome->GetStaticMeshComponent();
	Shape->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere")));
	Shape->SetMaterial(0, LoadObject<UMaterialInterface>(nullptr, Look.Dome));
	Shape->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	Shape->SetCastShadow(false);
	Dome->SetActorScale3D(FVector(200000));
	FPostProcessSettings& Image = AddImage(World).Settings;
	Image.bOverride_AutoExposureBias = Image.bOverride_ColorSaturation = Image.bOverride_ColorContrast = true;
	Image.bOverride_AmbientOcclusionIntensity = Image.bOverride_AmbientOcclusionRadius = true;
	Image.AutoExposureBias = Look.Exposure;
	if (Look.Darkest < Look.Brightest)
	{
		Image.bOverride_AutoExposureMinBrightness = Image.bOverride_AutoExposureMaxBrightness = true;
		Image.AutoExposureMinBrightness = Look.Darkest;
		Image.AutoExposureMaxBrightness = Look.Brightest;
	}
	Image.ColorSaturation = FVector4(1, 1, 1, Look.Saturation);
	Image.ColorContrast = FVector4(1, 1, 1, Look.Contrast);
	Image.AmbientOcclusionIntensity = Look.Creases;
	Image.AmbientOcclusionRadius = Look.CreaseRadius;
}

void DroneSim::ShowInk(UWorld& World, const FDroneLook& Look)
{
	const TCHAR* Path = TEXT("/Game/Decor/Manga/M_Encre");
	if (UMaterialInterface* Ink = FPackageName::DoesPackageExist(Path) ? LoadObject<UMaterialInterface>(nullptr, Path) : nullptr)
	{
		auto* Mine = UMaterialInstanceDynamic::Create(Ink, &World);
		const TCHAR* Names[] = { TEXT("CielBas"), TEXT("CielMilieu"), TEXT("CielHaut") };
		for (int32 i = 0; i < UE_ARRAY_COUNT(Names); ++i)
		{
			// Couleurs d'écran : FLinearColor(FColor) les assombrirait.
			Mine->SetVectorParameterValue(Names[i], Look.Bands[i].ReinterpretAsLinear());
		}
		FPostProcessSettings& Image = AddImage(World).Settings;
		// Un bord d'image assombri passerait pour de l'ombre : une tache ronde qui suit le regard.
		Image.bOverride_VignetteIntensity = Image.bOverride_AmbientOcclusionIntensity = true;
		Image.VignetteIntensity = Image.AmbientOcclusionIntensity = 0;
		Image.AddBlendable(Mine, 1);
	}
}

void DroneSim::TintHorizon(UMaterialInstanceDynamic& Ground, const FDroneLook& Look, const DsWeather* Weather)
{
	const bool bFog = Weather && HasFog(*Weather);
	Ground.SetVectorParameterValue(TEXT("Horizon"), Look.Horizon);
	Ground.SetVectorParameterValue(TEXT("HorizonSoleil"), Look.HorizonSun);
	Ground.SetScalarParameterValue(TEXT("Fondu"), bFog ? 0 : 1);
}
