// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Math/Box.h"

class AActor;
class ADroneGhost;
class ADroneRivals;
class UCameraComponent;

/** Vol de caméra sans drone : 10 s de mise en route, puis 60 s mesurées. Option -DroneRendu. */
class FDroneRenderTest
{
public:
	FDroneRenderTest();
	~FDroneRenderTest();
	/** Place la caméra et retient la durée de l'image. Vrai quand la mesure est finie et écrite. */
	/** `Route` : points d'un parcours d'intérieur, en mètres, suivis en boucle ; vide dehors. */
	bool Tick(AActor& Eye, const UCameraComponent& Camera, const FBox& Scenery, const TArray<FVector>& Route);

private:
	/** Option -DroneVues=x_y_z_cap_tangage/… : une photo par vue, en mètres et degrés, repère de la carte ; et les premières images du jeu. Vrai à la fin. */
	bool TakeViews(AActor& Eye, const FString& Views);
	int32 Image = 0;

	/** Option -DroneFantomes=nuit, jour ou adversaires : trois fantômes, ou les trois adversaires d'une course, devant la caméra, à 5, 20 et 60 m. */
	void ShowGhosts(AActor& Eye, const UCameraComponent& Camera);

	TArray<TWeakObjectPtr<ADroneGhost>> Ghosts;
	TWeakObjectPtr<ADroneRivals> Rivals;
	/** Temps passé à les préparer, en µs par image ; le reste se voit dans la durée de l'image. */
	TArray<double> GhostTimes;
	double Start = 0;
	double Last = 0;
	bool bCaptured[2] = {};
	TArray<double> Frames;
	TArray<double> Gpu;

	/** Une image de plus de 20 ms, et ce qui l'a retenue : temps des fils d'Unreal et ramasse-miettes, en ms. */
	struct FLong
	{
		double At, Ms, Game, GameWait, Render, Rhi, Swap, Garbage;
		/** Temps où un fil prêt attendait un cœur libre, pris par un autre programme ou un autre fil. */
		double Queue[3];
	};
	/** Attente d'un cœur depuis l'appel d'avant, en ms : fil du jeu, fils d'affichage, somme des autres. Linux seulement. */
	void ReadQueues(double (&Out)[3]);
	struct FThread
	{
		int File, Kind;
		uint64 Waited;
	};
	TArray<FThread> Threads;
	TArray<FLong> Long;
	double GarbageStart = 0, GarbageMs = 0;
	FDelegateHandle GarbageBefore, GarbageAfter;
};
