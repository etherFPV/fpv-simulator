// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Unreadable : le système refuse son ouverture. Default : lu sans étalonnage du pilote ; une radio est alors à étalonner. */
enum class EDroneUiCalibration : uint8 { Unreadable, Default, Calibrated };
enum class EDroneUiControl : uint8 { Start, Confirm, Skip, Save, Cancel, Invert, DeadZone, Mode };
/** Étapes de l'étalonnage : mêmes valeurs que `DS_STEP_*`. */
enum class EDroneUiStep : uint8 { Rest, Extremes, Throttle, Yaw, Pitch, Roll, Arm, Angle, Pause, Respawn, Done };

struct FDroneUiPilotDevice
{
	/** Ce qui se garde dans les réglages. */
	FString Key, Name;
	bool bGamepad = false;
	EDroneUiCalibration State = EDroneUiCalibration::Default;

	bool operator==(const FDroneUiPilotDevice&) const = default;
};

/** Écrans Commandes et Étalonnage, à un instant. */
struct FDroneUiControls
{
	TArray<FDroneUiPilotDevice> Devices;
	/** Appareil lu, ou INDEX_NONE. */
	int32 Used = INDEX_NONE;
	/** Roulis, tangage, gaz, lacet, étalonnés, en %, arrondis pour ne pas redessiner sans cesse. */
	int32 Sticks[4] = {};
	bool bInverted[4] = {};
	bool bHasSticks = false;
	/** En %, manette seulement. */
	int32 DeadZone = 0;
	/** Mode de manches d'une manette, de 1 à 4 ; 0 pour une radio, qui a le sien. */
	int32 Mode = 0;
	/** Manette : manche gauche (droite, haut) puis droit, là où sont les doigts, en %. */
	int32 Hands[4] = {};
	/** Armement puis Angle : bouton du noyau Linux ou INDEX_NONE, et s'ils sont tenus. */
	int32 Buttons[2] = { INDEX_NONE, INDEX_NONE };
	bool bHeld[2] = {};
	bool bWizard = false, bOptional = false;
	EDroneUiStep Step = EDroneUiStep::Rest;
	/** Dernier geste refusé, 0 sinon : `DS_GESTURE_*`. */
	int32 Gesture = 0;
	/** Étalonnages enregistrés. */
	int32 Saves = 0;
	/** Problème à dire, 0 sinon : `DS_NOTE_*`. */
	int32 Note = 0;

	bool operator==(const FDroneUiControls&) const = default;
	/** Ce que règle une ligne quand ce sont les deux manches à la fois. */
	static constexpr int32 Both = 6;
	/** Remplissage d'une barre, de -100 à 100 : roulis, tangage, gaz (lus de 0 à 100), lacet, armement, Angle. */
	int32 Level(int32 Bar) const { return Bar > 3 ? (bHeld[Bar - 4] ? 100 : -100) : Bar == 2 ? 2 * Sticks[2] - 100 : Sticks[Bar]; }
	/** Manche gauche, pour roulis, tangage, gaz ou lacet dans ce mode. */
	bool IsLeft(int32 Channel) const { return Channel == 0 ? Mode > 2 : Channel == 1 ? Mode % 2 == 1 : Channel == 2 ? Mode % 2 == 0 : Mode < 3; }
	/** Place d'un bouton parmi les quatre de droite : 0 en haut, 1 à droite, 2 en bas, 3 à gauche ; INDEX_NONE pour un autre. */
	DRONEUIMODEL_API int32 Face(int32 Button) const;
	const FDroneUiPilotDevice* Device() const { return Devices.IsValidIndex(Used) ? &Devices[Used] : nullptr; }
};
