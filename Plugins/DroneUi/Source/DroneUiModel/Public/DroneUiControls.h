// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Unreadable : le système refuse son ouverture. Default : lu sans étalonnage du pilote ; une radio est alors à étalonner. */
enum class EDroneUiCalibration : uint8 { Unreadable, Default, Calibrated };
enum class EDroneUiControl : uint8 { Start, Confirm, Skip, Save, Cancel, Invert, DeadZone };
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
	bool bWizard = false, bOptional = false;
	EDroneUiStep Step = EDroneUiStep::Rest;
	/** Dernier geste refusé, 0 sinon : `DS_GESTURE_*`. */
	int32 Gesture = 0;
	/** Étalonnages enregistrés. */
	int32 Saves = 0;
	/** Problème à dire, 0 sinon : `DS_NOTE_*`. */
	int32 Note = 0;

	bool operator==(const FDroneUiControls&) const = default;
	const FDroneUiPilotDevice* Device() const { return Devices.IsValidIndex(Used) ? &Devices[Used] : nullptr; }
};
