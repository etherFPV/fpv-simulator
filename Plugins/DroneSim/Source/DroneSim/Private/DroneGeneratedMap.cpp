// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneGeneratedMap.h"

#include "Components/InstancedStaticMeshComponent.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "EngineUtils.h"
#include "Materials/MaterialInterface.h"
#include "Misc/PackageName.h"
#include "StaticMeshAttributes.h"

namespace
{
/** Aspect par rang de matériau, dans l'ordre de map-core. Sans l'image, la couleur unie. */
struct FLook
{
	const TCHAR* Name;
	FLinearColor Color;
};
const FLook Looks[] = {
	{ TEXT("Sol"), FLinearColor(0.10f, 0.16f, 0.07f) },
	{ nullptr, FLinearColor(1, 0.25f, 0) },
	{ TEXT("Beton"), FLinearColor(0.35f, 0.33f, 0.30f) },
	{ TEXT("Enduit"), FLinearColor(0.50f, 0.46f, 0.40f) },
	{ nullptr, FLinearColor(0.06f, 0.06f, 0.07f) },
};
constexpr uint32 GroundRank = 0;

/** Vrai si la surface a une image, installée par scripts/decors.sh. */
bool Dress(UMeshComponent& Component, uint32 Rank)
{
	const FLook& Look = Looks[FMath::Min<uint32>(Rank, UE_ARRAY_COUNT(Looks) - 1)];
	if (Look.Name)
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

void ADroneGeneratedMap::Load(const FString& Folder)
{
	const DsApi* Api = DroneSim::Api();
	if (!Api)
	{
		Error = DroneSim::LoadError();
		return;
	}
	char Why[512] = {};
	if (Api->open_package(TCHAR_TO_UTF8(*Folder), &Package, Why, sizeof(Why)) != DS_OK || Api->package_view(Package, &View) != DS_OK)
	{
		Error = FString::Printf(TEXT("Carte refusée : %s"), UTF8_TO_TCHAR(Why));
		return;
	}
	const DsMap& Map = View.map;
	for (uint32 i = 0; i < Map.mesh_count; ++i)
	{
		AddShape(Map.meshes[i], i);
	}
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		Shapes[One.mesh]->AddInstance(Place, true);
		const FBox Box = FBox(Corners[One.mesh]).TransformBy(Place);
		const DsMesh& Mesh = Map.meshes[One.mesh];
		if (Mesh.material != GroundRank)
		{
			Scenery += Box;
		}
		else if (Mesh.triangle_count == 12 && bPlainGround)
		{
			AddSpeedLines(Box);
		}
	}
	AddCables(Map);
	UE_LOG(LogDroneSim, Display, TEXT("Carte générée %s : %u maillages, %u objets, %u segments de câble, %u portiques, sol %s"), UTF8_TO_TCHAR(View.content_id), Map.mesh_count,
		Map.instance_count, Map.capsule_count, Map.gate_count, bPlainGround ? TEXT("uni") : TEXT("avec image"));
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
	UStaticMesh* Asset = NewObject<UStaticMesh>(this);
	Asset->GetStaticMaterials().Add(FStaticMaterial(nullptr, Slot, Slot));
	UStaticMesh::FBuildMeshDescriptionsParams Params;
	Params.bMarkPackageDirty = false;
	Params.bCommitMeshDescription = false;
	Params.bFastBuild = true;
	Asset->BuildFromMeshDescriptions({ &Description }, Params);

	auto* Component = NewObject<UInstancedStaticMeshComponent>(this, *FString::Printf(TEXT("Forme%u"), Rank));
	Component->SetupAttachment(RootComponent);
	Component->SetStaticMesh(Asset);
	Component->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
	const bool bImage = Dress(*Component, Mesh.material);
	bPlainGround &= Mesh.material != GroundRank || !bImage;
	Component->RegisterComponent();
	Shapes.Add(Component);
}

/** Un cylindre par segment. Les bouts arrondis du simulateur dépassent d'un rayon au plus. */
void ADroneGeneratedMap::AddCables(const DsMap& Map)
{
	TMap<uint32, UInstancedStaticMeshComponent*> ByMaterial;
	for (uint32 i = 0; i < Map.capsule_count; ++i)
	{
		const DsCapsule& One = Map.capsules[i];
		UInstancedStaticMeshComponent*& Rods = ByMaterial.FindOrAdd(One.material);
		if (!Rods)
		{
			Rods = NewObject<UInstancedStaticMeshComponent>(this, *FString::Printf(TEXT("Cables%u"), One.material));
			Rods->SetupAttachment(RootComponent);
			Rods->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cylinder.Cylinder")));
			Rods->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
			Dress(*Rods, One.material);
			Rods->RegisterComponent();
		}
		const FVector A = DroneSim::ToUnreal(One.ends_m[0]), B = DroneSim::ToUnreal(One.ends_m[1]);
		const FQuat Turn = FQuat::FindBetweenVectors(FVector::UpVector, B - A);
		Rods->AddInstance(FTransform(Turn, (A + B) / 2, FVector(2 * One.radius_m, 2 * One.radius_m, (B - A).Size() / 100)), true);
		Scenery += A;
		Scenery += B;
	}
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
	for (int32 i = 0; i < Shapes.Num(); ++i)
	{
		for (int32 k = 0; k < Shapes[i]->GetInstanceCount(); ++k)
		{
			FTransform Place;
			Shapes[i]->GetInstanceTransform(k, Place, true);
			for (int32 t = 0; t < Corners[i].Num(); t += 3)
			{
				const FVector Nearest = FMath::ClosestPointOnTriangleToPoint(Point, Place.TransformPosition(Corners[i][t]),
					Place.TransformPosition(Corners[i][t + 1]), Place.TransformPosition(Corners[i][t + 2]));
				Best = FMath::Min(Best, FVector::Dist(Point, Nearest));
			}
		}
	}
	for (uint32 i = 0; Package && i < View.map.capsule_count; ++i)
	{
		const DsCapsule& One = View.map.capsules[i];
		const double ToAxis = FMath::PointDistToSegment(Point, DroneSim::ToUnreal(One.ends_m[0]), DroneSim::ToUnreal(One.ends_m[1]));
		Best = FMath::Min(Best, FMath::Abs(ToAxis - 100 * One.radius_m));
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
