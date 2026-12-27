// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiStick.h"
#include "InputCoreTypes.h"

/** Action d'une touche du clavier ou d'un bouton de manette. */
DRONEUI_API TOptional<EDroneUiAction> DroneUiKeyAction(const FKey& Key);
