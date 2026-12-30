// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiSlate.h"

#include "Framework/Application/SlateApplication.h"
#include "Rendering/DrawElements.h"
#include "Styling/CoreStyle.h"

static const FSlateBrush* White() { return FCoreStyle::Get().GetBrush("GenericWhiteBox"); }

void DroneUiSlate::Convert(const FDroneUiMesh& Mesh, const FSlateRenderTransform& Transform, TArray<FSlateVertex>& OutVertices, TArray<SlateIndex>& OutIndexes, double Side)
{
	OutVertices.Reset(Mesh.Points.Num());
	for (const FDroneUiMesh::FPoint& P : Mesh.Points)
	{
		OutVertices.Add(FSlateVertex::Make<ESlateVertexRounding::Disabled>(Transform, P.At * Side, FVector2f(0.5f, 0.5f), P.Color));
	}
	OutIndexes = TArray<SlateIndex>(Mesh.Indexes);
}

void DroneUiSlate::Draw(FSlateWindowElementList& Out, int32 Layer, const TArray<FSlateVertex>& InVertices, const TArray<SlateIndex>& InIndexes)
{
	const FSlateResourceHandle Handle = FSlateApplication::Get().GetRenderer()->GetResourceHandle(*White());
	FSlateDrawElement::MakeCustomVerts(Out, Layer, Handle, InVertices, InIndexes, nullptr, 0, 0);
}

void DroneUiSlate::DrawMesh(FSlateWindowElementList& Out, int32 Layer, const FDroneUiMesh& Mesh, const FSlateRenderTransform& Transform, double Side)
{
	TArray<FSlateVertex> Vertices;
	TArray<SlateIndex> Indexes;
	Convert(Mesh, Transform, Vertices, Indexes, Side);
	Draw(Out, Layer, Vertices, Indexes);
}
