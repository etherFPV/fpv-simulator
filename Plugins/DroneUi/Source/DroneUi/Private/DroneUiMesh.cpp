// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiMesh.h"

void FDroneUiMesh::Fill(TConstArrayView<FVector2D> P, FColor Color)
{
	const uint32 First = Points.Num();
	for (int32 i = 0; i < P.Num(); ++i)
	{
		Points.Add({ FVector2f(P[i]), Color });
		if (i > 1)
		{
			Indexes.Append({ First, First + i - 1, First + i });
		}
	}
}

void FDroneUiMesh::Line(TConstArrayView<FVector2D> P, double Width, FColor Color, bool bClosed)
{
	const int32 N = P.Num();
	const double Core = FMath::Max(0.0, (Width - Pixel) / 2);
	const double Offsets[4] = { -Core - Pixel, -Core, Core, Core + Pixel };
	// Un trait plus fin qu'un pixel pâlit au lieu de disparaître.
	Color.A = FMath::RoundToInt32(Color.A * FMath::Min(1.0, Width / Pixel));
	const FColor Edge = Color.WithAlpha(0);
	const uint32 First = Points.Num();
	for (int32 i = 0; i < N; ++i)
	{
		const FVector2D In = (P[i] - P[i > 0 ? i - 1 : bClosed ? N - 1 : 0]).GetSafeNormal();
		const FVector2D Out = (P[i + 1 < N ? i + 1 : bClosed ? 0 : i] - P[i]).GetSafeNormal();
		const FVector2D A = In.IsZero() ? Out : In, B = Out.IsZero() ? In : Out;
		const FVector2D Side = FVector2D(-A.Y - B.Y, A.X + B.X) / FMath::Max(1 + (A | B), 0.25);
		for (int32 k = 0; k < 4; ++k)
		{
			Points.Add({ FVector2f(P[i] + Side * Offsets[k]), k == 0 || k == 3 ? Edge : Color });
		}
		if (i > 0 || bClosed)
		{
			const uint32 To = First + 4 * i, From = First + 4 * (i > 0 ? i - 1 : N - 1);
			for (uint32 k = 0; k < 3; ++k)
			{
				Indexes.Append({ From + k, To + k, To + k + 1, From + k, To + k + 1, From + k + 1 });
			}
		}
	}
}

void FDroneUiMesh::Band(TConstArrayView<FVector2D> Top, TConstArrayView<double> Bottom, FColor Color)
{
	const uint32 First = Points.Num();
	for (int32 i = 0; i < Top.Num(); ++i)
	{
		Points.Add({ FVector2f(Top[i]), Color });
		Points.Add({ FVector2f(Top[i].X, FMath::Max(Top[i].Y, Bottom[i])), Color });
		if (i > 0)
		{
			const uint32 A = First + 2 * i - 2;
			Indexes.Append({ A, A + 2, A + 1, A + 1, A + 2, A + 3 });
		}
	}
}
