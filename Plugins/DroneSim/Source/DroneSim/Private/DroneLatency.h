// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

#include <atomic>

/**
 * Mesure le temps entre la lecture de la pose du drone et la remise de l'image à l'écran.
 * Le balayage de l'écran et la file d'attente du pilote graphique ne sont pas vus d'ici.
 */
class FDroneLatency
{
public:
	~FDroneLatency();
	/** Une fois par image, juste après la lecture de la pose. */
	void OnPose();
	/** Vol stationnaire : essaie chaque réglage quelques secondes et écrit une ligne pour chacun. Vrai à la fin. */
	bool Compare();

private:
	void Report(const FString& Name);

	/** Heures de lecture, par numéro d'image. Écrites par le jeu, lues par le rendu. */
	struct FShared
	{
		std::atomic<double> PoseAt[64] = {};
		FCriticalSection Lock;
		TArray<double> Delays;
	};
	TSharedPtr<FShared, ESPMode::ThreadSafe> Shared;
	FDelegateHandle Handle;
	int32 Step = -1;
	double StepEnd = 0;
	double StepStart = 0;
	uint64 FirstFrame = 0;
	double GpuSeconds = 0;
};
