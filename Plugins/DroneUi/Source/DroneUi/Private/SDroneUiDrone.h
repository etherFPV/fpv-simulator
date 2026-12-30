// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimStage.h"
#include "DroneUiStyle.h"
#include "Styling/SlateBrush.h"
#include "Widgets/SLeafWidget.h"

/** Drone en 3D : tourne seul, à la souris ou au manche ; vue éclatée. Repeint seulement si quelque chose bouge. */
class SDroneUiDrone : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiDrone) {}
	SLATE_END_ARGS()
	void Construct(const FArguments&);

	/** `InDraft` : le drone à montrer. `InKept` : forme d'origine, tracée en pointillé là où elle diffère. `Chosen` : débuts d'emplacements. */
	void Show(const TSharedPtr<const FDroneSimModel>& InDraft, const TSharedPtr<const FDroneSimModel>& InKept, const TArray<FString>& Chosen, const FDroneUiTheme& InTheme, bool bInStill);
	void Resize(const FVector2D& InSize) { Wanted = InSize; }
	/** Vue éclatée, ou retour. */
	void Burst() { bApart = !bApart; }
	/** Manche de côté, de -1 à 1. */
	void Turn(double Stick) { Push = FMath::Abs(Stick) > 0.15 ? Stick : 0; }
	/** Nombre d'images peintes, pour les essais. */
	int32 Paints = 0;

	virtual FVector2D ComputeDesiredSize(float) const override { return Wanted; }
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;
	virtual int32 OnPaint(const FPaintArgs& Args, const FGeometry& Geometry, const FSlateRect& Cull, FSlateWindowElementList& Out, int32 Layer, const FWidgetStyle& Style, bool bEnabled) const override;
	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual FReply OnMouseButtonUp(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual FReply OnMouseMove(const FGeometry& Geometry, const FPointerEvent& Event) override;

private:
	/** Nul sans carte graphique. */
	TUniquePtr<FDroneSimStage> Stage;
	FSlateBrush Brush;
	TSharedPtr<const FDroneSimModel> Draft, Kept;
	FDroneUiTheme Theme = DroneUiStyle::Theme(true);
	FDroneSimStage::FView View;
	TOptional<FDroneSimStage::FView> Painted;
	FIntPoint PaintedSize = FIntPoint::ZeroValue;
	FVector2D Wanted = FVector2D(400, 300);
	double Push = 0, Dragged = 0, StillUntil = 0;
	bool bApart = false, bStill = false, bDirty = false;
	/** Une matière ou une forme neuve n'est prête qu'après quelques images : repeindre jusque-là. */
	double FreshUntil = 0;
};
