// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DronePawn.h"

#include "Camera/CameraComponent.h"
#include "Camera/PlayerCameraManager.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneMap.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "DroneSound.h"
#include "Engine/Canvas.h"
#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

static UDroneSimSubsystem* GetSim(const AActor& Actor)
{
	const UGameInstance* Game = Actor.GetGameInstance();
	return Game ? Game->GetSubsystem<UDroneSimSubsystem>() : nullptr;
}

ADronePawn::ADronePawn()
{
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.TickGroup = TG_PrePhysics;
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Corps"));
	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("CameraFpv"));
	Camera->SetupAttachment(RootComponent);
	Camera->SetFieldOfView(120); // celui de la fiche au départ du vol
	Camera->bUsePawnControlRotation = false;
	Sound = CreateDefaultSubobject<UDroneSoundComponent>(TEXT("Son"));
	Sound->SetupAttachment(RootComponent);
	AutoPossessPlayer = EAutoReceiveInput::Player0;
}

void ADronePawn::BeginPlay()
{
	Super::BeginPlay();
	bDemo = FParse::Param(FCommandLine::Get(), TEXT("DroneDemo"));
	if (FParse::Param(FCommandLine::Get(), TEXT("DroneLatence")))
	{
		Latency = MakeUnique<FDroneLatency>();
	}
	if (FParse::Param(FCommandLine::Get(), TEXT("DroneRendu")))
	{
		RenderTest = MakeUnique<FDroneRenderTest>();
	}
}

/** Un plan proche par caméra : celui du moteur ne descend pas sous 1 cm. */
void ADronePawn::CalcCamera(float DeltaTime, FMinimalViewInfo& OutResult)
{
	Super::CalcCamera(DeltaTime, OutResult);
	OutResult.PerspectiveNearClipPlane = NearPlaneCm;
}

void ADronePawn::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (RenderTest)
	{
		const TActorIterator<ADroneGeneratedMap> Map(GetWorld());
		if (!Map || !Map->GetView())
		{
			UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_RENDU sans carte : %s"), Map ? *Map->GetError() : TEXT("option -DroneCarte absente"));
		}
		if (!Map || !Map->GetView() || RenderTest->Tick(*this, Map->GetSceneryBox()))
		{
			FPlatformMisc::RequestExit(false);
		}
		return;
	}
	UDroneSimSubsystem* Sim = GetSim(*this);
	if (!Sim)
	{
		return;
	}
	// Les collisions d'Unreal, qui servent à trouver le sol du départ, ne sont prêtes qu'après
	// quelques images.
	constexpr int32 StartFrame = 5;
	if (Frames <= StartFrame && ++Frames == StartFrame)
	{
		Sim->StartFlight();
		if (const DsVehicle& V = Sim->GetVehicle(); V.diameter_m > 0)
		{
			Camera->SetRelativeLocation(DroneSim::ToUnreal(V.camera_pos_m));
			Camera->SetRelativeRotation(FRotator(FMath::RadiansToDegrees(V.camera_tilt_rad), 0, 0));
			Camera->SetFieldOfView(FMath::RadiansToDegrees(V.camera_fov_rad));
		}
	}
	Sim->Update();
	if (Latency)
	{
		Latency->OnPose();
	}
	if (bDemo)
	{
		FlyDemo(*Sim);
	}
	else
	{
		ReadKeyboard(*Sim, DeltaSeconds);
	}
	if (Sim->IsFlying())
	{
		const DsSeatState& S = Sim->GetState();
		SetActorLocationAndRotation(DroneSim::ToUnreal(S.position_m), DroneSim::ToUnreal(S.attitude_wxyz));
		Sound->Follow(S, Sim->GetVehicle().hover_rad_s);
	}
}

static uint16 Stick(double Value)
{
	return static_cast<uint16>(FMath::RoundToInt(1500 + 500 * FMath::Clamp(Value, -1.0, 1.0)));
}

/** Aide au développement : mode Angle, gaz qui restent où on les laisse. */
void ADronePawn::ReadKeyboard(UDroneSimSubsystem& Sim, float DeltaSeconds)
{
	const APlayerController* Player = Cast<APlayerController>(GetController());
	if (!Player)
	{
		return;
	}
	if (Player->WasInputKeyJustPressed(EKeys::BackSpace))
	{
		Sim.ResetDrone();
		bArmed = false;
	}
	if (Player->WasInputKeyJustPressed(EKeys::P))
	{
		Sim.TogglePause();
	}
	if (Player->WasInputKeyJustPressed(EKeys::Enter))
	{
		bArmed = !bArmed;
		Throttle = 0;
	}
	auto Axis = [Player](const FKey& Plus, const FKey& Minus)
	{
		return double(Player->IsInputKeyDown(Plus)) - double(Player->IsInputKeyDown(Minus));
	};
	Throttle = bArmed ? FMath::Clamp(Throttle + 0.4 * DeltaSeconds * Axis(EKeys::PageUp, EKeys::PageDown), 0.0, 1.0) : 0.0;
	const uint16 Channels[16] = { Stick(0.5 * Axis(EKeys::Right, EKeys::Left)), Stick(0.5 * Axis(EKeys::Up, EKeys::Down)),
		Stick(2 * Throttle - 1), Stick(0.4 * Axis(EKeys::End, EKeys::Home)), uint16(bArmed ? 2000 : 1000), 2000,
		1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000 };
	Sim.SetKeyboard(Channels);
}

/** Vol sans pilote, pour les essais : décollage, premier portique, puis le mur du fond. */
void ADronePawn::FlyDemo(UDroneSimSubsystem& Sim)
{
	if (!Sim.IsFlying())
	{
		if (Sim.HasFailed() || GetWorld()->GetRealTimeSeconds() > 20)
		{
			UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_DEMO vol non lancé : %s"), *Sim.GetMessage());
			FPlatformMisc::RequestExit(false);
		}
		return;
	}
	const DsSeatState& S = Sim.GetState();
	const bool bReady = S.has_report && (S.armed || S.arming_blocks == 0) && S.phase == DS_PHASE_FLYING;
	if (bReady && DemoTime == 0)
	{
		DemoTime = S.time_s;
	}
	const double Elapsed = DemoTime > 0 ? S.time_s - DemoTime : 0;
	const bool bClimb = S.armed && Elapsed > 0.5;
	const double Climb = 1.5 * (Sim.GetFirstGateHeight() - S.position_m[2]) - S.velocity_mps[2];
	DemoTrim = bClimb ? FMath::Clamp(DemoTrim + 60 * GetWorld()->GetDeltaSeconds() * Climb, -100.0, 150.0) : 0;
	const uint16 Gas = bClimb ? uint16(FMath::Clamp(1270 + DemoTrim + 120 * Climb, 1050, 1600)) : 1000;
	const uint16 Channels[16] = { 1500, Stick(Elapsed > 4 && !Latency ? 0.35 : 0), Gas, 1500, uint16(DemoTime > 0 ? 2000 : 1000), 2000,
		1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000 };
	Sim.SetKeyboard(Channels);
	if (Latency)
	{
		if (Elapsed > 3 && Latency->Compare())
		{
			FPlatformMisc::RequestExit(false);
		}
		return;
	}
	// Une image, puis la fin de l'essai.
	FString Capture;
	if (!bCaptured && Elapsed > 3.5 && FParse::Value(FCommandLine::Get(), TEXT("DroneCapture="), Capture))
	{
		bCaptured = true;
		FScreenshotRequest::RequestScreenshot(Capture, true, false);
		// Vue vraiment utilisée pour l'image, pas les réglages demandés.
		const FMinimalViewInfo& View = GetWorld()->GetFirstPlayerController()->PlayerCameraManager->GetCameraCacheView();
		const FVector At = GetActorTransform().InverseTransformPosition(View.Location);
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CAMERA proche_cm=%.2f champ=%.1f x_cm=%.1f z_cm=%.1f"), View.GetFinalPerspectiveNearClipPlane(), View.FOV, At.X, At.Z);
	}
	if (Sim.GetGates() > 0 && Sim.GetImpacts() > 0 && DemoEnd == 0)
	{
		// Option de mise au point : secondes de vol après le premier choc.
		double After = 1;
		FParse::Value(FCommandLine::Get(), TEXT("DroneApresChoc="), After);
		DemoEnd = Elapsed + After;
	}
	if (Elapsed > (DemoEnd > 0 ? DemoEnd : 25))
	{
		FPlatformMisc::RequestExit(false);
	}
	static double NextLine = 0;
	if (S.time_s > NextLine)
	{
		NextLine = S.time_s + 1;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DEMO t=%.1f x=%.2f y=%.2f z=%.2f arme=%u haut_z=%.2f gaz=%u rad_s=%.0f/%.0f/%.0f/%.0f A=%.0f"), Elapsed, S.position_m[0], S.position_m[1], S.position_m[2], S.armed,
			GetActorUpVector().Z, Gas, S.rotor_rad_s[0], S.rotor_rad_s[1], S.rotor_rad_s[2], S.rotor_rad_s[3], S.current_a);
	}
}

void ADroneOsd::DrawHUD()
{
	Super::DrawHUD();
	const UDroneSimSubsystem* Sim = GetSim(*this);
	if (!Sim || !Canvas)
	{
		return;
	}
	const float Scale = FMath::Max(1.5f, Canvas->ClipY / 480);
	UFont* Font = GEngine->GetMediumFont();
	auto Write = [&](const FString& Text, float X, float Y, const FColor& Color = FColor::White)
	{
		float Width = 0, Height = 0;
		GetTextSize(Text, Width, Height, Font, Scale);
		const float Left = X * Canvas->ClipX - X * Width;
		DrawText(Text, FLinearColor::Black, Left + Scale, Y * Canvas->ClipY + Scale, Font, Scale);
		DrawText(Text, Color, Left, Y * Canvas->ClipY, Font, Scale);
	};
	const FString Message = Sim->GetMessage();
	if (!Message.IsEmpty())
	{
		Write(Message, 0.5f, 0.25f, FColor::Yellow);
	}
	if (!Sim->IsFlying())
	{
		return;
	}
	const DsSeatState& S = Sim->GetState();
	static const TCHAR* Alerts[] = { TEXT(""), TEXT("BATTERIE FAIBLE"), TEXT("POSEZ-VOUS"), TEXT("BATTERIE VIDE") };
	const double Speed = 3.6 * FMath::Sqrt(FMath::Square(S.velocity_mps[0]) + FMath::Square(S.velocity_mps[1]) + FMath::Square(S.velocity_mps[2]));
	Write(FString::Printf(TEXT("%.1f V   %.0f A   %.0f mAh"), S.battery_v, S.current_a, S.used_mah), 0.05f, 0.90f);
	Write(FString::Printf(TEXT("%.0f km/h   %.1f m"), Speed, S.position_m[2]), 0.95f, 0.90f);
	Write(FString::Printf(TEXT("%02d:%02d"), int32(S.time_s) / 60, int32(S.time_s) % 60), 0.95f, 0.05f);
	Write(FString::Printf(TEXT("Portiques %d"), Sim->GetGates()), 0.05f, 0.05f);
	Write(Sim->GetMapNotice(), 0.5f, 0.05f);
	if (!S.running)
	{
		return;
	}
	const TCHAR* Status = S.phase == DS_PHASE_PAUSED ? TEXT("PAUSE")
		: S.phase == DS_PHASE_FROZEN ? TEXT("BETAFLIGHT NE RÉPOND PLUS")
		: !S.has_report ? TEXT("DÉMARRAGE")
		: S.armed ? TEXT("")
		: S.arming_blocks ? TEXT("PAS PRÊT") : TEXT("PRÊT À ARMER");
	Write(Status, 0.5f, 0.75f);
	if (S.has_report)
	{
		Write(FString::Printf(TEXT("%s   %s"), S.armed ? TEXT("ARMÉ") : TEXT("DÉSARMÉ"), S.angle_mode ? TEXT("ANGLE") : TEXT("ACRO")), 0.5f, 0.90f);
		if (!S.armed && S.arming_blocks)
		{
			char Why[512] = {};
			DroneSim::Api()->arming_reasons(S.arming_blocks, Why, sizeof(Why));
			Write(UTF8_TO_TCHAR(Why), 0.5f, 0.81f);
		}
	}
	Write(Alerts[FMath::Min(S.battery_alert, 3u)], 0.5f, 0.60f, FColor::Red);
}

ADroneGameMode::ADroneGameMode()
{
	DefaultPawnClass = ADronePawn::StaticClass();
	HUDClass = ADroneOsd::StaticClass();
}

void ADroneGameMode::StartPlay()
{
	UWorld* World = GetWorld();
	auto* Sun = World->SpawnActor<ADirectionalLight>();
	Sun->SetMobility(EComponentMobility::Movable);
	// L'angle donné à la création s'ajoute à celui de l'objet : on le remplace. Le soleil éclaire l'ouest et le nord.
	Sun->SetActorRotation(FRotator(-38, 30, 0));
	Cast<UDirectionalLightComponent>(Sun->GetLightComponent())->SetAtmosphereSunLight(true);
	World->SpawnActor<ASkyAtmosphere>();
	auto* Sky = World->SpawnActor<ASkyLight>();
	Sky->GetLightComponent()->SetMobility(EComponentMobility::Movable);
	Sky->GetLightComponent()->SetRealTimeCapture(true);
	// Lumière renvoyée par le sol : sans elle, les plafonds sont noirs.
	Sky->GetLightComponent()->SetLowerHemisphereColor(FLinearColor(0.16f, 0.155f, 0.14f));
	FString Folder;
	if (FParse::Value(FCommandLine::Get(), TEXT("DroneCarte="), Folder, /*bShouldStopOnSeparator=*/false))
	{
		World->SpawnActor<ADroneGeneratedMap>()->Load(Folder);
	}
	else
	{
		DroneSim::BuildTestField(*World);
	}
	// Choix mesurés : TAA, sans nuages volumétriques, sans flou de mouvement (une caméra FPV en a peu), et aucune image préparée d'avance (17 ms gagnées).
	for (const auto& [Name, Value] : { TPair<const TCHAR*, int32>(TEXT("r.AntiAliasingMethod"), 2), TPair<const TCHAR*, int32>(TEXT("r.VolumetricCloud"), 0), TPair<const TCHAR*, int32>(TEXT("r.MotionBlurQuality"), 0), TPair<const TCHAR*, int32>(TEXT("r.OneFrameThreadLag"), 0) })
	{
		if (IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name))
		{
			Variable->Set(Value, ECVF_SetByGameSetting);
		}
	}
	Super::StartPlay();
}
