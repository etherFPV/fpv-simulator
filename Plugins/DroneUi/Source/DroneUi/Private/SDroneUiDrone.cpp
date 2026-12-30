// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "SDroneUiDrone.h"

#include "DroneSimWorkshop.h"
#include "DroneUiMesh.h"
#include "DroneUiSlate.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Misc/App.h"
#include "Rendering/DrawElements.h"

namespace
{
/** Degrés par seconde, puis tours d'hélice par seconde : lent, pour lire le sens. */
constexpr double DroneTurn = 14, DronePush = 120, DroneBlades = 0.12, DroneBurst = 2.5;
/** Secondes sans tourner seul après un geste du pilote. */
constexpr double DroneRest = 4, DroneFresh = 0.5;

/** Tirets de la même longueur à l'écran. */
void Dash(FDroneUiMesh& Mesh, const TArray<FVector2D>& Path, double Width, FColor Color)
{
	constexpr double On = 7, Off = 6;
	double At = 0;
	for (int32 i = 1; i < Path.Num(); ++i)
	{
		const FVector2D From = Path[i - 1], Way = Path[i] - From;
		const double Length = Way.Size();
		for (double Done = 0; Length > 0 && Done < Length;)
		{
			const double Phase = FMath::Fmod(At, On + Off), Step = FMath::Min(Length - Done, (Phase < On ? On : On + Off) - Phase + 1e-6);
			if (Phase < On)
			{
				Mesh.Line({ From + Way * (Done / Length), From + Way * ((Done + Step) / Length) }, Width, Color);
			}
			Done += Step;
			At += Step;
		}
	}
}
}

void SDroneUiDrone::Construct(const FArguments&)
{
	SetClipping(EWidgetClipping::ClipToBounds);
	// L'avant vers la droite, un peu tourné vers nous.
	View.Yaw = 40;
}

void SDroneUiDrone::Show(const TSharedPtr<const FDroneSimModel>& InDraft, const TSharedPtr<const FDroneSimModel>& InKept, const TArray<FString>& Chosen, const FDroneUiTheme& InTheme, bool bInStill)
{
	Theme = InTheme;
	bStill = bInStill;
	if (Draft != InDraft || Kept != InKept)
	{
		Draft = InDraft;
		Kept = InKept;
		bDirty = true;
		// Même échelle avant et après : un bras plus long se voit plus long.
		for (int32 i = 0; i < 2; ++i)
		{
			View.Rooms[i].Reset();
			for (const FDroneSimModel* One : { Draft.Get(), Kept.Get() })
			{
				if (One)
				{
					FDroneSimStage::Fit(View.Rooms[i], *One, i);
				}
			}
		}
	}
	if (!Draft || !FApp::CanEverRender())
	{
		return;
	}
	if (!Stage)
	{
		Stage = MakeUnique<FDroneSimStage>();
		Brush.SetResourceObject(Stage->Image());
	}
	Stage->Show(Draft);
	FDroneSimLook Look;
	for (int32 i = 0; i < UE_ARRAY_COUNT(Look.Roles); ++i)
	{
		Look.Roles[i] = FLinearColor(Theme.Roles[i]);
	}
	Look.Chosen = FLinearColor(Theme.Active);
	Look.Slots = Chosen;
	Stage->Dress(Look);
	bDirty = true;
}

void SDroneUiDrone::Tick(const FGeometry& Geometry, const double Now, const float Delta)
{
	const double Step = FMath::Min(Delta, 0.1f);
	if (Push != 0)
	{
		View.Yaw -= Step * DronePush * Push;
		StillUntil = Now + DroneRest;
	}
	else if (HasMouseCapture())
	{
		StillUntil = Now + DroneRest;
	}
	else if (!bStill && Now > StillUntil)
	{
		View.Yaw += Step * DroneTurn;
	}
	View.Yaw = FMath::Fmod(View.Yaw + 360, 360.0);
	View.Turn = bStill ? 0 : FMath::Frac(View.Turn + Step * DroneBlades);
	View.Apart = bStill ? bApart : FMath::Clamp(View.Apart + (bApart ? Step : -Step) * DroneBurst, 0.0, 1.0);
	// Tant que la matière n'est pas prête, puis encore un peu : l'image peinte au repos doit être la bonne.
	if (bDirty || (Stage && !Stage->IsReady()))
	{
		FreshUntil = Now + DroneFresh;
		bDirty = false;
	}
	const FVector2D Pixels = Geometry.GetLocalSize() * Geometry.GetAccumulatedLayoutTransform().GetScale();
	const FIntPoint Size(FMath::RoundToInt32(Pixels.X), FMath::RoundToInt32(Pixels.Y));
	if (!Stage || !Draft || Size.GetMin() < 8 || (Now > FreshUntil && Painted == View && PaintedSize == Size))
	{
		return;
	}
	Stage->Paint(View, Size);
	Painted = View;
	PaintedSize = Size;
	++Paints;
	Brush.ImageSize = Pixels;
}

int32 SDroneUiDrone::OnPaint(const FPaintArgs&, const FGeometry& Geometry, const FSlateRect&, FSlateWindowElementList& Out, int32 Layer, const FWidgetStyle& Style, bool) const
{
	if (!Painted || !Draft)
	{
		return Layer;
	}
	// L'image porte la transparence à l'envers, et ses couleurs en tiennent déjà compte.
	FSlateDrawElement::MakeBox(Out, Layer, Geometry.ToPaintGeometry(), &Brush, ESlateDrawEffect::InvertAlpha | ESlateDrawEffect::PreMultipliedAlpha, FLinearColor(1, 1, 1, Style.GetColorAndOpacityTint().A));
	if (Painted->Apart > 0)
	{
		return Layer;
	}
	const FVector2D Size = Geometry.GetLocalSize();
	FDroneUiMesh Mesh;
	Mesh.Pixel = 1 / Geometry.GetAccumulatedLayoutTransform().GetScale();
	if (Kept && Kept != Draft)
	{
		for (const TArray<FVector>& Line : FDroneSimStage::Moved(*Kept, *Draft))
		{
			Dash(Mesh, FDroneSimStage::Project(*Painted, Line, Size), 2, Theme.Ink);
		}
	}
	// Blanche, bordée de sombre : lisible sur la batterie jaune comme sur un panneau blanc.
	const FVector2D Cg = FDroneSimStage::Project(*Painted, { Draft->Cg }, Size)[0];
	for (const auto& [Reach, Thick, Color] : { TTuple<double, double, FColor>(15, 8, FColor(20, 33, 61)), { 13, 4, FColor::White } })
	{
		Mesh.Line({ Cg - FVector2D(Reach, 0), Cg + FVector2D(Reach, 0) }, Thick, Color);
		Mesh.Line({ Cg - FVector2D(0, Reach), Cg + FVector2D(0, Reach) }, Thick, Color);
	}
	DroneUiSlate::DrawMesh(Out, Layer + 1, Mesh, Geometry.GetAccumulatedRenderTransform(), 1);
	return Layer + 1;
}

FReply SDroneUiDrone::OnMouseButtonDown(const FGeometry&, const FPointerEvent& Event)
{
	if (Event.GetEffectingButton() != EKeys::LeftMouseButton || !Draft)
	{
		return FReply::Unhandled();
	}
	Dragged = 0;
	return FReply::Handled().CaptureMouse(AsShared());
}

FReply SDroneUiDrone::OnMouseButtonUp(const FGeometry&, const FPointerEvent&)
{
	if (!HasMouseCapture())
	{
		return FReply::Unhandled();
	}
	if (Dragged < 4)
	{
		Burst();
	}
	return FReply::Handled().ReleaseMouseCapture();
}

FReply SDroneUiDrone::OnMouseMove(const FGeometry&, const FPointerEvent& Event)
{
	if (!HasMouseCapture())
	{
		return FReply::Unhandled();
	}
	const double Way = Event.GetCursorDelta().X;
	Dragged += FMath::Abs(Way);
	View.Yaw -= 0.4 * Way;
	return FReply::Handled();
}
