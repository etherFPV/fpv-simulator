// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/Ticker.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "Etape0Subsystem.generated.h"

/** Lance l'essai avec la partie, affiche ses mesures chaque seconde et l'arrête avec elle. */
UCLASS()
class UEtape0Subsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	virtual void Initialize(FSubsystemCollectionBase& Collection) override;
	virtual void Deinitialize() override;

private:
	bool Report(float DeltaSeconds);

	FTSTicker::FDelegateHandle Ticker;
	uint64 LastFrame = 0;
	double LastTime = 0;
	bool bErrorShown = false;
};
