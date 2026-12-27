// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLatency.h"
#include "DroneRenderTest.h"
#include "DroneSimLibrary.h"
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
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;
	virtual void Tick(float DeltaSeconds) override;

	/** Au départ, désarmé au clavier. */
	void Respawn(UDroneSimSubsystem& Sim);

	virtual void CalcCamera(float DeltaTime, FMinimalViewInfo& OutResult) override;

	/** Rien n'est dessiné plus près. Assez petit pour ne jamais voir derrière un mur touché. */
	static constexpr float NearPlaneCm = 0.5f;

private:
	void ReadKeyboard(UDroneSimSubsystem& Sim, float DeltaSeconds);
	void FlyDemo(UDroneSimSubsystem& Sim);
	/** Manches vers le prochain point du parcours, dans une maison ou contre le vent. */
	void FollowRoute(const DsSeatState& State, double& Roll, double& Pitch, double& Height);

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY()
	TObjectPtr<UDroneSoundComponent> Sound;

	int32 Frames = 0;
	double Throttle = 0;
	bool bArmed = false;
	bool bDemo = false;
	double DemoTime = 0;
	/** Gaz ajoutés peu à peu pour tenir l'altitude avec n'importe quel drone. */
	double DemoTrim = 0;
	/** Points à suivre dans une maison ou contre le vent ; vide sinon. */
	TArray<FVector> Route;
	double RouteSpeed = 1.2;
	/** Manches ajoutés peu à peu contre le vent, ENU. */
	FVector AgainstWind = FVector::ZeroVector;
	int32 NextPoint = 0;
	bool bRouteDone = false;
	int32 Photos = 0;
	bool bCaptured = false;
	double DemoEnd = 0;
	/** Altitude du départ, chocs déjà vus, et premier choc en vol : contre le décor, pas une chute au sol. */
	double DemoGround = 0;
	int32 SeenImpacts = 0;
	bool bWallHit = false;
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

/** Partie de vol : carte choisie, terrain de test, ou rien derrière les menus. */
UCLASS()
class ADroneGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ADroneGameMode();
	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
	virtual void StartPlay() override;
};
