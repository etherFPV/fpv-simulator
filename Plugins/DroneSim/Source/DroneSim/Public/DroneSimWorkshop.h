// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

struct DsWorkshop;

/** Atelier : change hélices, moteurs et batterie d'un drone, dans le dossier du joueur. Aucun appel n'attend, sauf la destruction pendant une demande : la confier à `IDroneSimFlight::CloseWorkshop`. */
class DRONESIM_API FDroneSimWorkshop
{
public:
	/** Mêmes valeurs que `DS_WORKSHOP_*`. */
	enum class EAction : uint8 { Keep, Validate, Stop };
	static constexpr int32 Slots = 3, Times = 4;
	struct FReport
	{
		/** En kg, en fois le poids, en A. */
		double Mass = 0, Thrust = 0, Current = 0;
		/** Fourchettes : gaz de 0 à 1, puis secondes. */
		FVector2D Hover, Endurance[Times];
		/** `DS_SOURCE_*` */
		int32 Source = 0;
	};
	struct FFinding
	{
		/** `DS_FINDING_*` */
		int32 Code = 0;
		bool bRefusal = false;
		double Value = 0, Limit = 0;
		/** Pièce à essayer, ou INDEX_NONE. */
		int32 TrySlot = INDEX_NONE, TryPart = INDEX_NONE;
	};
	struct FView
	{
		bool bBusy = false, bFlying = false, bKept = false;
		/** `Problem` : `DS_WORKSHOP_*`. `Failed` : 1 batterie pleine, 2 faible, 3 les deux. */
		int32 Elapsed = 0, Done = 0, Problem = 0, Failed = 0, Drone = 0;
		int32 Parts[Slots] = {};
		TOptional<FReport> Before, After;
		TArray<FFinding> Findings;
	};
	struct FDrone
	{
		/** « local/nom », ou vide pour un modèle. */
		FString Id, Name;
		/** Rang de ses pièces, ou INDEX_NONE. */
		int32 Parts[Slots] = {};
		bool bModel = false, bReady = false;
		/** `DS_CHECK_*` */
		int32 Check = 0;
	};
	struct FPart
	{
		/** Nom d'une fiche de cette machine, ou vide. */
		FString Name;
		double Mass = 0, Values[3] = {};
	};

	/** Nul en cas d'échec, expliqué dans OutError. */
	static TUniquePtr<FDroneSimWorkshop> Open(const FString& Player, const FString& Headless, const FString& Betaflight, const FString& ModelTuning, FString& OutError);
	~FDroneSimWorkshop();
	FDroneSimWorkshop(const FDroneSimWorkshop&) = delete;
	FDroneSimWorkshop& operator=(const FDroneSimWorkshop&) = delete;

	FView Read() const;
	/** À relire quand `Done` change. */
	TArray<FDrone> Drones() const;
	/** Ne changent plus après la première demande finie. */
	TArray<FPart> Parts(int32 Slot) const;
	/** INDEX_NONE : la pièce que le drone a déjà. */
	void Try(int32 Drone, const int32 (&Wanted)[Slots]);
	void Do(EAction Action);

private:
	explicit FDroneSimWorkshop(DsWorkshop* In) : Workshop(In) {}
	DsWorkshop* Workshop;
};
