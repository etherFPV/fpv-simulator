// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

struct DsControls;

/** Radios et manettes vues hors d'un vol : choix, étalonnage guidé, axes. Une radio est réservée tant que cet objet vit : le détruire avant un vol. Aucun appel n'attend, sauf la destruction, le temps de rendre l'appareil. */
class DRONESIM_API FDroneSimControls
{
public:
	/** Mêmes valeurs que `DS_DEVICE_*`, `DS_CONTROL_*`. */
	enum class EState : uint8 { Unreadable, Default, Calibrated };
	enum class EAction : uint8 { Start, Confirm, Skip, Save, Cancel, Invert, DeadZone, Mode };
	struct FDevice
	{
		FString Key, Name;
		bool bGamepad = false;
		EState State = EState::Unreadable;
	};
	struct FView
	{
		TArray<FDevice> Devices;
		/** Appareil lu, ou INDEX_NONE. */
		int32 Used = INDEX_NONE;
		/** Roulis, tangage, gaz, lacet, en millièmes ; à lire si bHasSticks. */
		int32 Sticks[4] = {};
		bool bInverted[4] = {};
		bool bHasSticks = false;
		int32 DeadZone = 0;
		/** Mode de manches d'une manette, de 1 à 4 ; 0 sinon. */
		int32 Mode = 0;
		/** Manette : manche gauche (droite, haut) puis droit, en millièmes. */
		int32 Hands[4] = {};
		/** Armement puis Angle : bouton du noyau Linux ou INDEX_NONE, et s'ils sont tenus. */
		int32 Buttons[2] = { INDEX_NONE, INDEX_NONE };
		bool bHeld[2] = {};
		bool bWizard = false, bOptional = false;
		/** `DS_STEP_*` et `DS_GESTURE_*`. */
		int32 Step = 0, Gesture = 0;
		/** Étalonnages enregistrés depuis l'ouverture. */
		int32 Saves = 0;
		/** `DS_NOTE_*` : problème à dire au pilote. Le détail va au journal. */
		int32 Note = 0;
	};

	/** `Folder` : IDroneSimFlight::GetSettingsFolder. Nul en cas d'échec, expliqué dans OutError. */
	static TUniquePtr<FDroneSimControls> Open(const FString& Folder, const FString& Device, FString& OutError);
	~FDroneSimControls();
	FDroneSimControls(const FDroneSimControls&) = delete;
	FDroneSimControls& operator=(const FDroneSimControls&) = delete;

	void Choose(const FString& Device);
	void Do(EAction Action, int32 Value);
	FView Read() const;

private:
	explicit FDroneSimControls(DsControls* In) : Controls(In) {}
	DsControls* Controls;
	/** Dernier détail écrit au journal : une ligne par problème, pas par image. */
	mutable FString Logged;
};
