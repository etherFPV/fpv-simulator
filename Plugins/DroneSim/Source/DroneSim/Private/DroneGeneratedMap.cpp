// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneGeneratedMap.h"

#include "Components/HierarchicalInstancedStaticMeshComponent.h"
#include "Components/PointLightComponent.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "EngineUtils.h"
#include "HAL/PlatformTime.h"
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
	// Intérieur : plâtre, parquet, carrelage, tissu, verre. Couleurs unies ; le verre n'est pas encore posé.
	{ nullptr, FLinearColor(0.70f, 0.68f, 0.63f) },
	{ nullptr, FLinearColor(0.32f, 0.18f, 0.09f) },
	{ nullptr, FLinearColor(0.45f, 0.47f, 0.48f) },
	{ nullptr, FLinearColor(0.08f, 0.16f, 0.24f) },
	{ nullptr, FLinearColor(0.55f, 0.65f, 0.68f) },
	// Plafonnier : AddLamp allume une lumière dessous.
	{ nullptr, FLinearColor(0.95f, 0.92f, 0.85f) },
};
constexpr uint32 GroundRank = 0;
constexpr uint32 PlasterRank = 9;
constexpr uint32 LampRank = 14;
/** Au-delà, une ombre par lampe coûterait trop cher : lumières sans ombre. */
constexpr int32 MaxShadowLamps = 2;
/** Sans unité dans Unreal : réglée à l'œil, pour que les ombres se lisent. */
constexpr float SoftLight = 5;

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
bool Dress(UMeshComponent& Component, uint32 Rank)
{
	const FLook& Look = LookOf(Rank);
	if (Look.Name && !Look.bModel)
	{
		const FString Path = FString::Printf(TEXT("/Game/Decor/MI_%s"), Look.Name);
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
		Out.Error = FString::Printf(TEXT("Carte refusée : %s"), UTF8_TO_TCHAR(Why));
	}
	return Out;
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
		AddShape(Map.meshes[i], i);
	}
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		Shapes[One.mesh]->AddInstance(Models[One.mesh] ? ModelPlace(Map.meshes[One.mesh].material) * Place : Place, true);
		const FBox Box = FBox(Corners[One.mesh]).TransformBy(Place);
		const DsMesh& Mesh = Map.meshes[One.mesh];
		if (Mesh.material != GroundRank)
		{
			Scenery += Box;
			if (Mesh.material == LampRank)
			{
				LampPoints.Add(FVector(Box.GetCenter().X, Box.GetCenter().Y, Box.Min.Z - 20));
			}
		}
		else if (Mesh.triangle_count == 12 && bPlainGround)
		{
			AddSpeedLines(Box);
		}
	}
	for (const FVector& Point : LampPoints)
	{
		AddLamp(Point);
	}
	AddCables(Map);
	UE_LOG(LogDroneSim, Display, TEXT("Carte générée %s : %u maillages, %u objets, %u segments de câble, %u portiques, %d modèles, sol %s"), UTF8_TO_TCHAR(View.content_id), Map.mesh_count,
		Map.instance_count, Map.capsule_count, Map.gate_count, Models.FilterByPredicate([](bool bModel) { return bModel; }).Num(), bPlainGround ? TEXT("uni") : TEXT("avec image"));
}

void ADroneGeneratedMap::AddShape(const DsMesh& Mesh, uint32 Rank)
{
	FMeshDescription Description;
	FStaticMeshAttributes Attributes(Description);
	Attributes.Register();
	const FPolygonGroupID Group = Description.CreatePolygonGroup();
	const FName Slot(TEXT("Surface"));
	Attributes.GetPolygonGroupMaterialSlotNames()[Group] = Slot;
	TArray<FVector>& Points = Corners.AddDefaulted_GetRef();
	auto Corner = [&Mesh](uint32 Vertex)
	{
		const float* V = Mesh.vertices + 3 * Vertex;
		return DroneSim::ToUnreal({ V[0], V[1], V[2] });
	};
	// La réflexion retourne le produit vectoriel ; Unreal enroule dans l'autre sens : l'ordre reste.
	auto Facing = [&](uint32 t)
	{
		const uint32* K = Mesh.triangles + 3 * t;
		const FVector A = Corner(K[0]);
		return ((Corner(K[2]) - A) ^ (Corner(K[1]) - A)).GetSafeNormal();
	};
	// Le relief du terrain est arrondi ; les arêtes des bâtiments restent franches.
	const bool bRound = Mesh.material == GroundRank && Mesh.triangle_count > 12;
	TArray<FVector> Rounded;
	Rounded.SetNumZeroed(Mesh.vertex_count);
	for (uint32 k = 0; k < 3 * Mesh.triangle_count; ++k)
	{
		Rounded[Mesh.triangles[k]] += Facing(k / 3);
	}
	for (uint32 t = 0; t < Mesh.triangle_count; ++t)
	{
		FVector P[3];
		for (int32 k = 0; k < 3; ++k)
		{
			P[k] = Corner(Mesh.triangles[3 * t + k]);
		}
		Points.Append(P, 3);
		const FVector Flat = Facing(t);
		const DroneSim::FSurfaceAxes Axes(Flat);
		TArray<FVertexInstanceID, TInlineAllocator<3>> Triangle;
		for (int32 k = 0; k < 3; ++k)
		{
			const FVector& Point = P[k];
			const FVector Normal = bRound ? Rounded[Mesh.triangles[3 * t + k]].GetSafeNormal() : Flat;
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
	UStaticMesh* Model = FindModel(Mesh.material);
	if (Model && !Fits(*Model, Mesh.material, FBox(Points)))
	{
		Model = nullptr;
	}
	Models.Add(Model != nullptr);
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

	// Un modèle détaillé a des versions allégées : seule la variante hiérarchique choisit par objet.
	UClass* Kind = Model ? UHierarchicalInstancedStaticMeshComponent::StaticClass() : UInstancedStaticMeshComponent::StaticClass();
	auto* Component = NewObject<UInstancedStaticMeshComponent>(this, Kind, *FString::Printf(TEXT("Forme%u"), Rank));
	Component->SetupAttachment(RootComponent);
	Component->SetStaticMesh(Model ? Model : Asset);
	Component->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	const bool bImage = Model || Dress(*Component, Mesh.material);
	bPlainGround &= Mesh.material != GroundRank || !bImage;
	if (Model)
	{
		// Plus loin, ces objets font moins de dix pixels.
		Component->SetCullDistances(8000, 10000);
	}
	Component->RegisterComponent();
	Shapes.Add(Component);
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
			Dress(*Rods, Material);
			Rods->RegisterComponent();
			(bBall ? Balls : Cylinders).Add(Rods);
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
	auto Add = [&](double Below, float Radius, bool bShadows)
	{
		auto* Light = NewObject<UPointLightComponent>(this);
		Light->SetupAttachment(RootComponent);
		Light->SetMobility(EComponentMobility::Movable);
		Light->SetUseTemperature(true);
		Light->SetTemperature(5000);
		Light->SetAttenuationRadius(Radius);
		// Grande maison : les lampes lointaines s'éteignent.
		Light->MaxDrawDistance = 2500;
		Light->MaxDistanceFadeRange = 500;
		Light->SetCastShadows(bShadows);
		Light->SetRelativeLocation(Under - FVector(0, 0, Below));
		return Light;
	};
	UPointLightComponent* Bulb = Add(0, 1000, LampPoints.Num() <= MaxShadowLamps);
	Bulb->SetIntensityUnits(ELightUnits::Lumens);
	Bulb->SetIntensity(1500);
	Bulb->SetSourceRadius(15);
	Bulb->RegisterComponent();
	// Baisse régulière avec la distance : sinon, une tache vive au milieu de la pièce.
	UPointLightComponent* Soft = Add(100, 600, false);
	Soft->SetUseInverseSquaredFalloff(false);
	Soft->SetLightFalloffExponent(1);
	Soft->SetIntensity(SoftLight);
	Soft->SetSpecularScale(0);
	Soft->RegisterComponent();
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

bool ADroneGeneratedMap::IsIndoors() const
{
	if (!Package)
	{
		return false;
	}
	// Depuis le départ et sous chaque lampe : du plâtre au-dessus et dans huit directions.
	TArray<FVector> Points = LampPoints;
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
