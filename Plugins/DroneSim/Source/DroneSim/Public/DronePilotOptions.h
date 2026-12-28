// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "DroneOsdRules.h"

/** Réglages du pilote que le vol prend à son départ. Par défaut, rien ne change. */
struct FDronePilotOptions
{
	/** `FDroneSimControls::FDevice::Key` ; vide : le seul appareil branché. */
	FString Device;
	/** De 0 à 1, volume général compris. */
	float MotorVolume = 1, WindVolume = 1;
	/** Champ de la caméra et son angle vers le haut, en degrés ; vides : ceux de la fiche du drone. */
	TOptional<double> FieldOfView, CameraTilt;
	FDroneOsdOptions Osd;
	/** Image de la pluie et de la neige : 0 rien, 1 dans l'air, 2 et le sol mouillé, 3 et les gouttes sur l'objectif. */
	int32 Rain = 3;
};
