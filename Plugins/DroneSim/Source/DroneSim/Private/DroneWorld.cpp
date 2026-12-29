// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneWorld.h"

#include "Algo/Find.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/LightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneMap.h"
#include "DroneSimTexts.h"
#include "DroneWeather.h"
#include "Engine/CollisionProfile.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"

namespace
{
/** Air de base du simulateur : densité puis vitesse du son. */
constexpr double EarthAir = 1.225 * 340;
/** Côté du sol lointain, en mètres [supposé]. */
constexpr double FarMetres = 8000;

/** Aspect d'un ciel. Teintes toutes supposées : le décor réel vient avec les cartes. */
struct FWorldLook
{
	const TCHAR* Sky;
	FLinearColor Ground;
	/** Part de la lumière du soleil : l'inverse du carré de la distance ; sur Titan, la brume en retire encore [supposé]. */
	float Sun;
	/** Vrai : le ciel est noir et les ombres ne reçoivent aucune lumière du ciel. */
	bool bBlack;
	/** Teinte du ciel, et brume si `Visibility` n'est pas nulle, en mètres. */
	FLinearColor Air;
	double Visibility;
};
const FWorldLook WorldLooks[] = {
	{ TEXT("mars"), FLinearColor(0.36f, 0.16f, 0.07f), 0.43f, false, FLinearColor(1, 0.72f, 0.48f), 0 },
	{ TEXT("titan"), FLinearColor(0.12f, 0.07f, 0.03f), 0.05f, false, FLinearColor(1, 0.50f, 0.14f), 10000 },
	{ TEXT("lune"), FLinearColor(0.12f, 0.12f, 0.12f), 1, true, FLinearColor::Black, 0 },
};

const FWorldLook* FindLook(const FString& Sky)
{
	return Algo::FindByPredicate(WorldLooks, [&](const FWorldLook& L) { return Sky.Equals(L.Sky, ESearchCase::CaseSensitive); });
}

/** Texte d'un champ de l'API, terminé par un zéro. */
template <int32 N>
FString Text(const uint8 (&Field)[N])
{
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Field));
}
}

bool DroneSim::ReadWorld(const DsCatalog& Catalog, const FString& Id, FDroneWorld& Out, FString& OutWhy)
{
	const DsApi* Api = DroneSim::Api();
	DsSession* Reader = nullptr;
	if (Api->create(nullptr, &Reader) != DS_OK)
	{
		OutWhy = Said(TEXT("refus.ouverture"), IsEnglish());
		return false;
	}
	DsWorld Read = {};
	const bool bRead = Api->load_world(Reader, &Catalog, TCHAR_TO_UTF8(*Id)) == DS_OK && Api->get_world(Reader, &Read) == DS_OK;
	if (bRead)
	{
		Out = { Text(Read.drone), Text(Read.sky), Text(Read.about_fr), Text(Read.about_en), Read.gravity, Read.rho, Read.sound_speed, Read.wind_max_mps, Read.start_height_m };
	}
	else
	{
		char Why[512] = {};
		Api->last_error(Reader, Why, sizeof(Why));
		OutWhy = UTF8_TO_TCHAR(Why);
	}
	Api->destroy(Reader);
	return bRead;
}

FString DroneSim::EarthProblem(const DsCatalog& Catalog, const FString& Drone, DsVehicle& Out)
{
	Out = {};
	const DsApi* Api = DroneSim::Api();
	DsSession* Reader = nullptr;
	if (Api->create(nullptr, &Reader) != DS_OK)
	{
		return Said(TEXT("refus.ouverture"), IsEnglish());
	}
	char Why[512] = {};
	if (Api->choose_vehicle(Reader, 0, &Catalog, TCHAR_TO_UTF8(*Drone)) != DS_OK || Api->get_vehicle(Reader, 0, &Out) != DS_OK)
	{
		Api->last_error(Reader, Why, sizeof(Why));
	}
	Api->destroy(Reader);
	return UTF8_TO_TCHAR(Why);
}

float DroneSim::SoundLevel(double Density, double SoundSpeed)
{
	// Supposé : l'amplitude suit la racine de densité × vitesse du son. Mars : un dixième. Jamais plus fort que sur Terre.
	return float(FMath::Sqrt(FMath::Clamp(Density * SoundSpeed / EarthAir, 0.0, 1.0)));
}

TOptional<FLinearColor> DroneSim::GroundColor(const FString& Sky)
{
	const FWorldLook* Look = FindLook(Sky);
	return Look ? Look->Ground : TOptional<FLinearColor>();
}

void DroneSim::ShowWorld(UWorld& World, const FString& Sky, double GroundCm, ADirectionalLight& Sun, ASkyLight& Light, ASkyAtmosphere& Air)
{
	const FWorldLook* Look = FindLook(Sky);
	if (!Look)
	{
		UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_CIEL inconnu : %s"), *Sky);
		return;
	}
	Sun.GetLightComponent()->SetIntensity(Look->Sun * Sun.GetLightComponent()->Intensity);
	Air.GetComponent()->SetVisibility(!Look->bBlack);
	Light.GetLightComponent()->SetVisibility(!Look->bBlack);
	Air.GetComponent()->SetSkyLuminanceFactor(Look->Air);
	if (Look->Visibility > 0)
	{
		UExponentialHeightFogComponent* Fog = World.SpawnActor<AExponentialHeightFog>()->GetComponent();
		Fog->SetFogDensity(FogDensity(Look->Visibility));
		Fog->SetSkyAtmosphereAmbientContributionColorScale(FLinearColor::Black);
		Fog->SetFogInscatteringColor(0.3f * Look->Air);
	}
	// Visible seulement : ni le drone, ni les contrôles de la carte ne le voient.
	auto* Far = World.SpawnActor<AStaticMeshActor>();
	Far->SetMobility(EComponentMobility::Movable);
	UStaticMeshComponent* Part = Far->GetStaticMeshComponent();
	Part->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Plane.Plane")));
	Part->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	Paint(*Part, Look->Ground);
	Far->SetActorTransform(FTransform(FRotator::ZeroRotator, FVector(0, 0, GroundCm), FVector(FarMetres, FarMetres, 1)));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CIEL %s"), *Sky);
}
