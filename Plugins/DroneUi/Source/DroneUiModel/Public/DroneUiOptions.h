// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Réglages à valeurs fixes, dans l'ordre des écrans Image, Son, Affichage en vol puis Accessibilité. */
enum class EDroneUiOption : uint8 { Scale, Quality, Fps, Fov, Tilt, Rain, General, Motors, Wind, Away, Osd, OsdCurrent, OsdSpeed, OsdLaps, OsdGate, OsdSize, OsdBack, TextSize, Colors, Motion };
constexpr int32 DroneUiOptionCount = 20;

struct FDroneUiOptionInfo
{
	/** Clé d'interface.toml, et début des clés de textes. */
	const TCHAR* Key;
	const TCHAR* Text;
	/** Texte d'une valeur, avec {n} ; nul : toutes ont leur nom. */
	const TCHAR* Unit;
	/** Dans l'ordre de l'écran. Une valeur nommée a son texte : `Text.valeur`. */
	TArray<int32> Named, Values;
	int32 Default;
};
DRONEUIMODEL_API const FDroneUiOptionInfo& DroneUiOption(EDroneUiOption Option);

/** Valeurs choisies par le pilote. Par défaut, l'image est celle que le jeu a toujours eue. */
struct DRONEUIMODEL_API FDroneUiOptions
{
	int32 Values[DroneUiOptionCount];

	FDroneUiOptions();
	int32 operator[](EDroneUiOption Option) const { return Values[(int32)Option]; }
	int32& operator[](EDroneUiOption Option) { return Values[(int32)Option]; }
	bool operator==(const FDroneUiOptions&) const = default;
};

/** Fenêtre du jeu. Taille nulle : jamais choisie, celle du lancement reste. */
struct DRONEUIMODEL_API FDroneUiWindow
{
	bool bFullscreen = false;
	FIntPoint Size = FIntPoint::ZeroValue;

	bool IsChosen() const { return Size.X > 0 && Size.Y > 0; }
	bool operator==(const FDroneUiWindow& O) const { return bFullscreen == O.bFullscreen && Size == O.Size; }

	/** « plein 1920x1080 » ou « fenetre 1280x720 ». */
	FString Write() const;
	bool Read(const FString& Text);
};
