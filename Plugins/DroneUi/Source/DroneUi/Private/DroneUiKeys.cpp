// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiKeys.h"

TOptional<EDroneUiAction> DroneUiKeyAction(const FKey& Key)
{
	using enum EDroneUiAction;
	static const TMap<FKey, EDroneUiAction> Actions = {
		{ EKeys::Up, Up }, { EKeys::Down, Down }, { EKeys::Left, Left }, { EKeys::Right, Right }, { EKeys::Enter, Accept }, { EKeys::Escape, Back },
		{ EKeys::Gamepad_DPad_Up, Up }, { EKeys::Gamepad_DPad_Down, Down }, { EKeys::Gamepad_DPad_Left, Left }, { EKeys::Gamepad_DPad_Right, Right },
		{ EKeys::Gamepad_FaceButton_Bottom, Accept }, { EKeys::Gamepad_FaceButton_Right, Back }
	};
	const EDroneUiAction* Action = Actions.Find(Key);
	return Action ? *Action : TOptional<EDroneUiAction>();
}
