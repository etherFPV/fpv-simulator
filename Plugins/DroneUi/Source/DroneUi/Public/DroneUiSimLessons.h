// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLessons.h"
#include "DroneSimFlight.h"
#include "DroneUiLessons.h"

/** Les vraies leçons, vues par leurs écrans. Le vol lui-même passe par les menus : même pause, mêmes commandes, même arrêt. */
class DRONEUI_API FDroneUiSimLessons : public IDroneUiLessons
{
public:
	/** `InStart` lance un vol avec les réglages du pilote ; `Sim` vit aussi longtemps que la partie. */
	FDroneUiSimLessons(IDroneSimLessons& InSim, TSharedRef<IDroneUiBackend> InMenus, TFunction<void(const FDroneFlightChoice&)> InStart)
		: Sim(InSim), Menus(InMenus), StartFlight(MoveTemp(InStart)) {}

	virtual const TArray<FDroneUiLesson>* Lessons() override;
	virtual void Fly(const FDroneUiLesson& Lesson) override;
	virtual TOptional<FDroneUiTryEnd> LastTry() const override;
	virtual TOptional<FDroneUiFlightEvent> Poll() override { return Menus->Poll(); }
	virtual void SetPaused(bool bPaused) override { Menus->SetPaused(bPaused); }
	virtual void Respawn() override { Menus->Respawn(); }
	virtual void EndFlight() override { Menus->EndFlight(); }

private:
	IDroneSimLessons& Sim;
	TSharedRef<IDroneUiBackend> Menus;
	TFunction<void(const FDroneFlightChoice&)> StartFlight;
	TArray<FDroneUiLesson> Shown;
	/** Carte, drone et météo de chaque leçon. */
	TMap<FString, FDroneFlightChoice> Choices;
};
