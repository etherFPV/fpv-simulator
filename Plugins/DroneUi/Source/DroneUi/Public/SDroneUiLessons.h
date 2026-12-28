// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiLessons.h"
#include "DroneUiStyle.h"
#include "Widgets/SCompoundWidget.h"

/** Dessine les leçons et leur transmet clavier, souris et manette. Invisible pendant le vol. */
class DRONEUI_API SDroneUiLessons : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiLessons) {}
		SLATE_ARGUMENT(FDroneUiSettings, Settings)
		SLATE_ARGUMENT(FDroneUiTheme, Theme)
		/** Retour à l'accueil. */
		SLATE_EVENT(FSimpleDelegate, OnClosed)
	SLATE_END_ARGS()
	void Construct(const FArguments& Args, TSharedRef<FDroneUiLessonsModel> InModel);

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnAnalogValueChanged(const FGeometry& Geometry, const FAnalogInputEvent& Event) override;
	virtual void OnFocusLost(const FFocusEvent& Event) override { PadStick = FVector2D::ZeroVector; }
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;

private:
	void Rebuild();
	TSharedRef<SWidget> Text(const FString& Content, double Size, FColor Color, bool bBold, double WrapAt) const;
	TSharedRef<SWidget> Panel(TSharedRef<SWidget> Content) const;
	TSharedRef<SWidget> Row(int32 Index, const FDroneUiLessonsModel::FRow& Content);

	TSharedPtr<FDroneUiLessonsModel> Model;
	FDroneUiSettings Settings;
	FDroneUiTheme Theme;
	FSimpleDelegate OnClosed;
	uint32 Shown = MAX_uint32;
	FVector2D PadStick = FVector2D::ZeroVector;
};
