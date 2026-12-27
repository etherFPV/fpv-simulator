// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneGeneratedMap.h"

#include "Components/InstancedStaticMeshComponent.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "EngineUtils.h"
#include "StaticMeshAttributes.h"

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
	if (Map.capsule_count > 0)
	{
		// Un obstacle invisible serait pire qu'un refus.
		Error = TEXT("Carte refusée : ses câbles ne sont pas encore affichables");
		Api->close_package(Package);
		Package = nullptr;
		return;
	}
	for (uint32 i = 0; i < Map.mesh_count; ++i)
	{
		AddShape(Map.meshes[i], i);
	}
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		Shapes[One.mesh]->AddInstance(Place, true);
		if (i == 0)
		{
			AddSpeedLines(FBox(Corners[One.mesh]).TransformBy(Place));
		}
	}
	UE_LOG(LogDroneSim, Display, TEXT("Carte générée %s : %u maillages, %u objets, %u portiques"), UTF8_TO_TCHAR(View.content_id), Map.mesh_count, Map.instance_count, Map.gate_count);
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
	for (uint32 t = 0; t < Mesh.triangle_count; ++t)
	{
		FVector P[3];
		for (int32 k = 0; k < 3; ++k)
		{
			const float* V = Mesh.vertices + 3 * Mesh.triangles[3 * t + k];
			P[k] = DroneSim::ToUnreal({ V[0], V[1], V[2] });
		}
		Points.Append(P, 3);
		// La réflexion retourne le produit vectoriel ; Unreal enroule dans l'autre sens : l'ordre reste.
		const FVector3f Normal(((P[2] - P[0]) ^ (P[1] - P[0])).GetSafeNormal());
		const FVector3f Tangent((P[1] - P[0]).GetSafeNormal());
		TArray<FVertexInstanceID, TInlineAllocator<3>> Triangle;
		for (const FVector& Point : P)
		{
			const FVertexID Vertex = Description.CreateVertex();
			Attributes.GetVertexPositions()[Vertex] = FVector3f(Point);
			const FVertexInstanceID Instance = Description.CreateVertexInstance(Vertex);
			Attributes.GetVertexInstanceNormals()[Instance] = Normal;
			Attributes.GetVertexInstanceTangents()[Instance] = Tangent;
			Attributes.GetVertexInstanceBinormalSigns()[Instance] = 1;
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
	// Rang du matériau dans map-core : 0 pour le sol, 1 pour le parcours.
	DroneSim::Paint(*Component, Mesh.material == 0 ? FLinearColor(0.10f, 0.16f, 0.07f) : FLinearColor(1, 0.25f, 0));
	Component->RegisterComponent();
	Shapes.Add(Component);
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
