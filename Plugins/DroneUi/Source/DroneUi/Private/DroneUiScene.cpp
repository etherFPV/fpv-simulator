// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiScene.h"

namespace
{
	using FPath = TArray<FVector2D, TInlineAllocator<24>>;

	FColor Fade(FColor Color, double Opacity)
	{
		return Color.WithAlpha(FMath::RoundToInt32(255 * Opacity));
	}

	/** Vue en perspective, horizon à HorizonY. x vers la droite, y vers le haut, z vers le fond. */
	struct FCamera
	{
		double Focal, CentreX, HorizonY, Eye, Back = 0;

		FVector2D Project(double X, double Y, double Z) const
		{
			return FVector2D(CentreX + Focal * X / (Z + Back), HorizonY + Focal * (Eye - Y) / (Z + Back));
		}
	};

	/** Ciel, puis relief en lignes, du fond vers l'avant. */
	void Land(FDroneUiMesh& Mesh, const FDroneUiTheme& T, const FCamera& Camera, double Near, double Far, double Ratio, TFunctionRef<double(double, double)> HeightAt)
	{
		constexpr double Left = -2, Step = 2, Bottom = 70;
		constexpr int32 Columns = 63;
		const uint32 First = Mesh.Points.Num();
		const float SkyEnd = Camera.HorizonY + 14;
		Mesh.Points.Append({ { FVector2f(-2, -20), T.SkyTop }, { FVector2f(122, -20), T.SkyTop }, { FVector2f(122, SkyEnd), T.SkyBottom }, { FVector2f(-2, SkyEnd), T.SkyBottom } });
		Mesh.Indexes.Append({ First, First + 1, First + 2, First, First + 2, First + 3 });

		TArray<TArray<FVector2D>> Rows;
		for (double Depth = Far; Depth > Near; Depth /= Ratio)
		{
			TArray<FVector2D>& Row = Rows.AddDefaulted_GetRef();
			for (int32 i = 0; i < Columns; ++i)
			{
				const double ScreenX = Left + i * Step;
				const double X = (ScreenX - Camera.CentreX) * Depth / Camera.Focal;
				Row.Add(Camera.Project(X, HeightAt(X, Depth - Camera.Back), Depth - Camera.Back));
			}
		}
		for (int32 k = 0; k < Rows.Num(); ++k)
		{
			// Jusqu'à la ligne suivante seulement : elle recouvre le reste.
			TArray<double> Under;
			for (int32 i = 0; i < Columns; ++i)
			{
				Under.Add(k + 1 < Rows.Num() ? Rows[k + 1][i].Y : Bottom);
			}
			Mesh.Band(Rows[k], Under, T.Relief[k * 5 / Rows.Num()]);
			Mesh.Line(Rows[k], 0.08, Fade(T.Line, T.Lift));
		}
	}

	/** Relief de tous les écrans, sauf « avant le vol ». */
	FCamera HomeLand(FDroneUiMesh& Mesh, const FDroneUiTheme& T)
	{
		const FCamera Camera{ 95, 74, 21, 9 };
		Land(Mesh, T, Camera, 6.2, 205, 1.1, [](double X, double Z)
			{ return FMath::Min(1.0, FMath::Abs(X - 3) / 45) * (9 + 9 * FMath::Sin(X * 0.045 + Z * 0.021) + 4 * FMath::Sin(X * 0.13 - Z * 0.05)) * FMath::Min(1.0, Z / 60); });
		return Camera;
	}

	/** Drone en fil de fer, vu de derrière et tourné d'un quart de tour. */
	void Drone(FDroneUiMesh& Mesh, const FDroneUiTheme& T, const FVector2D& At, double Size)
	{
		auto Place = [&](double X, double Y, double Z)
		{
			constexpr double Tilt = 0.42;
			return At + Size * FVector2D(Z, -(Y * FMath::Cos(Tilt) - X * FMath::Sin(Tilt)));
		};
		auto Plate = [&](double X, double Y, double Z) { return FPath{ Place(-X, Y, Z), Place(X, Y, Z), Place(X, Y, -Z), Place(-X, Y, -Z) }; };
		const FVector2D Motors[] = { { -1, 1 }, { 1, 1 }, { -1, -1 }, { 1, -1 } };
		for (const FVector2D& M : Motors)
		{
			Mesh.Line(FPath{ Place(0, 0, 0), Place(M.X, 0, M.Y) }, 0.13 * Size, T.Ink);
		}
		Mesh.Fill(Plate(0.3, 0, 0.55), T.Ink);
		Mesh.Fill(Plate(0.24, 0.3, 0.45), T.Panel);
		Mesh.Line(Plate(0.24, 0.3, 0.45), 0.07 * Size, T.Ink, true);
		for (const FVector2D& M : Motors)
		{
			FPath Disc;
			for (int32 i = 0; i < 20; ++i)
			{
				const double Angle = i * UE_DOUBLE_PI / 10;
				Disc.Add(Place(M.X + 0.78 * FMath::Cos(Angle), 0.2, M.Y + 0.78 * FMath::Sin(Angle)));
			}
			Mesh.Fill(Disc, Fade(T.Active, 0.16));
			Mesh.Line(Disc, 0.07 * Size, T.Active, true);
			Mesh.Line(FPath{ Place(M.X, 0, M.Y), Place(M.X, 0.2, M.Y) }, 0.13 * Size, T.Ink);
		}
	}

	void Ellipse(FPath& Out, const FVector2D& Centre, double X, double Y)
	{
		for (int32 i = 0; i < 24; ++i)
		{
			const double Angle = i * UE_DOUBLE_PI / 12;
			Out.Add(Centre + FVector2D(X * FMath::Cos(Angle), Y * FMath::Sin(Angle)));
		}
	}
}

FDroneUiScene FDroneUiScene::Home(const FDroneUiTheme& T, double Pixel, int32 Entries, int32 Selected, double MenuRight, double RowY)
{
	FDroneUiScene Out;
	Out.Mesh.Pixel = Pixel;
	const FCamera Camera = HomeLand(Out.Mesh, T);

	// Un portique par entrée, le premier au plus près.
	TArray<FPath> Gates;
	double Z = 13;
	for (int32 i = 0; i < Entries; ++i, Z *= 1.466)
	{
		const double X = 1 + 15 * FMath::Sin((Z - 13) / 30), Y = 6 + (Z - 13) * 0.035;
		Gates.Add({ Camera.Project(X - 3.5, Y - 2.3, Z), Camera.Project(X + 3.5, Y - 2.3, Z), Camera.Project(X + 3.5, Y + 2.3, Z), Camera.Project(X - 3.5, Y + 2.3, Z) });
	}
	for (int32 i = Entries - 1; i > 0; --i)
	{
		for (int32 c = 0; c < 4; ++c)
		{
			Out.Mesh.Line(FPath{ Gates[i][c], Gates[i - 1][c] }, 0.12, T.Active);
		}
	}
	for (int32 i = Entries - 1; i >= 0; --i)
	{
		if (i == Selected)
		{
			Out.Mesh.Fill(Gates[i], Fade(T.Active, 0.2));
		}
		Out.Mesh.Line(Gates[i], i == Selected ? 0.75 : 0.28, T.Active, true);
	}
	const FPath& Gate = Gates[Selected];
	const FVector2D End(Gate[0].X, (Gate[0].Y + Gate[3].Y) / 2);
	Out.Route = { FVector2D(MenuRight, RowY), FVector2D(MenuRight + 4, RowY), FVector2D(FMath::Max(MenuRight + 7, End.X - 3), End.Y), End, End };
	return Out;
}

FDroneUiScene FDroneUiScene::Beside(const FDroneUiTheme& T, double Pixel, double MenuRight, double RowY, double PanelLeft)
{
	FDroneUiScene Out;
	Out.Mesh.Pixel = Pixel;
	HomeLand(Out.Mesh, T);
	const FVector2D End(PanelLeft, RowY);
	Out.Route = { FVector2D(MenuRight, RowY), End, End, End, End };
	return Out;
}

FDroneUiScene FDroneUiScene::Flight(const FDroneUiTheme& T, double Pixel, const FDroneUiMap& Map, double Wind, EDroneUiRow Selected, double MenuRight, double RowY, double HeadBottom)
{
	FDroneUiScene Out;
	FDroneUiMesh& Mesh = Out.Mesh;
	Mesh.Pixel = Pixel;
	// Carte tournée, réduite si elle est grande, au milieu de la place laissée par le menu.
	const double Scale = FMath::Min(1.0, 87 / FMath::Max(1.0, Map.Size.GetMax()));
	const FCamera Camera{ 74, 85 + (MenuRight - 47) / 2, 14, 27, 72 };
	const FVector2D Middle = Map.Size * (Scale < 1 ? FVector2D(0.39, 0.52) : FVector2D(0.5, 0.5));
	auto Turn = [&](const FVector2D& P) { return (P - Middle).GetRotated(FMath::RadiansToDegrees(0.42)); };
	auto Project = [&](const FVector2D& P, double Z)
	{
		const FVector2D Q = Turn(P) * Scale;
		return Camera.Project(Q.X, Z, Q.Y);
	};
	auto DepthOf = [&](const FVector2D& P) { return Turn(P).Y; };
	Land(Mesh, T, Camera, 20, 330, 1.09, [](double X, double Z)
		{ return FMath::Clamp((Z - 42) / 70, 0.0, 1.0) * (9 + 10 * FMath::Sin(X * 0.05 + Z * 0.03) + 4 * FMath::Sin(X * 0.14 - Z * 0.05)); });
	for (double X = 0; X <= Map.Size.X; X += 10)
	{
		Mesh.Line(FPath{ Project({ X, 0 }, 0), Project({ X, Map.Size.Y }, 0) }, 0.09, T.Grid);
	}
	for (double Y = 0; Y <= Map.Size.Y; Y += 10)
	{
		Mesh.Line(FPath{ Project({ 0, Y }, 0), Project({ Map.Size.X, Y }, 0) }, 0.09, T.Grid);
	}

	// Couloir lissé d'un portique à l'autre. Les hauteurs sont grossies pour se lire de loin.
	struct FFrame
	{
		FVector2D At;
		double Z;
		int32 Gate;
		FPath Corners;
		FVector2D Feet[2];
		double Depth;
	};
	TArray<FFrame> Frames;
	const int32 N = Map.Gates.Num();
	auto Lift = [](double Z) { return Z * 1.6 + 1.6; };
	for (int32 i = 0; i < N; ++i)
	{
		const FVector &A = Map.Gates[(i + N - 1) % N], &B = Map.Gates[i], &C = Map.Gates[(i + 1) % N], &D = Map.Gates[(i + 2) % N];
		const int32 Steps = FMath::Max(2, FMath::RoundToInt32(FVector::Dist2D(B, C) * Scale / 2.2));
		for (int32 j = 0; j < Steps; ++j)
		{
			const double S = double(j) / Steps;
			const FVector P = 0.5 * (2 * B + (C - A) * S + (2 * A - 5 * B + 4 * C - D) * S * S + (3 * B - A - 3 * C + D) * S * S * S);
			Frames.Add({ FVector2D(P), Lift(P.Z), j == 0 ? i + 1 : 0 });
		}
	}
	FPath Ground;
	for (int32 i = 0; i < Frames.Num(); ++i)
	{
		FFrame& F = Frames[i];
		// Avec un ou deux portiques, le couloir revient sur lui-même : viser alors le point suivant, sinon le nord.
		const FVector2D Next = Frames[(i + 1) % Frames.Num()].At;
		FVector2D Way = Next - Frames[(i + Frames.Num() - 1) % Frames.Num()].At;
		Way = (Way.IsNearlyZero() ? Next - F.At : Way).GetSafeNormal();
		Way = Way.IsZero() ? FVector2D(0, 1) : Way;
		const double W = (F.Gate ? 2.5 : 1.25) / FMath::Pow(Scale, 0.6), H = (F.Gate ? 1.7 : 0.8) / FMath::Pow(Scale, 0.3);
		const FVector2D Side = FVector2D(Way.Y, -Way.X) * W;
		F.Corners = { Project(F.At - Side, F.Z - H), Project(F.At + Side, F.Z - H), Project(F.At + Side, F.Z + H), Project(F.At - Side, F.Z + H) };
		F.Feet[0] = Project(F.At - Side, 0);
		F.Feet[1] = Project(F.At + Side, 0);
		F.Depth = DepthOf(F.At);
		Ground.Add(Project(F.At, 0));
	}
	if (Ground.Num())
	{
		Mesh.Line(Ground, 0.3, Fade(T.Line, 0.35), true);
	}

	// Du plus loin au plus près.
	const bool bHot = Selected == EDroneUiRow::Map || Selected == EDroneUiRow::Mode || Selected == EDroneUiRow::Go;
	TArray<TPair<double, TFunction<void()>>> Items;
	for (int32 i = 0; i < Frames.Num(); ++i)
	{
		Items.Emplace(Frames[i].Depth, [&, i]
			{
				const FFrame &F = Frames[i], &Next = Frames[(i + 1) % Frames.Num()];
				for (int32 c = 0; c < 4; ++c)
				{
					Mesh.Line(FPath{ F.Corners[c], Next.Corners[c] }, bHot ? 0.16 : 0.1, T.Active);
				}
				if (!F.Gate)
				{
					Mesh.Fill(F.Corners, Fade(T.Active, bHot ? 0.07 : 0.03));
					Mesh.Line(F.Corners, bHot ? 0.14 : 0.08, T.Active, true);
				}
			});
		if (Frames[i].Gate)
		{
			Items.Emplace(Frames[i].Depth - 0.1, [&, i]
				{
					const FFrame& F = Frames[i];
					const bool bOn = Selected == EDroneUiRow::Map || (bHot && F.Gate == 1);
					Mesh.Line(FPath{ F.Corners[0], F.Feet[0] }, 0.2, T.Ink);
					Mesh.Line(FPath{ F.Corners[1], F.Feet[1] }, 0.2, T.Ink);
					if (bOn)
					{
						Mesh.Fill(F.Corners, Fade(T.Active, 0.3));
					}
					Mesh.Line(F.Corners, bOn ? 0.6 : 0.36, bOn ? T.Active : T.Ink, true);
				});
		}
	}
	if (Map.Building.IsValid)
	{
		const FVector Min = Map.Building.Min, Max = Map.Building.Max;
		Items.Emplace(DepthOf(FVector2D(Map.Building.GetCenter())), [&, Min, Max]
			{
				// Une dalle tous les 3,5 m, un poteau tous les 6 m.
				for (int32 Floor = FMath::RoundToInt32(Max.Z / 3.5) - 1; Floor >= 0; --Floor)
				{
					const double Z = Floor * 3.5 * 1.6;
					const FPath Slab = { Project({ Min.X, Min.Y }, Z), Project({ Max.X, Min.Y }, Z), Project({ Max.X, Max.Y }, Z), Project({ Min.X, Max.Y }, Z) };
					if (Floor)
					{
						Mesh.Fill(Slab, Fade(T.Panel, 0.28));
					}
					Mesh.Line(Slab, 0.22, T.Ink, true);
				}
				const double Top = (Max.Z - 3.5) * 1.6;
				for (double Y = Max.Y; Y >= Min.Y; Y -= 6)
				{
					for (double X = Min.X; X <= Max.X; X += 6)
					{
						Mesh.Line(FPath{ Project({ X, Y }, 0), Project({ X, Y }, Top) }, 0.22, T.Ink);
					}
				}
			});
	}
	Items.StableSort([](const auto& A, const auto& B) { return A.Key > B.Key; });
	for (const auto& Item : Items)
	{
		Item.Value();
	}

	const bool bDrone = Selected == EDroneUiRow::Drone || Selected == EDroneUiRow::Damage;
	const FVector2D Pad = Project(Map.Start, 0);
	FPath Disc;
	Ellipse(Disc, Pad, bDrone ? 5 : 2.6, bDrone ? 1.6 : 0.8);
	Mesh.Fill(Disc, T.Panel);
	Mesh.Line(Disc, 0.25, bDrone ? T.Active : T.Ink, true);
	Drone(Mesh, T, Pad - FVector2D(0, bDrone ? 1.8 : 1), bDrone ? 2.5 : 1.25);

	// Route vers ce que change la ligne choisie.
	const FVector2D Start(MenuRight, RowY), Turned(MenuRight + 2.5, RowY);
	auto Direct = [&](const FVector2D& End) { return FDroneUiRoute{ Start, Turned, FVector2D(FMath::Min(MenuRight + 5, End.X), End.Y), End, End }; };
	Out.LabelY = 61.2;
	// Sans portique, la route mène au départ.
	switch (bHot && !Frames.Num() ? EDroneUiRow::Drone : Selected)
	{
	case EDroneUiRow::World:
	case EDroneUiRow::Weather:
	case EDroneUiRow::Look:
	{
		// Dans le ciel, sous le titre quand il est agrandi : une flèche vers le bas, l'air immobile, ou le vent ; pour l'ambiance, un soleil.
		const bool bWorld = Selected == EDroneUiRow::World;
		const FVector2D At(MenuRight + 13, FMath::Max(bWorld ? 11.0 : 8.0, HeadBottom + (bWorld ? 4 : 3)));
		if (bWorld)
		{
			Mesh.Line(FPath{ At - FVector2D(0, 5), At + FVector2D(0, 5) }, 0.5, T.Active);
			Mesh.Line(FPath{ At + FVector2D(-1.3, 3.4), At + FVector2D(0, 5), At + FVector2D(1.3, 3.4) }, 0.5, T.Active);
		}
		else if (Selected == EDroneUiRow::Weather && Wind > 0)
		{
			// Trois filets d'air, plus longs quand le vent est plus fort.
			const double Reach = 1.5 + FMath::Min(Wind, 12.0) * 0.35;
			for (int32 i = 0; i < 3; ++i)
			{
				// La pointe reste avant le texte.
				const FVector2D Head = At + FVector2D(i == 1 ? 2.2 : 3.2, 2.0 * (i - 1)), Tail = Head - FVector2D(Reach, 0);
				Mesh.Line(FPath{ Tail, Head }, 0.4, T.Active);
				Mesh.Line(FPath{ Head + FVector2D(-0.9, -0.7), Head, Head + FVector2D(-0.9, 0.7) }, 0.4, T.Active);
			}
		}
		else
		{
			for (int32 i = 0; i < 3; ++i)
			{
				FPath Ring;
				Ellipse(Ring, At, 1 + i * 1.3, 1 + i * 1.3);
				Mesh.Line(Ring, 0.3, T.Active, true);
			}
		}
		Out.Route = Direct(At - FVector2D(bWorld ? 1.6 : 3.8, 0));
		Out.LabelY = At.Y - 1.9;
		Out.bLabelInSky = true;
		break;
	}
	case EDroneUiRow::Map:
	{
		// Le portique le plus à gauche.
		const FFrame* Left = nullptr;
		for (const FFrame& F : Frames)
		{
			if (F.Gate && (!Left || F.Corners[0].X < Left->Corners[0].X))
			{
				Left = &F;
			}
		}
		double Edge = MAX_dbl, EdgeY = 0;
		for (const FVector2D& Corner : Left->Corners)
		{
			Edge = FMath::Min(Edge, Corner.X);
			EdgeY += Corner.Y / 4;
		}
		Out.Route = Direct(FVector2D(Edge - 0.3, EdgeY));
		break;
	}
	case EDroneUiRow::Drone:
	case EDroneUiRow::Damage:
		Out.Route = Direct(Pad - FVector2D(bDrone ? 5 : 2.6, 0));
		break;
	default:
	{
		const FVector2D Foot = (Frames[0].Corners[0] + Frames[0].Corners[1]) / 2;
		Out.Route = { Start, Turned, FVector2D(MenuRight + 5, 60.4), FVector2D(Foot.X, 60.4), Foot };
		Out.LabelY = 59.4;
		Out.RouteX = Foot.X;
	}
	}
	return Out;
}
