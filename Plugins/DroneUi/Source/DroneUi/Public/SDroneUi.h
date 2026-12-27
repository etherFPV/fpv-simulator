// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiModel.h"
#include "DroneUiStyle.h"
#include "Widgets/SCompoundWidget.h"

class SDroneUiScene;

/** Dessine le modèle et lui transmet clavier, souris et manette. */
class DRONEUI_API SDroneUi : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUi) {}
		SLATE_ARGUMENT(FDroneUiSettings, Settings)
	SLATE_END_ARGS()
	void Construct(const FArguments& Args, TSharedRef<FDroneUiModel> InModel);

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnAnalogValueChanged(const FGeometry& Geometry, const FAnalogInputEvent& Event) override;
	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual FReply OnMouseWheel(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;

private:
	void Rebuild();
	TSharedRef<SWidget> Text(const FString& Content, double Size, FColor Color, bool bBold = false, double WrapAt = 0) const;
	TSharedRef<SWidget> Panel(TSharedRef<SWidget> Content) const;
	TSharedRef<SWidget> Row(int32 Index, const FDroneUiModel::FRow& Content, double Width, double Height);
	TSharedRef<SWidget> Help();
	double Measure(const FString& Content, double Size, bool bBold) const;
	/** Avant le vol : une colonne par partie de ligne, à la taille de son plus long texte. */
	struct FColumns
	{
		double Label = 0, Value = 0, Count = 0;
	};
	FColumns Columns() const;
	double MenuWidth() const;

	TSharedPtr<FDroneUiModel> Model;
	FDroneUiSettings Settings;
	TSharedPtr<SDroneUiScene> Scene;
	TSharedPtr<SWidget> Front;
	uint32 Shown = MAX_uint32;
	EDroneUiScreen ShownScreen = EDroneUiScreen::Home;
	double ScreenSince = -1;
	FVector2D PadStick = FVector2D::ZeroVector;
};
