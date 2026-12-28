// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiExtensions.h"
#include "DroneUiStyle.h"
#include "Widgets/SCompoundWidget.h"

/** Dessine l'écran « Extensions » dans la scène de 1920 × 1080 de SDroneUi, qui lui donne la mise à l'échelle et la radio. */
class DRONEUI_API SDroneUiExtensions : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiExtensions) {}
		SLATE_ARGUMENT(FDroneUiSettings, Settings)
		SLATE_ARGUMENT(bool, Night)
		/** Le pilote quitte l'écran. */
		SLATE_EVENT(FSimpleDelegate, OnLeave)
	SLATE_END_ARGS()
	void Construct(const FArguments& Args, TSharedRef<FDroneUiExtensionsScreen> InScreen);

	/** Clavier, manette ou radio. */
	void Do(EDroneUiAction Action) { Leave(Screen->Do(Action)); }

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;

private:
	void Rebuild();
	void Leave(bool bStays);
	TSharedRef<SWidget> Text(const FString& Content, double Size, FColor Color, bool bBold = false, double WrapAt = 0) const;
	TSharedRef<SWidget> Row(int32 Index, const FDroneUiModel::FRow& Content);

	TSharedPtr<FDroneUiExtensionsScreen> Screen;
	FDroneUiSettings Settings;
	bool bNight = true;
	FSimpleDelegate OnLeave;
	uint32 Shown = MAX_uint32;
	/** Dernière position de la souris sur une ligne ; vide tant qu'elle n'est pas connue. */
	TOptional<FVector2D> MouseAt;
};
