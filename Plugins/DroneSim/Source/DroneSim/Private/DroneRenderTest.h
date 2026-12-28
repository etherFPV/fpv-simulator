// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Math/Box.h"

class AActor;
class ADroneGhost;
class UCameraComponent;

/** Vol de caméra sans drone : 10 s de mise en route, puis 60 s mesurées. Option -DroneRendu. */
class FDroneRenderTest
{
public:
	/** Place la caméra et retient la durée de l'image. Vrai quand la mesure est finie et écrite. */
	/** `Route` : points d'un parcours d'intérieur, en mètres, suivis en boucle ; vide dehors. */
	bool Tick(AActor& Eye, const UCameraComponent& Camera, const FBox& Scenery, const TArray<FVector>& Route);

private:
	/** Option -DroneFantomes=nuit ou jour : trois fantômes devant la caméra, à 5, 20 et 60 m. */
	void ShowGhosts(AActor& Eye, const UCameraComponent& Camera);

	TArray<TWeakObjectPtr<ADroneGhost>> Ghosts;
	/** Temps passé à les préparer, en µs par image ; le reste se voit dans la durée de l'image. */
	TArray<double> GhostTimes;
	double Start = 0;
	double Last = 0;
	bool bCaptured[2] = {};
	TArray<double> Frames;
	TArray<double> Gpu;
};
