// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLatency.h"
#include "DroneRenderTest.h"
#include "GameFramework/GameModeBase.h"
#include "GameFramework/HUD.h"
#include "GameFramework/Pawn.h"

#include "DronePawn.generated.h"

class UCameraComponent;
class UDroneSoundComponent;
class UDroneSimSubsystem;

/** Drone affiché : suit la simulation, sans physique Unreal. Porte la caméra FPV. */
UCLASS()
class ADronePawn : public APawn
{
	GENERATED_BODY()

public:
	ADronePawn();
	virtual void BeginPlay() override;
	virtual void Tick(float DeltaSeconds) override;

	/** Inclinaison de la caméra vers le haut, en degrés. */
	UPROPERTY(EditAnywhere, Category = "FPV", meta = (ClampMin = 0, ClampMax = 60))
	float CameraTilt = 25;

	/** Champ horizontal, en degrés. */
	UPROPERTY(EditAnywhere, Category = "FPV", meta = (ClampMin = 90, ClampMax = 130))
	float FieldOfView = 120;

private:
	void ReadKeyboard(UDroneSimSubsystem& Sim, float DeltaSeconds);
	void FlyDemo(UDroneSimSubsystem& Sim);

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY()
	TObjectPtr<UDroneSoundComponent> Sound;

	int32 Frames = 0;
	double Throttle = 0;
	bool bArmed = false;
	bool bDemo = false;
	double DemoTime = 0;
	bool bCaptured = false;
	double DemoEnd = 0;
	/** Présent avec l'option -DroneLatence. */
	TUniquePtr<FDroneLatency> Latency;
	/** Présent avec l'option -DroneRendu. */
	TUniquePtr<FDroneRenderTest> RenderTest;
};

/** Informations de vol dessinées sur l'image. */
UCLASS()
class ADroneOsd : public AHUD
{
	GENERATED_BODY()

public:
	virtual void DrawHUD() override;
};

/** Partie de vol sur le terrain de test, construite sans aucun fichier de carte. */
UCLASS()
class ADroneGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ADroneGameMode();
	virtual void StartPlay() override;
};
