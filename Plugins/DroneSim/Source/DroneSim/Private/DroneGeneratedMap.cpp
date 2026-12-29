// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneGeneratedMap.h"

#include "Components/HierarchicalInstancedStaticMeshComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "DroneFall.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "DroneSimTexts.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/PlatformTime.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Misc/PackageName.h"
#include "StaticMeshAttributes.h"

namespace
{
/** Aspect par rang de matériau, dans l'ordre de map-core. Sans l'image ou le modèle, la couleur unie. */
struct FLook
{
	const TCHAR* Name;
	FLinearColor Color;
	/** Vrai : modèle 3D affiché à la place de sa forme simple, à moins de 5 cm d'elle. */
	bool bModel = false;
	/** Rotation du modèle vers le repère de la forme simple. */
	FRotator Turn = FRotator::ZeroRotator;
	/** Milieu du modèle dans son fichier, en cm. */
	FVector Middle = FVector::ZeroVector;
};
const FLook Looks[] = {
	{ TEXT("Sol"), FLinearColor(0.10f, 0.16f, 0.07f) },
	{ nullptr, FLinearColor(1, 0.25f, 0) },
	{ TEXT("Beton"), FLinearColor(0.35f, 0.33f, 0.30f) },
	{ TEXT("Enduit"), FLinearColor(0.50f, 0.46f, 0.40f) },
	{ nullptr, FLinearColor(0.06f, 0.06f, 0.07f) },
	{ TEXT("FutRouge"), FLinearColor(0.35f, 0.05f, 0.03f), true },
	{ TEXT("FutBleu"), FLinearColor(0.04f, 0.10f, 0.25f), true },
	{ TEXT("Pneu"), FLinearColor(0.02f, 0.02f, 0.02f), true, FRotator(0, 0, 90), FVector(0, 8.25, 0) },
	{ TEXT("Tuyau"), FLinearColor(0.25f, 0.12f, 0.06f), true, FRotator(90, 0, 0), FVector(-60, -2.5, -2.5) },
	// Intérieur : plâtre, parquet, carrelage, tissu, verre. Couleurs unies ; LightHouse donne le jour au verre.
	{ nullptr, FLinearColor(0.70f, 0.68f, 0.63f) },
	{ nullptr, FLinearColor(0.32f, 0.18f, 0.09f) },
	{ nullptr, FLinearColor(0.45f, 0.47f, 0.48f) },
	{ nullptr, FLinearColor(0.08f, 0.16f, 0.24f) },
	{ nullptr, FLinearColor(0.55f, 0.65f, 0.68f) },
	// Plafonnier : AddLamp allume une lumière dessous.
	{ nullptr, FLinearColor(0.95f, 0.92f, 0.85f) },
	{ TEXT("Brique"), FLinearColor(0.30f, 0.13f, 0.08f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	// Roche, sable, glace : pas encore habillés.
	{ nullptr, FLinearColor(0.30f, 0.30f, 0.30f) },
	{ nullptr, FLinearColor(0.30f, 0.30f, 0.30f) },
	{ nullptr, FLinearColor(0.30f, 0.30f, 0.30f) },
	{ TEXT("Filet"), FLinearColor(0.05f, 0.05f, 0.05f) },
	// Suite solide d'un tronc, un rang par modèle d'arbre : en écorce si l'arbre n'est pas affiché.
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	{ TEXT("Bois"), FLinearColor(0.16f, 0.11f, 0.07f) },
	// Rang que ce jeu ne connaît pas encore : gris neutre.
	{ nullptr, FLinearColor(0.30f, 0.30f, 0.30f) },
};
constexpr uint32 GroundRank = 0, GateRank = 1, BarkRank = 16;
/** Rayon du bois au bas des modèles d'arbres, en cm : JOINT dans scripts/arbres.py. */
constexpr double TreeRadius = 33;
TAutoConsoleVariable<int32> CVarTrees(TEXT("DroneSim.Arbres"), 3, TEXT("0 : troncs seuls ; 1 : arbres ; 2 : arbres et leur ombre ; 3 : lisière autour de la carte en plus. Lu au chargement de la carte."));
TAutoConsoleVariable<int32> CVarHorizon(TEXT("DroneSim.Horizon"), 1, TEXT("Prolonge le sol jusqu'à l'horizon. 0 : non ; 1 : hors des forêts, où il coûte environ 0,1 ms par image ; 2 : partout, 1,5 ms de plus en forêt. Lu au début du vol."));
/** Relief autour de la carte, en cm : MARGIN_M dans map-core. */
constexpr double GroundMargin = 5000;
/** Lisière, en cm hors de la carte : sur ce relief, puis sur le lointain. */
constexpr double EdgeNear = 200, EdgeMiddle = 4500, EdgeFar = 12000;
/** Le sol d'une carte qui a des arbres. */
const FLook ForestGround = { TEXT("SousBois"), FLinearColor(0.09f, 0.08f, 0.04f) };
constexpr uint32 PlasterRank = 9;
constexpr uint32 GlassRank = 13;
constexpr uint32 LampRank = 14;
constexpr uint32 NetRank = 20;
/** Premier des six rangs de troncs solides, dans l'ordre des modèles d'AddTrees : TREES dans map-core. */
constexpr uint32 TopRank = 21;
/** Au-delà, une ombre par lampe coûterait trop cher : lumières sans ombre. */
constexpr int32 MaxShadowLamps = 2;
/** Sans unité dans Unreal : réglée à l'œil, pour que les ombres se lisent. */
constexpr float SoftLight = 12;
constexpr float BulbKelvin = 5000;
/** 1 500 lm dans toutes les directions. Le cône vers le bas garde cette force : le plafond n'a que la lumière douce. */
constexpr float BulbCandelas = 1500 / (4 * UE_PI), BulbCone = 80;
/** Clarté d'un plafonnier et d'une fenêtre, et jour voilé : réglés à l'œil, supposés. */
constexpr float LampGlow = 30, WindowGlow = 14;
const FLinearColor Daylight(0.78f, 0.90f, 1);
/** Châssis d'une fenêtre, en cm : largeur, et ce qui dépasse du verre. Pas plus de 5, règle des modèles. */
constexpr double FrameWide = 5, FrameOut = 3;
/** La lumière douce est plus bas que l'autre, en cm. */
constexpr double SoftBelow = 100;

const FLook& LookOf(uint32 Rank)
{
	return Looks[FMath::Min<uint32>(Rank, UE_ARRAY_COUNT(Looks) - 1)];
}

/** Du repère du modèle à celui de sa forme simple. */
FTransform ModelPlace(uint32 Rank)
{
	return FTransform(-LookOf(Rank).Middle) * FTransform(LookOf(Rank).Turn);
}

/** Nul si la forme n'a pas de modèle, ou s'il n'est pas installé. */
UStaticMesh* FindModel(uint32 Rank)
{
	const FString Path = FString::Printf(TEXT("/Game/Decor/SM_%s"), LookOf(Rank).Name);
	return LookOf(Rank).bModel && FPackageName::DoesPackageExist(Path) ? LoadObject<UStaticMesh>(nullptr, *Path) : nullptr;
}

/** Le visuel ne doit pas s'écarter de l'obstacle de plus de 5 cm. */
bool Fits(const UStaticMesh& Model, uint32 Rank, const FBox& Simple)
{
	const FBox Seen = Model.GetBoundingBox().TransformBy(ModelPlace(Rank));
	const double Gap = FMath::Max((Seen.Min - Simple.Min).GetAbsMax(), (Seen.Max - Simple.Max).GetAbsMax());
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_MODELE %s ecart_cm=%.1f"), LookOf(Rank).Name, Gap);
	return Gap <= 5;
}

/** Vrai si la surface a une image, installée par scripts/decors.sh. */
bool Dress(UMeshComponent& Component, uint32 Rank, bool bManga, bool bForest = false)
{
	const FLook& Look = bForest && Rank == GroundRank ? ForestGround : LookOf(Rank);
	if (Look.Name && !Look.bModel)
	{
		const FString Flat = FString::Printf(TEXT("/Game/Decor/Manga/MI_%s"), Look.Name), Real = FString::Printf(TEXT("/Game/Decor/MI_%s"), Look.Name);
		const FString& Path = bManga && FPackageName::DoesPackageExist(Flat) ? Flat : Real;
		UMaterialInterface* Material = FPackageName::DoesPackageExist(Path) ? LoadObject<UMaterialInterface>(nullptr, *Path) : nullptr;
		if (Material)
		{
			Component.SetMaterial(0, Material);
			return true;
		}
	}
	DroneSim::Paint(Component, Look.Color);
	return false;
}
}

DroneSim::FSurfaceAxes::FSurfaceAxes(const FVector& Normal)
{
	const FVector N = Normal.GetAbs();
	if (N.Z >= N.X && N.Z >= N.Y)
	{
		U = FVector::XAxisVector;
		V = FVector::YAxisVector;
		return;
	}
	U = N.X >= N.Y ? FVector::YAxisVector : FVector::XAxisVector;
	V = -FVector::ZAxisVector;
}

ADroneGeneratedMap::ADroneGeneratedMap()
{
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.bStartWithTickEnabled = false;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Origine"));
}

void ADroneGeneratedMap::EndPlay(const EEndPlayReason::Type Reason)
{
	if (Package)
	{
		DroneSim::Api()->close_package(Package);
		Package = nullptr;
	}
	Super::EndPlay(Reason);
}

void FDroneReadMap::Close()
{
	if (Package)
	{
		DroneSim::Api()->close_package(Package);
		Package = nullptr;
	}
}

FDroneReadMap FDroneReadMap::Read(const FString& Choice, const DsCatalog* Catalog)
{
	const DsApi* Api = DroneSim::Api();
	FDroneReadMap Out;
	if (!Api)
	{
		Out.Error = DroneSim::LoadError();
		return Out;
	}
	char Why[512] = {};
	const double Start = FPlatformTime::Seconds();
	// Un identifiant ne commence jamais par « / ».
	const int32 Code = Choice.StartsWith(TEXT("/")) ? Api->open_package(TCHAR_TO_UTF8(*Choice), &Out.Package, Why, sizeof(Why))
													: Api->open_map(Catalog, TCHAR_TO_UTF8(*Choice), &Out.Package, Why, sizeof(Why));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CARTE lecture_ms=%.2f"), 1000 * (FPlatformTime::Seconds() - Start));
	if (Code != DS_OK)
	{
		UE_LOG(LogDroneSim, Warning, TEXT("Carte refusée : %s"), UTF8_TO_TCHAR(Why));
		Out.Error = DroneSim::RefusalText(Code, TEXT("refus.carte"), DroneSim::IsEnglish(), DroneSim::FullId(Choice));
	}
	return Out;
}

/** Rayon du haut d'un tronc, en cm. */
static double TopRadius(const TArray<FVector>& Points)
{
	const FBox Box(Points);
	double Radius = 0;
	for (const FVector& Point : Points)
	{
		Radius = Point.Z > Box.Max.Z - 1 ? FMath::Max(Radius, FVector::Dist2D(Point, Box.GetCenter())) : Radius;
	}
	return Radius;
}

uint32 ADroneGeneratedMap::AddTrees(const TArray<FTransform>& Trunks, const TMap<uint32, TArray<FTransform>>& Tops)
{
	const double Start = FPlatformTime::Seconds();
	static const TCHAR* Trees[][2] = {
		{ TEXT("/Game/Decor/SM_Arbre_Frene1"), TEXT("/Game/Decor/SM_Ombre_Frene1") }, { TEXT("/Game/Decor/SM_Arbre_Frene2"), TEXT("/Game/Decor/SM_Ombre_Frene2") },
		{ TEXT("/Game/Decor/SM_Arbre_Chene1"), TEXT("/Game/Decor/SM_Ombre_Chene1") }, { TEXT("/Game/Decor/SM_Arbre_Chene2"), TEXT("/Game/Decor/SM_Ombre_Chene2") },
		{ TEXT("/Game/Decor/SM_Arbre_Tremble"), TEXT("/Game/Decor/SM_Ombre_Tremble") }, { TEXT("/Game/Decor/SM_Arbre_Pin"), TEXT("/Game/Decor/SM_Ombre_Pin") } };
	static_assert(TopRank + UE_ARRAY_COUNT(Trees) + 1 == UE_ARRAY_COUNT(Looks));
	TArray<FTransform> Places[UE_ARRAY_COUNT(Trees)];
	for (const auto& [Kind, Spots] : Tops)
	{
		Places[Kind] = Spots;
	}
	for (const FTransform& Trunk : Trunks)
	{
		if (Tops.Num())
		{
			break;
		}
		// Tiré de sa place : le même arbre à chaque vol.
		FRandomStream Luck(GetTypeHash(FIntPoint(FMath::RoundToInt32(Trunk.GetLocation().X), FMath::RoundToInt32(Trunk.GetLocation().Y))));
		const int32 Kind = Luck.RandHelper(UE_ARRAY_COUNT(Trees));
		Places[Kind].Add(FTransform(FRotator(0, Luck.FRandRange(0.f, 360.f), 0), Trunk.GetLocation(), Trunk.GetScale3D()));
	}
	const int32 Detail = CVarTrees.GetValueOnGameThread();
	int32 Shown = 0;
	uint32 Kinds = 0;
	for (int32 k = 0; k < UE_ARRAY_COUNT(Trees); ++k)
	{
		// L'arbre sans son ombre, puis l'ombre d'une forme simple qu'on ne voit pas : celle des feuilles coûte trop.
		for (int32 i = 0; i < FMath::Min(Detail, 2); ++i)
		{
			UStaticMesh* Mesh = Places[k].Num() && FPackageName::DoesPackageExist(Trees[k][i]) ? LoadObject<UStaticMesh>(nullptr, Trees[k][i]) : nullptr;
			if (!Mesh)
			{
				continue;
			}
			auto* Component = NewObject<UHierarchicalInstancedStaticMeshComponent>(this, *FString::Printf(TEXT("%s%d"), i ? TEXT("Ombre") : TEXT("Arbre"), k));
			Component->SetupAttachment(RootComponent);
			Component->SetStaticMesh(Mesh);
			Component->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
			Component->SetCastShadow(i == 1);
			Component->SetHiddenInGame(i == 1);
			Component->bCastHiddenShadow = i == 1;
			Component->bAffectDistanceFieldLighting = false;
			Component->AddInstances(Places[k], false, true);
			Component->RegisterComponent();
			Shown += i ? 0 : Places[k].Num();
			Kinds |= 1u << k;
		}
	}
	if (Trunks.Num())
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ARBRES troncs=%d arbres=%d detail=%d ms=%.1f"), Trunks.Num(), Shown, Detail, 1000 * (FPlatformTime::Seconds() - Start));
	}
	return Kinds;
}

static const TCHAR* EdgeCards[] = { TEXT("/Game/Decor/SM_Lisiere_Frene1"), TEXT("/Game/Decor/SM_Lisiere_Frene2"), TEXT("/Game/Decor/SM_Lisiere_Chene1"),
	TEXT("/Game/Decor/SM_Lisiere_Chene2"), TEXT("/Game/Decor/SM_Lisiere_Tremble"), TEXT("/Game/Decor/SM_Lisiere_Pin") };

TArray<TArray<FTransform>> DroneSim::EdgeTrees(const FBox2D& Map, double Step, double Near, double Far)
{
	TArray<TArray<FTransform>> Places;
	Places.SetNum(UE_ARRAY_COUNT(EdgeCards));
	const FBox2D Outside = Map.ExpandBy(Far);
	for (int32 Row = 0; Row * Step < Outside.GetSize().Y; ++Row)
	{
		for (int32 Column = 0; Column * Step < Outside.GetSize().X; ++Column)
		{
			FRandomStream Luck(GetTypeHash(FIntPoint(Column, Row)));
			// Un tirage par ligne : l'ordre des paramètres d'un appel n'est pas fixé.
			const double X = Luck.FRand(), Y = Luck.FRand();
			const FVector2D At = Outside.Min + Step * FVector2D(Column + X, Row + Y);
			const double Away = FMath::Sqrt(Map.ComputeSquaredDistanceToPoint(At));
			if (Away >= Near && Away < Far)
			{
				const int32 Kind = Luck.RandHelper(Places.Num());
				const FRotator Turn(0, Luck.FRandRange(0.f, 360.f), 0);
				Places[Kind].Add(FTransform(Turn, FVector(At, 0), FVector(Luck.FRandRange(0.75f, 1.f))));
			}
		}
	}
	return Places;
}

void ADroneGeneratedMap::PlantEdge(const TCHAR* Name, const TArray<TArray<FTransform>>& Places)
{
	for (int32 k = 0; k < Places.Num(); ++k)
	{
		UStaticMesh* Mesh = Places[k].Num() && FPackageName::DoesPackageExist(EdgeCards[k]) ? LoadObject<UStaticMesh>(nullptr, EdgeCards[k]) : nullptr;
		if (!Mesh)
		{
			continue;
		}
		auto* Component = NewObject<UHierarchicalInstancedStaticMeshComponent>(this, *FString::Printf(TEXT("%s%d"), Name, k));
		Component->SetupAttachment(RootComponent);
		Component->SetStaticMesh(Mesh);
		Component->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
		Component->bAffectDistanceFieldLighting = false;
		Component->AddInstances(Places[k], false, true);
		Component->RegisterComponent();
	}
}

void ADroneGeneratedMap::AddEdge(const TCHAR* Name, double Near, double Far)
{
	const double Start = FPlatformTime::Seconds();
	const FBox2D Wood(TrunkSpots);
	if (TrunkSpots.Num() < 10 || CVarTrees.GetValueOnGameThread() < 3)
	{
		return;
	}
	// Hauteur du sol, par carrés de 4 m : le point le plus bas, un arbre enterré se voit moins qu'un arbre en l'air.
	constexpr double Cell = 400;
	auto CellOf = [](const FVector2D& At) { return FIntPoint(FMath::FloorToInt32(At.X / Cell), FMath::FloorToInt32(At.Y / Cell)); };
	TMap<FIntPoint, double> Low;
	FBox2D Soil(ForceInit);
	double Lowest = UE_DOUBLE_BIG_NUMBER;
	for (uint32 i = 0; i < View.map.instance_count; ++i)
	{
		const DsInstance& One = View.map.instances[i];
		if (View.map.meshes[One.mesh].material != GroundRank)
		{
			continue;
		}
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		for (const FVector& Corner : Corners[One.mesh])
		{
			const FVector At = Place.TransformPosition(Corner);
			Soil += FVector2D(At);
			double& Height = Low.FindOrAdd(CellOf(FVector2D(At)), At.Z);
			Height = FMath::Min(Height, At.Z);
			Lowest = FMath::Min(Lowest, At.Z);
		}
	}
	// Une carte fermée par des murs n'a pas de relief autour d'elle : pas de lisière.
	const FBox2D Map = Soil.ExpandBy(-GroundMargin);
	if (!Map.ExpandBy(100).IsInside(Wood))
	{
		return;
	}
	// Aussi serrés que ceux de la carte.
	TArray<TArray<FTransform>> Places = DroneSim::EdgeTrees(Map, FMath::Sqrt(Map.GetArea() / TrunkSpots.Num()), Near, Far);
	int32 Shown = 0;
	for (TArray<FTransform>& Kind : Places)
	{
		for (FTransform& Tree : Kind)
		{
			const FVector At = Tree.GetLocation();
			const double* Height = Low.Find(CellOf(Soil.GetClosestPointTo(FVector2D(At))));
			Tree.SetLocation(FVector(At.X, At.Y, Height ? *Height : Lowest));
		}
		Shown += Kind.Num();
	}
	PlantEdge(Name, Places);
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LISIERE de=%.0f a=%.0f arbres=%d ms=%.1f"), Near / 100, Far / 100, Shown, 1000 * (FPlatformTime::Seconds() - Start));
}

void ADroneGeneratedMap::Build(const FDroneReadMap& Read)
{
	Package = Read.Package;
	Error = Read.Error;
	if (!Package)
	{
		return;
	}
	const double Start = FPlatformTime::Seconds();
	DroneSim::Api()->package_view(Package, &View);
	const DsMap& Map = View.map;
	for (uint32 i = 0; i < Map.mesh_count; ++i)
	{
		bForest |= Map.meshes[i].material == BarkRank;
	}
	for (uint32 i = 0; i < Map.mesh_count; ++i)
	{
		AddShape(Map.meshes[i], i);
	}
	TArray<FTransform> Trunks;
	TMap<uint32, TArray<FTransform>> Tops;
	auto TopOf = [](const DsMesh& Mesh) { return Mesh.material - TopRank; };
	constexpr uint32 TopKinds = UE_ARRAY_COUNT(Looks) - 1 - TopRank;
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		Shapes[One.mesh]->AddInstance(Models[One.mesh] ? ModelPlace(Map.meshes[One.mesh].material) * Place : Place, true);
		const FBox Box = FBox(Corners[One.mesh]).TransformBy(Place);
		const DsMesh& Mesh = Map.meshes[One.mesh];
		if (TopOf(Mesh) < TopKinds)
		{
			Tops.FindOrAdd(TopOf(Mesh)).Add(Place);
		}
		// Un tronc couché n'a pas de feuillage.
		if (Mesh.material == BarkRank && Box.GetSize().Z > 3 * Box.GetSize().X)
		{
			TrunkSpots.Add(FVector2D(Box.GetCenter()));
			Trunks.Add(FTransform(FQuat::Identity, FVector(Box.GetCenter().X, Box.GetCenter().Y, Box.Max.Z), FVector(TopRadius(Corners[One.mesh]) * One.scale / TreeRadius)));
		}
		if (Mesh.material != GroundRank)
		{
			Scenery += Box;
			if (Mesh.material == LampRank)
			{
				const FVector Side = FBox(Corners[One.mesh]).GetSize() * One.scale / 100;
				LampSpots.Add({ FVector(Box.GetCenter().X, Box.GetCenter().Y, Box.Min.Z - 20), FMath::Max3(Side.X * Side.Y, Side.Y * Side.Z, Side.Z * Side.X) });
			}
		}
		else if (Mesh.triangle_count == 12 && bPlainGround)
		{
			AddSpeedLines(Box);
		}
	}
	bIndoors = FindIndoors();
	// Dehors, le jour, une lampe n'éclaire pas ; la nuit, ADroneNight s'en charge.
	for (int32 i = 0; bIndoors && i < FMath::Min(LampSpots.Num(), FDroneLampShare::MaxLit); ++i)
	{
		AddLamp(LampSpots[i].Under);
	}
	if (bIndoors)
	{
		LightHouse();
	}
	if (bIndoors && LampSpots.Num() > FDroneLampShare::MaxLit)
	{
		LampShare.Slots.SetNum(Bulbs.Num());
		SetActorTickEnabled(true);
	}
	const uint32 Kinds = AddTrees(Trunks, Tops);
	for (uint32 i = 0; i < Map.mesh_count; ++i)
	{
		// L'arbre montre le même bois. Sans lui, la forme reste visible : jamais d'obstacle invisible.
		if (TopOf(Map.meshes[i]) < TopKinds && Kinds >> TopOf(Map.meshes[i]) & 1)
		{
			Shapes[i]->SetVisibility(false);
		}
	}
	AddEdge(TEXT("Lisiere"), EdgeNear, EdgeMiddle);
	AddCables(Map);
	UE_LOG(LogDroneSim, Display, TEXT("Carte générée %s : %u maillages, %u objets, %u segments de câble, %u portiques, %d modèles, sol %s"), UTF8_TO_TCHAR(View.content_id), Map.mesh_count,
		Map.instance_count, Map.capsule_count, Map.gate_count, Models.FilterByPredicate([](bool bModel) { return bModel; }).Num(), bPlainGround ? TEXT("uni") : TEXT("avec image"));
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CARTE pose_ms=%.1f"), 1000 * (FPlatformTime::Seconds() - Start));
}

/** Sommet d'un maillage, en cm. */
static FVector CornerOf(const DsMesh& Mesh, uint32 Vertex)
{
	const float* V = Mesh.vertices + 3 * Vertex;
	return DroneSim::ToUnreal({ V[0], V[1], V[2] });
}

/** Sens d'un triangle. La réflexion retourne le produit vectoriel ; Unreal enroule dans l'autre sens : l'ordre reste. */
static FVector FacingOf(const DsMesh& Mesh, uint32 Triangle)
{
	const uint32* K = Mesh.triangles + 3 * Triangle;
	const FVector A = CornerOf(Mesh, K[0]);
	return ((CornerOf(Mesh, K[2]) - A) ^ (CornerOf(Mesh, K[1]) - A)).GetSafeNormal();
}

UStaticMesh* ADroneGeneratedMap::MakeAsset(const DsMesh& Mesh, TArray<FVector>& Points, const TArray<FVector>& Normals)
{
	FMeshDescription Description;
	FStaticMeshAttributes Attributes(Description);
	Attributes.Register();
	const FPolygonGroupID Group = Description.CreatePolygonGroup();
	const FName Slot(TEXT("Surface"));
	Attributes.GetPolygonGroupMaterialSlotNames()[Group] = Slot;
	for (uint32 t = 0; t < Mesh.triangle_count; ++t)
	{
		FVector P[3];
		for (int32 k = 0; k < 3; ++k)
		{
			P[k] = CornerOf(Mesh, Mesh.triangles[3 * t + k]);
		}
		Points.Append(P, 3);
		const FVector Flat = FacingOf(Mesh, t);
		const DroneSim::FSurfaceAxes Axes(Flat);
		TArray<FVertexInstanceID, TInlineAllocator<3>> Triangle;
		for (int32 k = 0; k < 3; ++k)
		{
			const FVector& Point = P[k];
			const FVector Normal = Normals.IsEmpty() ? Flat : Normals[Mesh.triangles[3 * t + k]];
			const FVector Tangent = (Axes.U - Normal * Axes.U.Dot(Normal)).GetSafeNormal();
			const FVertexID Vertex = Description.CreateVertex();
			Attributes.GetVertexPositions()[Vertex] = FVector3f(Point);
			const FVertexInstanceID Instance = Description.CreateVertexInstance(Vertex);
			Attributes.GetVertexInstanceNormals()[Instance] = FVector3f(Normal);
			Attributes.GetVertexInstanceTangents()[Instance] = FVector3f(Tangent);
			Attributes.GetVertexInstanceBinormalSigns()[Instance] = (Normal ^ Tangent).Dot(Axes.V) < 0 ? -1 : 1;
			Attributes.GetVertexInstanceUVs()[Instance] = Axes.At(Point);
			Triangle.Add(Instance);
		}
		Description.CreatePolygon(Group, Triangle);
	}
	UStaticMesh* Asset = NewObject<UStaticMesh>(this);
	FStaticMaterial& Material = Asset->GetStaticMaterials().Emplace_GetRef(nullptr, Slot);
#if WITH_EDITORONLY_DATA
	Material.ImportedMaterialSlotName = Slot;
#endif
	UStaticMesh::FBuildMeshDescriptionsParams Params;
	Params.bMarkPackageDirty = false;
	Params.bCommitMeshDescription = false;
	Params.bFastBuild = true;
	Asset->BuildFromMeshDescriptions({ &Description }, Params);
	return Asset;
}

void ADroneGeneratedMap::AddShape(const DsMesh& Mesh, uint32 Rank)
{
	// Le relief du terrain est arrondi ; les arêtes des bâtiments restent franches.
	TArray<FVector> Rounded;
	if (Mesh.material == GroundRank && Mesh.triangle_count > 12)
	{
		Rounded.SetNumZeroed(Mesh.vertex_count);
		for (uint32 k = 0; k < 3 * Mesh.triangle_count; ++k)
		{
			Rounded[Mesh.triangles[k]] += FacingOf(Mesh, k / 3);
		}
		for (FVector& One : Rounded)
		{
			One = One.GetSafeNormal();
		}
	}
	TArray<FVector>& Points = Corners.AddDefaulted_GetRef();
	UStaticMesh* Asset = MakeAsset(Mesh, Points, Rounded);
	UStaticMesh* Model = FindModel(Mesh.material);
	if (Model && !Fits(*Model, Mesh.material, FBox(Points)))
	{
		Model = nullptr;
	}
	Models.Add(Model != nullptr);

	// Un modèle détaillé a des versions allégées : seule la variante hiérarchique choisit par objet.
	UClass* Kind = Model ? UHierarchicalInstancedStaticMeshComponent::StaticClass() : UInstancedStaticMeshComponent::StaticClass();
	auto* Component = NewObject<UInstancedStaticMeshComponent>(this, Kind, *FString::Printf(TEXT("Forme%u"), Rank));
	Component->SetupAttachment(RootComponent);
	Component->SetStaticMesh(Model ? Model : Asset);
	Component->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	const bool bTinted = WorldGround && Mesh.material == GroundRank;
	if (bTinted)
	{
		DroneSim::Paint(*Component, *WorldGround);
	}
	const bool bImage = Model || (!bTinted && Dress(*Component, Mesh.material, bManga, bForest));
	bPlainGround &= Mesh.material != GroundRank || !bImage;
	// Des fils de 3 mm : leur ombre ne se verrait pas, celle d'une plaque pleine assombrirait tout.
	Component->SetCastShadow(Mesh.material != NetRank);
	if (Model)
	{
		// Plus loin, ces objets font moins de dix pixels.
		Component->SetCullDistances(8000, 10000);
	}
	Component->RegisterComponent();
	Shapes.Add(Component);
	if (Mesh.material == GateRank)
	{
		GateParts.Add(Component);
	}
	if (Mesh.material == LampRank)
	{
		LampParts.Add(Component);
	}
	if (Mesh.material == GlassRank)
	{
		GlassParts.Add(Component);
	}
	if (Mesh.material == GroundRank)
	{
		GroundParts.Add(Component);
	}
}

int32 ADroneGeneratedMap::WetGround(const FDroneRoofs& Roofs)
{
	int32 Wet = 0;
	FLinearColor Place;
	UTexture2D* Heights = Roofs.Draw(Place);
	for (UMeshComponent* Part : GroundParts)
	{
		UMaterialInterface* Dry = Part->GetMaterial(0);
		float Now = 0;
		// Un sol uni, ou un décor installé avant ce réglage, reste sec.
		if (Dry && Dry->GetScalarParameterValue(FMaterialParameterInfo(TEXT("Mouille")), Now))
		{
			// Le lointain a déjà sa matière à lui, teintée selon le ciel : la garder.
			UMaterialInstanceDynamic* Own = Cast<UMaterialInstanceDynamic>(Dry);
			Own = Own ? Own : UMaterialInstanceDynamic::Create(Dry, this);
			Own->SetScalarParameterValue(TEXT("Mouille"), 1);
			// Sans effet sur le lointain, qui n'a pas de toit.
			if (Heights)
			{
				Own->SetTextureParameterValue(TEXT("Toits"), Heights);
				Own->SetVectorParameterValue(TEXT("Place"), Place);
			}
			Part->SetMaterial(0, Own);
			++Wet;
		}
	}
	return Wet;
}

/** `Glow` nul : peint seulement. Le manga dessine la couleur des objets, et une matière lumineuse y sortirait noire. */
static void Shine(TConstArrayView<TObjectPtr<UInstancedStaticMeshComponent>> Parts, UMaterialInterface* Glow, const FLinearColor& Color, float Force)
{
	for (UInstancedStaticMeshComponent* Part : Parts)
	{
		if (!Glow)
		{
			DroneSim::Paint(*Part, Color);
			continue;
		}
		UMaterialInstanceDynamic* Mine = Part->CreateDynamicMaterialInstance(0, Glow);
		Mine->SetVectorParameterValue(TEXT("Teinte"), Color);
		Mine->SetScalarParameterValue(TEXT("Force"), Force);
	}
}

void ADroneGeneratedMap::LightLamps(UMaterialInterface& Glow)
{
	Shine(LampParts, bManga ? nullptr : &Glow, FLinearColor::MakeFromColorTemperature(DroneSim::LampKelvin), 1);
}

void ADroneGeneratedMap::LightHouse()
{
	const TCHAR* Path = TEXT("/Game/Decor/M_Portique");
	UMaterialInterface* Glow = !bManga && FPackageName::DoesPackageExist(Path) ? LoadObject<UMaterialInterface>(nullptr, Path) : nullptr;
	Shine(LampParts, Glow, FLinearColor::MakeFromColorTemperature(BulbKelvin), LampGlow);
	Shine(GlassParts, Glow, Daylight, WindowGlow);
	// Un châssis et un montant : sans eux, la fenêtre est un carré vide.
	auto* Frames = NewObject<UInstancedStaticMeshComponent>(this, TEXT("Chassis"));
	Frames->SetupAttachment(RootComponent);
	Frames->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube")));
	Frames->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	Frames->SetCastShadow(false);
	DroneSim::Paint(*Frames, LookOf(PlasterRank).Color);
	Frames->RegisterComponent();
	for (uint32 i = 0; i < View.map.instance_count; ++i)
	{
		const DsInstance& One = View.map.instances[i];
		if (View.map.meshes[One.mesh].material != GlassRank)
		{
			continue;
		}
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		const FBox Pane(Corners[One.mesh]);
		const FVector Size = Pane.GetSize();
		const int32 Wide = Size.X > Size.Y ? 0 : 1;
		auto Bar = [&](double Along, double Up, double Width, double Height)
		{
			FVector At = Pane.GetCenter(), Whole = Size + 2 * FrameOut;
			At[Wide] += Along;
			At.Z += Up;
			Whole[Wide] = Width;
			Whole.Z = Height;
			Frames->AddInstance(FTransform(FQuat::Identity, At, Whole / 100) * Place, true);
		};
		const double X = (Size[Wide] - FrameWide) / 2, Z = (Size.Z - FrameWide) / 2;
		for (const double Along : { -X, 0.0, X })
		{
			Bar(Along, 0, FrameWide, Size.Z);
		}
		Bar(0, -Z, Size[Wide], FrameWide);
		Bar(0, Z, Size[Wide], FrameWide);
	}
}

void ADroneGeneratedMap::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	const APlayerController* Player = GetWorld()->GetFirstPlayerController();
	const APawn* Pawn = Player ? Player->GetPawn() : nullptr;
	if (!Pawn)
	{
		return;
	}
	TArray<FVector> Places;
	for (const FLamp& Lamp : LampSpots)
	{
		Places.Add(Lamp.Under);
	}
	LampShare.Move(Places, Pawn->GetActorLocation(), DeltaSeconds);
	for (int32 i = 0; i < LampShare.Slots.Num(); ++i)
	{
		const FDroneLampShare::FSlot& Slot = LampShare.Slots[i];
		Bulbs[i]->SetIntensity(BulbCandelas * Slot.Strength);
		Softs[i]->SetIntensity(SoftLight * Slot.Strength);
		if (Slot.Spot != INDEX_NONE)
		{
			Bulbs[i]->SetRelativeLocation(Places[Slot.Spot]);
			Softs[i]->SetRelativeLocation(Places[Slot.Spot] - FVector(0, 0, SoftBelow));
		}
	}
}

void ADroneGeneratedMap::LightGates(UMaterialInterface& Glow)
{
	if (bManga)
	{
		return; // Leur orange peint y reste vif, même à l'ombre.
	}
	for (UInstancedStaticMeshComponent* Part : GateParts)
	{
		Part->SetMaterial(0, &Glow);
	}
}

UStaticMeshComponent* ADroneGeneratedMap::AddGround(const TCHAR* Name, const TArray<FVector>& Points, int32 Around, const TArray<FVector>& Normals)
{
	// Anneaux de `Around` points, du plus proche au plus loin, dans le sens antihoraire vu du nord en haut.
	TArray<float> Vertices;
	for (const FVector& Point : Points)
	{
		double Metres[3];
		DroneSim::ToMetres(Point, Metres);
		Vertices.Append({ float(Metres[0]), float(Metres[1]), float(Metres[2]) });
	}
	TArray<uint32> Triangles;
	for (int32 k = 0; k + Around < Points.Num(); ++k)
	{
		const int32 Next = (k + 1) % Around ? k + 1 : k + 1 - Around;
		for (const auto& [A, B, C] : { TTuple<int32, int32, int32>(k, k + Around, Next + Around), TTuple<int32, int32, int32>(k, Next + Around, Next) })
		{
			// Un anneau peut toucher le précédent dans un coin : pas de triangle plat.
			if (((Points[B] - Points[A]) ^ (Points[C] - Points[A])).SizeSquared() > 1)
			{
				Triangles.Append({ uint32(A), uint32(B), uint32(C) });
			}
		}
	}
	const DsMesh Mesh = { "horizon", Vertices.GetData(), Triangles.GetData(), uint32(Points.Num()), uint32(Triangles.Num() / 3), GroundRank, 0 };
	TArray<FVector> Unused;
	auto* Ground = NewObject<UStaticMeshComponent>(this, Name);
	Ground->SetupAttachment(RootComponent);
	Ground->SetStaticMesh(MakeAsset(Mesh, Unused, Normals));
	Ground->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	Ground->SetCastShadow(false);
	Ground->bAffectDynamicIndirectLighting = false;
	Ground->bAffectDistanceFieldLighting = false;
	Ground->SetReceivesDecals(false);
	Dress(*Ground, GroundRank, bManga, bForest);
	Ground->RegisterComponent();
	GroundParts.Add(Ground);
	return Ground;
}

bool ADroneGeneratedMap::WantsHorizon() const
{
	return CVarHorizon.GetValueOnGameThread() > (bForest ? 1 : 0);
}

UMaterialInstanceDynamic* ADroneGeneratedMap::AddHorizon()
{
	const TCHAR* FarPath = bForest ? TEXT("/Game/Decor/M_SousBoisLoin") : TEXT("/Game/Decor/M_SolLoin");
	if (!Package || bPlainGround || !FPackageName::DoesPackageExist(FarPath))
	{
		return nullptr;
	}
	// Tous les sommets du sol, en cm entiers : les morceaux de terrain partagent leurs bords.
	struct FEdge
	{
		double Height = -UE_DOUBLE_BIG_NUMBER;
		FVector Normal = FVector::ZeroVector;
	};
	TMap<FIntPoint, FEdge> Soil;
	FIntRect Size(MAX_int32, MAX_int32, MIN_int32, MIN_int32);
	for (uint32 i = 0; i < View.map.instance_count; ++i)
	{
		const DsInstance& One = View.map.instances[i];
		const DsMesh& Mesh = View.map.meshes[One.mesh];
		if (Mesh.material != GroundRank)
		{
			continue;
		}
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		for (uint32 k = 0; k < 3 * Mesh.triangle_count; ++k)
		{
			const FVector Up = Place.TransformVectorNoScale(FacingOf(Mesh, k / 3));
			if (Up.Z <= 0.1)
			{
				continue; // chant ou dessous d'une dalle
			}
			const FVector At = Place.TransformPosition(CornerOf(Mesh, Mesh.triangles[k]));
			const FIntPoint Key(FMath::RoundToInt32(At.X), FMath::RoundToInt32(At.Y));
			FEdge& Edge = Soil.FindOrAdd(Key);
			Edge.Height = FMath::Max(Edge.Height, At.Z);
			Edge.Normal += Up;
			Size.Min = Size.Min.ComponentMin(Key);
			Size.Max = Size.Max.ComponentMax(Key);
		}
	}
	// Le bord, un côté après l'autre. Y d'Unreal va vers le sud : ce tour est antihoraire vu du nord en haut.
	TArray<FIntPoint> Border;
	const FIntPoint Low = Size.Min, High = Size.Max;
	auto Side = [&](auto Belongs, auto Along)
	{
		TArray<FIntPoint> Found;
		for (const auto& [Key, Edge] : Soil)
		{
			if (Belongs(Key))
			{
				Found.Add(Key);
			}
		}
		Found.Sort([&](const FIntPoint& A, const FIntPoint& B) { return Along(A) < Along(B); });
		Border.Append(Found);
	};
	Side([&](const FIntPoint& K) { return K.Y == High.Y && K.X < High.X; }, [](const FIntPoint& K) { return K.X; });
	Side([&](const FIntPoint& K) { return K.X == High.X && K.Y > Low.Y; }, [](const FIntPoint& K) { return -K.Y; });
	Side([&](const FIntPoint& K) { return K.Y == Low.Y && K.X > Low.X; }, [](const FIntPoint& K) { return -K.X; });
	Side([&](const FIntPoint& K) { return K.X == Low.X && K.Y < High.Y; }, [](const FIntPoint& K) { return K.Y; });
	// Un sol qui n'est pas un rectangle n'a pas ses quatre coins.
	if (!Soil.Contains(Low) || !Soil.Contains(High) || !Soil.Contains(FIntPoint(Low.X, High.Y)) || !Soil.Contains(FIntPoint(High.X, Low.Y)))
	{
		return nullptr;
	}
	double Level = 0;
	for (const FIntPoint& Key : Border)
	{
		Level += Soil[Key].Height / Border.Num();
	}
	// Mètres hors du bord. Le relief s'aplanit en 60 m. -1 : lèvre sous le terrain, une fente y montre du sol, pas le ciel.
	TArray<FVector> Points, Normals;
	for (const double Out : { -1, 0, 2, 5, 10, 18, 30, 45, 60, 200 })
	{
		const double Share = FMath::SmoothStep(0.0, 60.0, Out);
		for (const FIntPoint& Key : Border)
		{
			const FEdge& Edge = Soil[Key];
			const FVector Way((Key.X == High.X) - (Key.X == Low.X), (Key.Y == High.Y) - (Key.Y == Low.Y), 0);
			Points.Add(FVector(Key.X, Key.Y, FMath::Lerp(Edge.Height, Level, Share) - (Out < 0 ? 30 : 0)) + 100 * Out * Way);
			Normals.Add(FMath::Lerp(Edge.Normal.GetSafeNormal(), FVector::UpVector, Share).GetSafeNormal());
		}
	}
	AddGround(TEXT("Raccord"), Points, Border.Num(), Normals);
	AddEdge(TEXT("LisiereLoin"), EdgeMiddle, EdgeFar);
	Points.Reset();
	for (const double Out : { 20000.0, 4000000.0 })
	{
		for (const FVector2D& Way : { FVector2D(-1, 1), FVector2D(1, 1), FVector2D(1, -1), FVector2D(-1, -1) })
		{
			Points.Add(FVector((Way.X > 0 ? High.X : Low.X) + Out * Way.X, (Way.Y > 0 ? High.Y : Low.Y) + Out * Way.Y, Level));
		}
	}
	Normals.Init(FVector::UpVector, Points.Num());
	UStaticMeshComponent* Far = AddGround(TEXT("Lointain"), Points, 4, Normals);
	if (bManga)
	{
		return nullptr; // l'aplat du sol va jusqu'au bout
	}
	return Far->CreateDynamicMaterialInstance(0, LoadObject<UMaterialInterface>(nullptr, FarPath));
}

/** Un cylindre par segment, et une boule aux bouts : le simulateur les arrondit. */
void ADroneGeneratedMap::AddCables(const DsMap& Map)
{
	TMap<uint32, UInstancedStaticMeshComponent*> ByMaterial[2];
	auto Find = [&](uint32 Material, bool bBall)
	{
		UInstancedStaticMeshComponent*& Rods = ByMaterial[bBall].FindOrAdd(Material);
		if (!Rods)
		{
			Rods = NewObject<UInstancedStaticMeshComponent>(this, *FString::Printf(TEXT("%s%u"), bBall ? TEXT("Bouts") : TEXT("Cables"), Material));
			Rods->SetupAttachment(RootComponent);
			Rods->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, bBall ? TEXT("/Engine/BasicShapes/Sphere.Sphere") : TEXT("/Engine/BasicShapes/Cylinder.Cylinder")));
			Rods->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
			Dress(*Rods, Material, bManga);
			Rods->RegisterComponent();
			(bBall ? Balls : Cylinders).Add(Rods);
			if (Material == GateRank)
			{
				GateParts.Add(Rods);
			}
		}
		return Rods;
	};
	for (uint32 i = 0; i < Map.capsule_count; ++i)
	{
		const DsCapsule& One = Map.capsules[i];
		const FVector A = DroneSim::ToUnreal(One.ends_m[0]), B = DroneSim::ToUnreal(One.ends_m[1]);
		const FQuat Turn = FQuat::FindBetweenVectors(FVector::UpVector, B - A);
		Find(One.material, false)->AddInstance(FTransform(Turn, (A + B) / 2, FVector(2 * One.radius_m, 2 * One.radius_m, (B - A).Size() / 100)), true);
		// Un câble de moins de 2 cm de rayon dépasse trop peu pour que cela se voie.
		if (One.radius_m > 0.02)
		{
			Find(One.material, true)->AddInstance(FTransform(FQuat::Identity, A, FVector(2 * One.radius_m)), true);
			Find(One.material, true)->AddInstance(FTransform(FQuat::Identity, B, FVector(2 * One.radius_m)), true);
		}
		Scenery += A;
		Scenery += B;
	}
}

/** Ampoule de maison (1 500 lm et 5 000 K supposés), avec ses ombres, et lumière douce sans ombre à la place de celle que les murs renvoient. */
void ADroneGeneratedMap::AddLamp(const FVector& Under)
{
	auto Add = [&](UPointLightComponent* Light, double Below, float Radius, bool bShadows)
	{
		Light->SetupAttachment(RootComponent);
		Light->SetMobility(EComponentMobility::Movable);
		Light->SetUseTemperature(true);
		Light->SetTemperature(BulbKelvin);
		Light->SetAttenuationRadius(Radius);
		// Grande maison : les lampes lointaines s'éteignent.
		Light->MaxDrawDistance = 2500;
		Light->MaxDistanceFadeRange = 500;
		Light->SetCastShadows(bShadows);
		Light->SetRelativeLocation(Under - FVector(0, 0, Below));
	};
	auto* Bulb = NewObject<USpotLightComponent>(this);
	Add(Bulb, 0, 1000, LampSpots.Num() <= MaxShadowLamps);
	Bulb->SetRelativeRotation(FRotator(-90, 0, 0));
	Bulb->SetInnerConeAngle(0);
	Bulb->SetOuterConeAngle(BulbCone);
	Bulb->SetIntensityUnits(ELightUnits::Candelas);
	Bulb->SetIntensity(BulbCandelas);
	Bulb->SetSourceRadius(15);
	Bulb->RegisterComponent();
	Bulbs.Add(Bulb);
	// Baisse régulière avec la distance : sinon, une tache vive au milieu de la pièce.
	auto* Soft = NewObject<UPointLightComponent>(this);
	Add(Soft, SoftBelow, 600, false);
	Soft->SetUseInverseSquaredFalloff(false);
	Soft->SetLightFalloffExponent(1);
	Soft->SetIntensity(SoftLight);
	Soft->SetSpecularScale(0);
	Soft->RegisterComponent();
	Softs.Add(Soft);
}

bool ADroneGeneratedMap::HitsPlaster(const FVector& From, const FVector& Way) const
{
	const FVector To = From + Way * 10000;
	for (uint32 i = 0; i < View.map.instance_count; ++i)
	{
		const DsInstance& One = View.map.instances[i];
		if (View.map.meshes[One.mesh].material != PlasterRank)
		{
			continue;
		}
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		const TArray<FVector>& P = Corners[One.mesh];
		for (int32 t = 0; t < P.Num(); t += 3)
		{
			FVector Hit, Normal;
			if (FMath::SegmentTriangleIntersection(From, To, Place.TransformPosition(P[t]), Place.TransformPosition(P[t + 1]), Place.TransformPosition(P[t + 2]), Hit, Normal))
			{
				return true;
			}
		}
	}
	return false;
}

bool ADroneGeneratedMap::FindIndoors() const
{
	if (!Package)
	{
		return false;
	}
	// Depuis le départ et sous chaque lampe : du plâtre au-dessus et dans huit directions.
	TArray<FVector> Points;
	for (const FLamp& Lamp : LampSpots)
	{
		Points.Add(Lamp.Under);
	}
	Points.Add(DroneSim::ToUnreal(View.map.start_m) + FVector(0, 0, 10));
	for (const FVector& Point : Points)
	{
		bool bClosed = HitsPlaster(Point, FVector::UpVector);
		for (int32 k = 0; k < 8 && bClosed; ++k)
		{
			// Un peu de travers : jamais juste le long d'un mur.
			bClosed = HitsPlaster(Point, FRotator(0, 45 * k + 7, 0).Vector());
		}
		if (!bClosed)
		{
			return false;
		}
	}
	return true;
}

TArray<FVector> ADroneGeneratedMap::GetRoute() const
{
	TArray<FVector> Route;
	if (Package)
	{
		const DsMap& Map = View.map;
		Route.Add(FVector(Map.start_m[0], Map.start_m[1], Map.start_m[2]));
		for (uint32 i = 0; i < Map.pass_count; ++i)
		{
			const double* At = Map.gates[Map.passes[i].gate].center_m;
			Route.Add(FVector(At[0], At[1], At[2]));
		}
	}
	return Route;
}

bool ADroneGeneratedMap::IsCable(uint64 ObjectId) const
{
	const TArrayView<const DsCapsule> All(View.map.capsules, Package ? View.map.capsule_count : 0);
	return All.ContainsByPredicate([ObjectId](const DsCapsule& One) { return One.object_id == ObjectId; });
}

/** Un sol uni ne donne aucune impression de vitesse : lignes tous les 10 m, visibles seulement. */
void ADroneGeneratedMap::AddSpeedLines(const FBox& Ground)
{
	auto* Lines = NewObject<UInstancedStaticMeshComponent>(this, TEXT("Lignes"));
	Lines->SetupAttachment(RootComponent);
	Lines->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube")));
	Lines->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	DroneSim::Paint(*Lines, FLinearColor(0.45f, 0.45f, 0.40f));
	Lines->RegisterComponent();
	const FVector Size = Ground.GetSize(), Middle = Ground.GetCenter();
	for (int32 Axis = 0; Axis < 2; ++Axis)
	{
		for (double At = FMath::CeilToDouble(Ground.Min[Axis] / 1000) * 1000; At <= Ground.Max[Axis]; At += 1000)
		{
			FVector Center(Middle.X, Middle.Y, Ground.Max.Z), Scale(Size.X / 100, Size.Y / 100, 0.008);
			Center[Axis] = At;
			Scale[Axis] = 0.15;
			Lines->AddInstance(FTransform(FQuat::Identity, Center, Scale), true);
		}
	}
}

double ADroneGeneratedMap::DistanceToSurface(const FVector& Point) const
{
	double Best = UE_DOUBLE_BIG_NUMBER;
	for (uint32 i = 0; Package && i < View.map.instance_count; ++i)
	{
		const DsInstance& One = View.map.instances[i];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		const TArray<FVector>& P = Corners[One.mesh];
		for (int32 t = 0; t < P.Num(); t += 3)
		{
			const FVector Nearest = FMath::ClosestPointOnTriangleToPoint(Point, Place.TransformPosition(P[t]), Place.TransformPosition(P[t + 1]), Place.TransformPosition(P[t + 2]));
			Best = FMath::Min(Best, FVector::Dist(Point, Nearest));
		}
	}
	// Ce qui est affiché, et non la capsule du simulateur : formes de base de 1 m, étirées par leur échelle.
	for (const TArray<TObjectPtr<UInstancedStaticMeshComponent>>* Kind : { &Cylinders, &Balls })
	{
		for (const UInstancedStaticMeshComponent* Rods : *Kind)
		{
			for (int32 i = 0; i < Rods->GetInstanceCount(); ++i)
			{
				FTransform Place;
				Rods->GetInstanceTransform(i, Place, true);
				const FVector Local = Place.InverseTransformPositionNoScale(Point), Half = 50 * Place.GetScale3D();
				const double Side = Local.Size2D() - Half.X, End = FMath::Abs(Local.Z) - Half.Z;
				const double Out = Kind == &Balls ? Local.Size() - Half.X : FMath::Max(Side, End) > 0 ? FVector2D(FMath::Max(Side, 0.0), FMath::Max(End, 0.0)).Size() : FMath::Max(Side, End);
				Best = FMath::Min(Best, FMath::Abs(Out));
			}
		}
	}
	return Best;
}

const AActor* DroneSim::FindAddedSolid(UWorld& World)
{
	for (TActorIterator<AActor> It(&World); It; ++It)
	{
		if (It->ActorHasTag(CollisionTag) || It->ActorHasTag(CableTag))
		{
			return *It;
		}
	}
	return nullptr;
}
