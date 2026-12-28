// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiExtensions.h"
#include "DroneUiStyle.h"
#include "Widgets/SCompoundWidget.h"

/** Dessine l'écran « Extensions » dans la scène de 1920 × 1080 de SDroneUi, qui garde les touches et donne la mise à l'échelle. */
class DRONEUI_API SDroneUiExtensions : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiExtensions) {}
		SLATE_ARGUMENT(FDroneUiSettings, Settings)
	SLATE_END_ARGS()
	void Construct(const FArguments& Args, TSharedRef<FDroneUiModel> InModel);
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;

private:
	void Rebuild();
	const FDroneUiTheme& Colors() const;
	TSharedRef<SWidget> Text(const FString& Content, double Size, FColor Color, bool bBold = false, double WrapAt = 0) const;
	TSharedRef<SWidget> Row(int32 Index, const FDroneUiModel::FRow& Content);

	/** Les gestes passent par le modèle, qui sait quitter la page. */
	TSharedPtr<FDroneUiModel> Model;
	TSharedPtr<FDroneUiExtensionsScreen> Screen;
	FDroneUiSettings Settings;
	uint32 Shown = MAX_uint32;
	/** Dernière position de la souris sur une ligne ; vide tant qu'elle n'est pas connue. */
	TOptional<FVector2D> MouseAt;
};
