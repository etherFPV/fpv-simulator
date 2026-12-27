// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

DECLARE_LOG_CATEGORY_EXTERN(LogEtape0, Log, All);

/** Même disposition que E0Stats, dans rust/src/lib.rs. */
struct FE0Stats
{
	uint32 State = 0; // 0 arrêté, 1 démarrage, 2 marche, 3 erreur
	uint32 Priority = 0; // 0 normale, 1 nice -11, 2 temps réel
	uint64 Steps = 0;
	uint64 Replies = 0;
	uint64 LateSteps = 0;
	double WakeP50Us = 0;
	double WakeP99Us = 0;
	double WakeMaxUs = 0;
	double MaxGapMs = 0;
};
static_assert(sizeof(FE0Stats) == 64 && offsetof(FE0Stats, Steps) == 8 && offsetof(FE0Stats, MaxGapMs) == 56);

/** Bibliothèque Rust, chargée au démarrage du module. */
class FEtape0Api
{
public:
	/** Nul si la bibliothèque est absente ou incomplète. */
	static const FEtape0Api* Get();

	bool Load(const FString& Path);
	void Unload();

	/** Lance l'essai avec les chemins des variables d'environnement. */
	bool StartFromEnvironment() const;
	FE0Stats GetStats() const;
	FString GetError() const;

	uint32 (*Version)() = nullptr;
	int32 (*Stop)() = nullptr;

private:
	int32 (*Start)(const char*, const char*, const char*) = nullptr;
	int32 (*Stats)(FE0Stats*) = nullptr;
	SIZE_T (*LastError)(char*, SIZE_T) = nullptr;
	void* Handle = nullptr;
};
