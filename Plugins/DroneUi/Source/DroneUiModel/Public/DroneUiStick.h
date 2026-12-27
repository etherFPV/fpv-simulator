// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

enum class EDroneUiAction : uint8 { Up, Down, Left, Right, Accept, Back };

/** Traduit un manche en actions de menu. */
class DRONEUIMODEL_API FDroneUiStick
{
public:
	/** Sur une radio, le côté droit valide et le gauche revient ; sur une manette, ils changent la valeur. */
	explicit FDroneUiStick(bool bInRadio) : bRadio(bInRadio) {}

	/** Le manche devra d'abord revenir au centre. */
	void Reset() { State = EState::NeedCentre; }
	/** Stick : droite et haut positifs, de -1 à 1. Now : secondes. */
	TOptional<EDroneUiAction> Update(const FVector2D& Stick, double Now);

private:
	enum class EState : uint8 { NeedCentre, Ready, Held };
	bool bRadio;
	EState State = EState::NeedCentre;
	EDroneUiAction Action = EDroneUiAction::Up;
	/** Côté du geste en cours. */
	FVector2D Side = FVector2D::ZeroVector;
	double NextRepeat = 0;
};
