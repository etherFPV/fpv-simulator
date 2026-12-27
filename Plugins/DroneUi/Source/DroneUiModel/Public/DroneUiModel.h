// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"
#include "DroneUiStick.h"
#include "DroneUiTexts.h"

enum class EDroneUiScreen : uint8 { Home, PreFlight };
/** Dernier appareil utilisé : il décide de la ligne d'aide. */
enum class EDroneUiInput : uint8 { Radio, Gamepad, Keyboard, Mouse };

/** Écrans, choix et textes, sans aucun affichage. Quatre actions suffisent partout : haut, bas, valider, retour. */
class DRONEUIMODEL_API FDroneUiModel
{
public:
	struct FRow
	{
		FString Label, Value, Count;
	};
	struct FPair
	{
		FString Name, Detail;
	};

	FDroneUiModel(TSharedRef<IDroneUiBackend> InBackend, FDroneUiTexts InTexts);

	void Do(EDroneUiAction Action, EDroneUiInput From);
	/** Souris : survol, puis clic sur une ligne. */
	void Hover(int32 Row);
	void Click(int32 Row);
	/** Manche droit d'une manette vue par Unreal. */
	void PadStick(const FVector2D& Stick, double Now);
	/** Faux avec une radio : Unreal peut la voir comme une manette, et le geste compterait deux fois. */
	bool UsesPad() const { return LastDevice != EDroneUiDevice::Radio; }
	/** À chaque image : lit la radio et l'avancement d'un vol demandé. */
	void Tick(double Now);

	/** Change à chaque modification visible, sauf l'avancement d'un chargement, à relire dans `Verdict`. */
	uint32 Revision() const { return Changes; }
	EDroneUiScreen Screen() const { return Current; }
	int32 Selected() const { return Current == EDroneUiScreen::Home ? HomeRow : FlightRow; }
	bool IsEditing() const { return BeforeEdit.IsSet(); }
	bool IsLoading() const { return bLoading; }
	const FDroneUiChoice& Choice() const { return Chosen; }
	/** Carte et drone choisis ; vides si la liste est vide. */
	const FDroneUiMap& Map() const;
	const FDroneUiDrone& Drone() const;

	FString Title() const;
	/** Mention permanente quand les données sont inventées, vide sinon. */
	FString Banner() const;
	FString Subtitle() const;
	TArray<FRow> Rows() const;
	/** Accueil : état de l'appareil et de Betaflight. */
	TArray<FPair> Status() const;
	/** Avant le vol : ce que change la ligne choisie. */
	FString Effect() const;
	/** Avant le vol : classement et record, refus, ou chargement. */
	FPair Verdict() const;
	/** Gestes du dernier appareil utilisé. Le dernier est toujours le retour. */
	TArray<FPair> Help() const;

private:
	int32 RowCount() const;
	/** Prêt à voler : appareil étalonné, et Betaflight en ordre. */
	bool IsReady() const { return LastDevice != EDroneUiDevice::None && bLastCalibrated && LastBetaflight == EDroneUiBetaflight::Ready; }
	/** Relit l'état du jeu, et ramène un choix qui n'existe plus au premier de sa liste. */
	void Refresh();
	TArray<FString> Options(EDroneUiRow Row) const;
	void ChangeValue(int32 Step);
	void Accept();
	void Back();
	void Open(EDroneUiScreen Screen);
	FString Number(double Value, int32 Decimals) const;

	TSharedRef<IDroneUiBackend> Backend;
	FDroneUiTexts Texts;
	TArray<EDroneUiEntry> Entries;
	FDroneUiStick Radio{ true };
	FDroneUiStick Pad{ false };
	EDroneUiInput LastInput = EDroneUiInput::Keyboard;
	EDroneUiDevice LastDevice = EDroneUiDevice::None;
	bool bLastCalibrated = false;
	EDroneUiBetaflight LastBetaflight = EDroneUiBetaflight::Stopped;
	EDroneUiScreen Current = EDroneUiScreen::Home;
	int32 HomeRow = 0;
	int32 FlightRow = 0;

	struct FChoiceState
	{
		FDroneUiChoice Choice;
		bool bDamageChosen;
	};
	FDroneUiChoice Chosen;
	/** Tant que le pilote n'a pas choisi les dégâts, ils suivent le mode. */
	bool bDamageChosen = false;
	TOptional<FChoiceState> BeforeEdit;

	bool bLoading = false;
	double Progress = 0;
	/** Message ponctuel, effacé à l'action suivante. */
	TOptional<FDroneUiMessage> Notice;
	uint32 Changes = 0;
};
