// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimMesh.h"

#include "DroneGeneratedMap.h"
#include "DroneSimConvert.h"
#include "DroneSimWorkshop.h"
#include "Engine/StaticMesh.h"
#include "StaticMeshAttributes.h"

FVector DroneSim::CornerOf(const DsMesh& Mesh, uint32 Vertex)
{
	const float* V = Mesh.vertices + 3 * Vertex;
	return ToUnreal({ V[0], V[1], V[2] });
}

/** La réflexion retourne le produit vectoriel ; Unreal enroule dans l'autre sens : l'ordre reste. */
FVector DroneSim::FacingOf(const DsMesh& Mesh, uint32 Triangle)
{
	const uint32* K = Mesh.triangles + 3 * Triangle;
	const FVector A = CornerOf(Mesh, K[0]);
	return ((CornerOf(Mesh, K[2]) - A) ^ (CornerOf(Mesh, K[1]) - A)).GetSafeNormal();
}

FName DroneSim::SlotOf(uint32 Role)
{
	return FName(TEXT("Surface"), (int32)Role);
}

UStaticMesh* DroneSim::MakeAsset(UObject& Owner, const DsMesh& Mesh, TArray<FVector>& Points, const TArray<FVector>& Normals, const uint32* Roles)
{
	FMeshDescription Description;
	FStaticMeshAttributes Attributes(Description);
	Attributes.Register();
	TArray<FName, TInlineAllocator<8>> Slots;
	TArray<FPolygonGroupID, TInlineAllocator<8>> Groups;
	for (uint32 t = 0; t < Mesh.triangle_count; ++t)
	{
		const FName Slot = SlotOf(Roles ? Roles[t] : 0);
		int32 Section = Slots.Find(Slot);
		if (Section == INDEX_NONE)
		{
			Section = Slots.Add(Slot);
			Groups.Add(Description.CreatePolygonGroup());
			Attributes.GetPolygonGroupMaterialSlotNames()[Groups[Section]] = Slot;
		}
		FVector P[3];
		for (int32 k = 0; k < 3; ++k)
		{
			P[k] = CornerOf(Mesh, Mesh.triangles[3 * t + k]);
		}
		Points.Append(P, 3);
		const FVector Flat = FacingOf(Mesh, t);
		const FSurfaceAxes Axes(Flat);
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
		Description.CreatePolygon(Groups[Section], Triangle);
	}
	UStaticMesh* Asset = NewObject<UStaticMesh>(&Owner);
	for (const FName Slot : Slots)
	{
		FStaticMaterial& Material = Asset->GetStaticMaterials().Emplace_GetRef(nullptr, Slot);
#if WITH_EDITORONLY_DATA
		Material.ImportedMaterialSlotName = Slot;
#endif
	}
	UStaticMesh::FBuildMeshDescriptionsParams Params;
	Params.bMarkPackageDirty = false;
	Params.bCommitMeshDescription = false;
	Params.bFastBuild = true;
	Asset->BuildFromMeshDescriptions({ &Description }, Params);
	return Asset;
}

/** Arêtes de plus de 35° franches, le reste arrondi : une normale par coin de triangle. */
static TArray<FVector> NormalsOf(const FDroneSimPiece& Piece, const DsMesh& Mesh)
{
	TMap<FIntVector, TArray<FVector, TInlineAllocator<8>>> Around;
	auto Key = [&](uint32 Vertex) { const FVector P = 1e4 * DroneSim::CornerOf(Mesh, Vertex); return FIntVector(FMath::RoundToInt32(P.X), FMath::RoundToInt32(P.Y), FMath::RoundToInt32(P.Z)); };
	for (int32 k = 0; k < Piece.Triangles.Num(); ++k)
	{
		Around.FindOrAdd(Key(Piece.Triangles[k])).Add(DroneSim::FacingOf(Mesh, k / 3));
	}
	TArray<FVector> Out;
	for (int32 k = 0; k < Piece.Triangles.Num(); ++k)
	{
		const FVector Own = DroneSim::FacingOf(Mesh, k / 3);
		FVector Sum = FVector::ZeroVector;
		for (const FVector& One : Around[Key(Piece.Triangles[k])])
		{
			Sum += One.Dot(Own) > 0.82 ? One : FVector::ZeroVector;
		}
		Out.Add(Sum.GetSafeNormal(UE_SMALL_NUMBER, Own));
	}
	return Out;
}

UStaticMesh* DroneSim::AssetOf(const FDroneSimPiece& Piece)
{
	DsMesh Mesh = {};
	Mesh.vertices = Piece.Vertices.GetData();
	Mesh.triangles = Piece.Triangles.GetData();
	Mesh.vertex_count = Piece.Num();
	Mesh.triangle_count = Piece.Roles.Num();
	const TArray<FVector> Normals = NormalsOf(Piece, Mesh);
	// Un sommet par coin, pour que chacun ait sa normale.
	TArray<float> Corners;
	TArray<uint32> Order;
	for (const uint32 Vertex : Piece.Triangles)
	{
		Corners.Append(Mesh.vertices + 3 * Vertex, 3);
		Order.Add(Order.Num());
	}
	Mesh.vertices = Corners.GetData();
	Mesh.triangles = Order.GetData();
	Mesh.vertex_count = Order.Num();
	TArray<FVector> Unused;
	return MakeAsset(*GetTransientPackage(), Mesh, Unused, Normals, Piece.Roles.GetData());
}
