// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiModel.h"
#include "DroneUiStyle.h"
#include "Widgets/SCompoundWidget.h"

class SDroneUiDrone;
class SDroneUiScene;
class STextBlock;

/** Dessine le modèle et lui transmet clavier, souris et manette. */
class DRONEUI_API SDroneUi : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUi) {}
		SLATE_ARGUMENT(FDroneUiSettings, Settings)
	SLATE_END_ARGS()
	void Construct(const FArguments& Args, TSharedRef<FDroneUiModel> InModel);

	TSharedRef<FDroneUiModel> GetModel() const { return Model.ToSharedRef(); }
	/** Nombre de décors calculés, pour les essais. */
	int32 SceneBuilds() const;

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnKeyUp(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnMouseButtonUp(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual void OnMouseLeave(const FPointerEvent& Event) override;
	virtual FReply OnAnalogValueChanged(const FGeometry& Geometry, const FAnalogInputEvent& Event) override;
	virtual void OnFocusLost(const FFocusEvent& Event) override;
	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual FReply OnMouseWheel(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual void Tick(const FGeometry& Geometry, const double Now, const float Delta) override;

private:
	void Rebuild();
	/** Met `Content`, de 1920 × 1080, à la taille de la fenêtre. */
	void Show(const TSharedRef<SWidget>& Content, bool bPause);
	const FDroneUiTheme& Colors() const;
	/** Clic sur un élément : bouton gauche seulement. */
	FReply Press(const FPointerEvent& Event, bool bDouble, TFunctionRef<void()> Action);
	void OnDeviceChange(EInputDeviceConnectionState State, FPlatformUserId User, FInputDeviceId Device);
	TSharedRef<STextBlock> Text(const FString& Content, double Size, FColor Color, bool bBold = false, double WrapAt = 0) const;
	TSharedRef<SWidget> Panel(TSharedRef<SWidget> Content) const;
	TSharedRef<SWidget> Row(int32 Index, const FDroneUiModel::FRow& Content, double Width, double Height);
	TSharedRef<SWidget> Help();
	/** Écran Commandes : la manette ou les voies de la radio, en mouvement. Wide : place du dessin ; Tall : hauteur des lignes. */
	TSharedRef<SWidget> Pilot(double Wide, double Tall) const;
	/** Dessin et fiche du drone choisi. */
	TSharedRef<SWidget> Craft(double Wide, double Tall) const;
	/** Atelier : le drone en 3D, ce que donne ce montage, puis le message. */
	TSharedRef<SWidget> Shop(double Wide, double Tall) const;
	double Measure(const FString& Content, double Size, bool bBold, double Scale = 1) const;
	/** Avant le vol : une colonne par partie de ligne, à la taille de son plus long texte. */
	struct FColumns
	{
		double Label = 0, Value = 0, Count = 0;
	};
	FColumns Columns() const;
	double MenuWidth() const;

	TSharedPtr<FDroneUiModel> Model;
	/** Options de lancement, puis ce qui vaut avec les réglages du pilote. */
	FDroneUiSettings Given, Settings;
	TSharedPtr<SDroneUiScene> Scene;
	/** Atelier, et « Ton drone » s'il vient d'ici. */
	TSharedPtr<SDroneUiDrone> Drone;
	TSharedPtr<SWidget> Front;
	TSharedPtr<STextBlock> VerdictDetail;
	bool bClickOpened = false;
	/** Dernière position de la souris sur une ligne ; vide tant qu'elle n'est pas connue. */
	TOptional<FVector2D> MouseAt;
	uint32 Shown = MAX_uint32;
	EDroneUiScreen ShownScreen = EDroneUiScreen::Home;
	double ScreenSince = -1;
	FVector2D PadStick = FVector2D::ZeroVector;
};
