// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/StaticArray.h"
#include "CoreMinimal.h"

/** Rang de chaque nombre d'un réglage, comme dans `DsTuning`. Les axes : roulis, tangage, lacet, quatre nombres chacun. */
namespace DroneUiTune
{
enum EPlace : int32 { Type, Axes, AngleLimit = Axes + 12, AngleGain, ThrottleType, ThrottlePercent, AngleAux, AngleMin, AngleMax, Count };
}
/** Dans les unités de Betaflight. */
struct FDroneUiTuning : TStaticArray<int32, DroneUiTune::Count>
{
	FDroneUiTuning() : TStaticArray(InPlace, 0) {}
};

/** Mêmes valeurs que `DS_TUNER_*`. */
enum class EDroneUiTunerAction : uint8 { Read, Reset, Restore, Repair };

struct FDroneUiTuningVersion
{
	int32 Number = 0;
	/** 0 inconnue, 1 hors du jeu, 2 réglage, 3 réparation, 4 reprise, 5 origine. */
	int32 Reason = 0;
	/** Secondes Unix, 0 si inconnue. */
	int64 Unix = 0;

	bool operator==(const FDroneUiTuningVersion&) const = default;
};

/** Réglages Betaflight du drone choisi, à un instant. */
struct FDroneUiTuner
{
	/** Une demande est en cours : la suivante serait refusée. */
	bool bBusy = false;
	bool bHasTuning = false;
	FDroneUiTuning Now;
	/** Dernière demande refusée, `DS_TUNING_*` : 0 si tout va bien. */
	int32 Problem = 0, Value = 0, Min = 0, Max = 0;
	/** Nom d'un réglage dans Betaflight. */
	FString Name;
	/** Changements réussis. */
	int32 Done = 0;
	/** Huit au plus, les plus récentes d'abord. */
	TArray<FDroneUiTuningVersion> Versions;
	/** Le système refuse d'isoler Betaflight : tout le réseau local peut le joindre pendant une demande. */
	bool bOpenNetwork = false;

	bool operator==(const FDroneUiTuner&) const = default;
};
