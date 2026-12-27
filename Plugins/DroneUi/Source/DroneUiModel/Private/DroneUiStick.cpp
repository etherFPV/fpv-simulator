// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiStick.h"

namespace
{
	constexpr double Start = 0.5;
	constexpr double Release = 0.25;
	constexpr double FirstRepeat = 0.4;
	constexpr double Repeat = 0.12;
}

TOptional<EDroneUiAction> FDroneUiStick::Update(const FVector2D& Stick, double Now)
{
	const double Far = Stick.GetAbsMax();
	if (Far < Release)
	{
		State = EState::Ready;
	}
	else if (State == EState::Ready && Far >= Start)
	{
		State = EState::Held;
		NextRepeat = Now + FirstRepeat;
		if (FMath::Abs(Stick.X) > FMath::Abs(Stick.Y))
		{
			Side = FVector2D(FMath::Sign(Stick.X), 0);
			Action = bRadio ? (Side.X > 0 ? EDroneUiAction::Accept : EDroneUiAction::Back) : (Side.X > 0 ? EDroneUiAction::Right : EDroneUiAction::Left);
		}
		else
		{
			Side = FVector2D(0, FMath::Sign(Stick.Y));
			Action = Side.Y > 0 ? EDroneUiAction::Up : EDroneUiAction::Down;
		}
		return Action;
	}
	else if (State == EState::Held && (Stick | Side) < Start)
	{
		// Un manche qui tremble autour du seuil ne répète rien.
		NextRepeat = Now + FirstRepeat;
	}
	else if (State == EState::Held && Now >= NextRepeat && Action != EDroneUiAction::Accept && Action != EDroneUiAction::Back)
	{
		NextRepeat = Now + Repeat;
		return Action;
	}
	return {};
}
