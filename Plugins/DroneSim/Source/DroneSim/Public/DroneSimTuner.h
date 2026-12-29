// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Async/Future.h"
#include "Containers/StaticArray.h"
#include "CoreMinimal.h"

struct DsCatalog;
struct DsTuner;

/** Réglages Betaflight d'un drone, hors d'un vol. Betaflight, programme séparé, tourne le temps de chaque demande : détruire cet objet avant un vol. Aucun appel n'attend. */
class DRONESIM_API FDroneSimTuner
{
public:
	/** Les nombres de `DsTuning`, dans leur ordre. */
	using FNumbers = TStaticArray<int32, 20>;
	/** Mêmes valeurs que `DS_TUNER_*`. */
	enum class EAction : uint8 { Read, Reset, Restore, Repair };
	struct FVersion
	{
		int32 Number = 0, Reason = 0;
		/** 0 : inconnue. */
		int64 Unix = 0;
	};
	struct FView
	{
		/** `bFailed` : rien ne s'ouvre, la raison est au journal. */
		bool bBusy = false, bHasTuning = false, bFailed = false;
		FNumbers Now{ InPlace, 0 };
		/** `DS_TUNING_*` : 0 si tout va bien. */
		int32 Problem = 0, Value = 0, Min = 0, Max = 0;
		/** Nom d'un réglage dans Betaflight, ou vide. */
		FString Name;
		/** Changements réussis depuis l'ouverture. */
		int32 Done = 0;
		TArray<FVersion> Versions;
		/** Le système refuse d'isoler Betaflight : tout le réseau local peut le joindre pendant une demande. */
		bool bOpenNetwork = false;
	};

	/** S'ouvre dans un autre fil, après Before. À la destruction, OnClose reçoit la fin de l'arrêt de Betaflight. */
	static TUniquePtr<FDroneSimTuner> Open(const DsCatalog* Catalog, const FString& Drone, const FString& World, const FString& Betaflight, const FString& Workdir, const TSharedFuture<void>& Before, TFunction<void(const TSharedFuture<void>&)> OnClose);
	const TSharedFuture<DsTuner*>& GetOpening() const { return Opening; }
	~FDroneSimTuner();
	FDroneSimTuner(const FDroneSimTuner&) = delete;
	FDroneSimTuner& operator=(const FDroneSimTuner&) = delete;

	FView Read() const;
	void Apply(const FNumbers& Wanted);
	void Do(EAction Action, int32 Value = 0);

	/** `Preset` : 0 doux, 1 normal, 2 vif. Ne change que le type et les axes. */
	static FNumbers Preset(int32 Type, int32 Preset, const FNumbers& From);
	/** Vitesse demandée manche à fond, °/s, limite comprise. `Axis` : roulis, tangage, lacet. */
	static double FullStick(const FNumbers& Tuning, int32 Axis);
	static void Bounds(int32 Type, FNumbers& OutLow, FNumbers& OutHigh);

private:
	FDroneSimTuner() = default;
	/** Nul tant que rien n'est ouvert, ou après un échec. */
	DsTuner* Tuner() const { return Opening.IsReady() ? Opening.Get() : nullptr; }
	TSharedFuture<DsTuner*> Opening;
	TFunction<void(const TSharedFuture<void>&)> OnClose;
};
