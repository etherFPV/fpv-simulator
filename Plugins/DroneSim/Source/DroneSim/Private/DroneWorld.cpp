// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneWorld.h"

#include "Algo/Find.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/LightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneMap.h"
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
struct FLook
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
const FLook Looks[] = {
	{ TEXT("mars"), FLinearColor(0.36f, 0.16f, 0.07f), 0.43f, false, FLinearColor(1, 0.72f, 0.48f), 0 },
	{ TEXT("titan"), FLinearColor(0.12f, 0.07f, 0.03f), 0.05f, false, FLinearColor(1, 0.50f, 0.14f), 10000 },
	{ TEXT("lune"), FLinearColor(0.12f, 0.12f, 0.12f), 1, true, FLinearColor::Black, 0 },
};

const FLook* FindLook(const FString& Sky)
{
	return Algo::FindByPredicate(Looks, [&](const FLook& L) { return Sky.Equals(L.Sky, ESearchCase::CaseSensitive); });
}

/** Texte d'un champ de l'API, terminé par un zéro. */
template <int32 N>
FString Text(const uint8 (&Field)[N])
{
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Field));
}
}

TArray<FDroneWorld> DroneSim::ReadWorlds(const DsCatalog& Catalog)
{
	TArray<FDroneWorld> Worlds;
	const DsApi* Api = DroneSim::Api();
	DsCatalogView View = {};
	DsSession* Reader = nullptr;
	if (Api->catalog_view(&Catalog, &View) != DS_OK || Api->create(nullptr, &Reader) != DS_OK)
	{
		return Worlds;
	}
	for (const DsContent& One : MakeArrayView(View.contents, View.count))
	{
		if (FCStringAnsi::Strcmp(One.kind, "world") != 0)
		{
			continue;
		}
		FDroneWorld& New = Worlds.AddDefaulted_GetRef();
		New.Id = UTF8_TO_TCHAR(One.id);
		New.TitleFr = UTF8_TO_TCHAR(One.title_fr);
		New.TitleEn = UTF8_TO_TCHAR(One.title_en);
		DsWorld Read = {};
		if (Api->load_world(Reader, &Catalog, One.id) != DS_OK || Api->get_world(Reader, &Read) != DS_OK)
		{
			char Why[512] = {};
			Api->last_error(Reader, Why, sizeof(Why));
			New.Problem = UTF8_TO_TCHAR(Why);
			continue;
		}
		New.Drone = Text(Read.drone);
		New.Sky = Text(Read.sky);
		New.AboutFr = Text(Read.about_fr);
		New.AboutEn = Text(Read.about_en);
		New.Gravity = Read.gravity;
		New.Density = Read.rho;
		New.SoundSpeed = Read.sound_speed;
		New.WindMax = Read.wind_max_mps;
		New.StartHeight = Read.start_height_m;
	}
	Api->destroy(Reader);
	return Worlds;
}

bool DroneSim::FliesOnEarth(const DsCatalog& Catalog, const FString& Drone)
{
	const DsApi* Api = DroneSim::Api();
	DsSession* Reader = nullptr;
	if (Api->create(nullptr, &Reader) != DS_OK)
	{
		return false;
	}
	const bool bFlies = Api->choose_vehicle(Reader, 0, &Catalog, TCHAR_TO_UTF8(*Drone)) == DS_OK;
	Api->destroy(Reader);
	return bFlies;
}

float DroneSim::SoundLevel(double Density, double SoundSpeed)
{
	// Supposé : l'amplitude suit la racine de densité × vitesse du son. Mars : un dixième. Jamais plus fort que sur Terre.
	return float(FMath::Sqrt(FMath::Clamp(Density * SoundSpeed / EarthAir, 0.0, 1.0)));
}

TOptional<FLinearColor> DroneSim::GroundColor(const FString& Sky)
{
	const FLook* Look = FindLook(Sky);
	return Look ? Look->Ground : TOptional<FLinearColor>();
}

void DroneSim::ShowWorld(UWorld& World, const FString& Sky, double GroundCm, ADirectionalLight& Sun, ASkyLight& Light, ASkyAtmosphere& Air)
{
	const FLook* Look = FindLook(Sky);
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
