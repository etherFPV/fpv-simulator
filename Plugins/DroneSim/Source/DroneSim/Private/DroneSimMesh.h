// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"

class UStaticMesh;
struct FDroneSimPiece;

/** Maillages de la bibliothèque, en mètres, vers Unreal : cartes et pièces de drone. */
namespace DroneSim
{
/** Sommet d'un maillage, en cm. */
FVector CornerOf(const DsMesh& Mesh, uint32 Vertex);
/** Sens d'un triangle, vers le dehors. */
FVector FacingOf(const DsMesh& Mesh, uint32 Triangle);
/** Section d'un rôle dans les matières de MakeAsset. */
FName SlotOf(uint32 Role);
/**
 * Ajoute les coins des triangles à `Points`, en cm. `Normals` : une par sommet, ou vide pour des faces planes.
 * `Roles` : un par triangle, une section par rôle présent ; nul : une seule section.
 */
UStaticMesh* MakeAsset(UObject& Owner, const DsMesh& Mesh, TArray<FVector>& Points, const TArray<FVector>& Normals, const uint32* Roles = nullptr);
/** Morceau de drone, une section par rôle ; arêtes de plus de 35° franches, le reste arrondi. */
UStaticMesh* AssetOf(const FDroneSimPiece& Piece);
}
