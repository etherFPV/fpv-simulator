// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiPad.h"

namespace
{
	using FPadPath = TArray<FVector2D>;

	FPadPath Circle(const FVector2D& At, double Radius)
	{
		FPadPath Out;
		for (int32 i = 0; i < 32; ++i)
		{
			Out.Add(At + FVector2D(Radius, 0).GetRotated(i * 360.0 / 32));
		}
		return Out;
	}

	/** Rond plein à bord doux. */
	void Dot(FDroneUiMesh& Mesh, const FVector2D& At, double Radius, FColor Color)
	{
		const FPadPath Edge = Circle(At, Radius);
		Mesh.Fill(Edge, Color);
		Mesh.Line(Edge, Mesh.Pixel, Color, true);
	}

	/** Courbes de Bézier à la suite : trois points par courbe après le premier. */
	FPadPath Curves(std::initializer_list<FVector2D> Points)
	{
		const FVector2D* P = Points.begin();
		FPadPath Out{ P[0] };
		for (; P + 3 < Points.end(); P += 3)
		{
			for (int32 i = 1; i <= 12; ++i)
			{
				Out.Add(FMath::CubicInterp(P[0], 3 * (P[1] - P[0]), P[3], 3 * (P[3] - P[2]), i / 12.0));
			}
		}
		return Out;
	}

	const FVector2D Faces[] = { { 0, -1 }, { 1, 0 }, { 0, 1 }, { -1, 0 } };
}

void DroneUiPad::Pad(FDroneUiMesh& Mesh, const FDroneUiTheme& T, const FDroneUiControls& Controls, int32 Focus)
{
	const FVector2D Up(0, -44);
	// Moitié gauche ; la droite est son reflet.
	FPadPath Body = Curves({ { 320, 60 }, { 305, 60 }, { 285, 60 }, { 270, 60 }, { 250, 50 }, { 190, 44 }, { 150, 62 }, { 100, 84 }, { 68, 210 }, { 80, 268 }, { 88, 306 }, { 134, 304 }, { 158, 262 }, { 174, 234 }, { 194, 224 }, { 220, 224 }, { 250, 224 }, { 290, 224 }, { 320, 224 } });
	for (int32 i = Body.Num() - 2; i > 0; --i)
	{
		Body.Add(FVector2D(640 - Body[i].X, Body[i].Y));
	}
	for (FVector2D& P : Body)
	{
		P += Up;
	}
	Mesh.Line(Body, 3, T.Ink, true);
	const FPadPath Screen{ FVector2D(268, 72) + Up, FVector2D(372, 72) + Up, FVector2D(364, 128) + Up, FVector2D(276, 128) + Up };
	Mesh.Line(Screen, 2, T.Line, true);
	FPadPath Cross;
	for (const FVector2D& P : { FVector2D(-9, -27), FVector2D(9, -27), FVector2D(9, -9), FVector2D(27, -9), FVector2D(27, 9), FVector2D(9, 9), FVector2D(9, 27), FVector2D(-9, 27), FVector2D(-9, 9), FVector2D(-27, 9), FVector2D(-27, -9), FVector2D(-9, -9) })
	{
		Cross.Add(FVector2D(169, 125) + Up + P);
	}
	Mesh.Line(Cross, 2, T.Line, true);

	for (int32 Hand = 0; Hand < 2; ++Hand)
	{
		const FVector2D At = FVector2D(Hand ? 395 : 245, 174) + Up;
		const bool bOn = Focus == FDroneUiControls::Both || (Focus >= 0 && Controls.IsLeft(Focus) == (Hand == 0));
		Mesh.Line(Circle(At, 38), bOn ? 5 : 2, bOn ? T.Active : T.Ink, true);
		Mesh.Line(FPadPath{ At - FVector2D(34, 0), At + FVector2D(34, 0) }, 1.5, T.Line);
		Mesh.Line(FPadPath{ At - FVector2D(0, 34), At + FVector2D(0, 34) }, 1.5, T.Line);
		// Un coin poussé à fond reste dans le rond.
		const FVector2D Push = FVector2D(Controls.Hands[2 * Hand], -Controls.Hands[2 * Hand + 1]) / 100;
		Dot(Mesh, At + 24 * Push.GetClampedToMaxSize(1), 17, T.Active);
	}
	for (int32 i = 0; i < 4; ++i)
	{
		const FVector2D At = FVector2D(470, 124) + Up + 30 * Faces[i];
		Mesh.Line(Circle(At, 15), 2, T.Line, true);
		for (int32 k = 0; k < 2; ++k)
		{
			if (Controls.Face(Controls.Buttons[k]) == i)
			{
				Mesh.Line(Circle(At, 15), 4, T.Ink, true);
				Dot(Mesh, At, Controls.bHeld[k] ? 15 : 6, Controls.bHeld[k] ? T.Active : T.Ink);
			}
		}
	}
}

void DroneUiPad::Craft(FDroneUiMesh& Mesh, const FDroneUiTheme& T, double Meters)
{
	// De 6 cm à plus d'un mètre : le logarithme garde le petit lisible et le grand dans sa place.
	const double Share = Meters > 0 ? FMath::GetMappedRangeValueClamped(FVector2D(FMath::Loge(0.06), FMath::Loge(2.0)), FVector2D(0.45, 1), FMath::Loge(Meters)) : 0.7;
	const FVector2D Middle(Width / 2, 118);
	const double Reach = 108 * Share, Disc = 0.42 * Reach, Arm = Reach - Disc;
	for (const FVector2D& Way : { FVector2D(-1, -1), FVector2D(1, -1), FVector2D(1, 1), FVector2D(-1, 1) })
	{
		const FVector2D At = Middle + Arm * Way;
		Mesh.Line(FPadPath{ Middle, At }, 9 * Share, T.Ink);
		Mesh.Line(Circle(At, Disc), 2, T.Line, true);
		const FVector2D Blade = FVector2D(0.92 * Disc, 0).GetRotated(-35 * Way.X * Way.Y);
		Mesh.Line(FPadPath{ At - Blade, At + Blade }, 5 * Share, T.Ink);
		Dot(Mesh, At, 8 * Share, T.Ink);
	}
	const FVector2D Body = FVector2D(15, 27) * Share;
	Mesh.Fill(FPadPath{ Middle - Body, Middle + FVector2D(Body.X, -Body.Y), Middle + Body, Middle + FVector2D(-Body.X, Body.Y) }, T.Active);
	// L'avant.
	Mesh.Fill(FPadPath{ Middle + FVector2D(0, -Body.Y - 15 * Share), Middle + FVector2D(11 * Share, -Body.Y - 2), Middle + FVector2D(-11 * Share, -Body.Y - 2) }, T.Active);
	const double Y = 250;
	Mesh.Line(FPadPath{ Middle + FVector2D(-Reach, Y - Middle.Y), Middle + FVector2D(Reach, Y - Middle.Y) }, 2, T.Ink);
	for (const double Side : { -1.0, 1.0 })
	{
		Mesh.Line(FPadPath{ FVector2D(Middle.X + Side * Reach, Y - 8), FVector2D(Middle.X + Side * Reach, Y + 8) }, 2, T.Ink);
	}
}

void DroneUiPad::Arrows(FDroneUiMesh& Mesh, FColor Color, bool bVertical)
{
	auto At = [&](double Along, double Across) { return FVector2D(Icon / 2, Icon / 2) + (bVertical ? FVector2D(Across, Along) : FVector2D(Along, Across)); };
	Mesh.Line(FPadPath{ At(-9, 0), At(9, 0) }, 3, Color);
	for (const double Side : { -1.0, 1.0 })
	{
		Mesh.Fill(FPadPath{ At(15 * Side, 0), At(6 * Side, -7), At(6 * Side, 7) }, Color);
	}
}

void DroneUiPad::Button(FDroneUiMesh& Mesh, const FDroneUiTheme& T, int32 Face, bool bHeld)
{
	const FVector2D Middle(Icon / 2, Icon / 2);
	const FColor On = bHeld ? T.Active : T.Ink;
	if (Face == INDEX_NONE)
	{
		Dot(Mesh, Middle, 8, On);
		return;
	}
	for (int32 i = 0; i < 4; ++i)
	{
		const FVector2D At = Middle + 10 * Faces[i];
		if (i == Face)
		{
			Dot(Mesh, At, 5.5, On);
		}
		else
		{
			Mesh.Line(Circle(At, 4.5), 1.5, T.Ink, true);
		}
	}
}

void DroneUiPad::Bar(FDroneUiMesh& Mesh, const FDroneUiTheme& T, const FVector2D& Size, int32 Value, bool bCentre, bool bFocus)
{
	auto Box = [&](double From, double To) { return FPadPath{ FVector2D(From, 1), FVector2D(To, 1), FVector2D(To, Size.Y - 1), FVector2D(From, Size.Y - 1) }; };
	const double Middle = Size.X / 2, At = FMath::Clamp(Middle + (Middle - 1) * Value / 100, 1.0, Size.X - 1), From = bCentre ? Middle : 1;
	Mesh.Fill(Box(FMath::Min(From, At), FMath::Max(From, At)), T.Active);
	Mesh.Line(Box(1, Size.X - 1), bFocus ? 4 : 2, bFocus ? T.Active : T.Ink, true);
	if (bCentre)
	{
		Mesh.Line(FPadPath{ FVector2D(Middle, 0), FVector2D(Middle, Size.Y) }, 2, T.Ink);
	}
}
