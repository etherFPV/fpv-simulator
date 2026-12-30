// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiMesh.h"
#include "Rendering/RenderingCommon.h"

class FSlateWindowElementList;

/** Dessins de l'interface, vers Slate. `Side` : pixels de l'interface par unité du dessin. */
namespace DroneUiSlate
{
void Convert(const FDroneUiMesh& Mesh, const FSlateRenderTransform& Transform, TArray<FSlateVertex>& OutVertices, TArray<SlateIndex>& OutIndexes, double Side);
void Draw(FSlateWindowElementList& Out, int32 Layer, const TArray<FSlateVertex>& InVertices, const TArray<SlateIndex>& InIndexes);
void DrawMesh(FSlateWindowElementList& Out, int32 Layer, const FDroneUiMesh& Mesh, const FSlateRenderTransform& Transform, double Side);
}
