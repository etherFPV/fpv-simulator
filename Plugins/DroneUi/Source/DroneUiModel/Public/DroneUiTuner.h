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
	/** 0 inconnue, 1 hors du jeu, 2 réglage, 3 réparation, 4 reprise, 5 origine, 6 copie, 7 logiciel Betaflight. */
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
	/** Betaflight n'a pas pu être isolé : tout le réseau local peut le joindre pendant une demande. */
	bool bOpenNetwork = false;

	bool operator==(const FDroneUiTuner&) const = default;
};

/** Mêmes valeurs que `DS_APP_*` et `DS_SAVED_*`. */
enum class EDroneUiApp : uint8 { Unknown, Free, Connected };
enum class EDroneUiSaved : uint8 { Unchanged, Kept, Restored };

/** Établi du drone choisi, à un instant : USB branché, batterie débranchée. */
struct FDroneUiBench
{
	bool bFailed = false;
	/** Betaflight répond : faux au départ, et le temps d'un redémarrage. */
	bool bReady = false;
	EDroneUiApp App = EDroneUiApp::Unknown;
	/** Demandés par Betaflight, en %. */
	int32 Motors[4] = {};
	/** Sauvegardes reçues, puis la dernière et son heure ici. */
	int32 Saves = 0;
	EDroneUiSaved Last = EDroneUiSaved::Unchanged;
	FDateTime When;
	/** Un réglage nécessaire au vol manque. */
	bool bRepair = false;
	/** Port du logiciel déjà pris. */
	bool bShut = false;
	bool bOpenNetwork = false;
	/** Le logiciel officiel est sur cette machine. */
	bool bInstalled = false;

	bool operator==(const FDroneUiBench&) const = default;
};
