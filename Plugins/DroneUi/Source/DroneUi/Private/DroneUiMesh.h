// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Triangles colorés, dessinés dans l'ordre où ils sont ajoutés, en un seul appel. */
struct FDroneUiMesh
{
	struct FPoint
	{
		FVector2f At;
		FColor Color;
	};
	TArray<FPoint> Points;
	TArray<uint32> Indexes;
	/** Côté d'un pixel de l'écran, dans l'unité du dessin : les bords des traits s'y adoucissent. */
	double Pixel = 1;

	/** Polygone convexe. */
	void Fill(TConstArrayView<FVector2D> P, FColor Color);
	/** Trait à coins francs. */
	void Line(TConstArrayView<FVector2D> P, double Width, FColor Color, bool bClosed = false);
	/** Bande verticale entre deux lignes brisées de même longueur. */
	void Band(TConstArrayView<FVector2D> Top, TConstArrayView<double> Bottom, FColor Color);
};
