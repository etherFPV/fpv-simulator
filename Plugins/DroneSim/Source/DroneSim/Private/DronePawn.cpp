// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DronePawn.h"

#include "Camera/CameraComponent.h"
#include "Camera/PlayerCameraManager.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneFall.h"
#include "DroneGeneratedMap.h"
#include "DroneGhost.h"
#include "DroneLessonFlight.h"
#include "DroneLook.h"
#include "DroneMap.h"
#include "DroneNight.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "DroneSimTexts.h"
#include "DroneSound.h"
#include "DroneTestOptions.h"
#include "DroneWeather.h"
#include "DroneWorld.h"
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
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

static TAutoConsoleVariable<bool> CVarHorizon(TEXT("DroneSim.Horizon"), false, TEXT("Prolonge le sol jusqu'à l'horizon. Lu au début du vol. Coupé tant que son coût dépasse 0,3 ms."));

/** Bornes d'exposition dans une maison : pièce sombre, puis pièce bien éclairée. */
static constexpr float IndoorExposure[2] = { 2, 8 };
/** Sous les arbres, l'exposition automatique éclaircit jusqu'à délaver l'image. Réglé à l'œil, supposé. */
static constexpr float ForestExposure = -0.6f;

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
	bDemo = DRONE_TEST_FLAG("DroneDemo");
	if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map && Map->IsForest())
	{
		Camera->PostProcessSettings.bOverride_AutoExposureBias = true;
		Camera->PostProcessSettings.AutoExposureBias = ForestExposure;
	}
	if (const TActorIterator<ADroneGeneratedMap> Map(GetWorld()); Map && Map->IsIndoors())
	{
		Route = Map->GetRoute();
		// Une caméra d'intérieur ne s'adapte pas au noir complet : une pièce sans lampe reste noire.
		Camera->PostProcessSettings.bOverride_AutoExposureMinBrightness = true;
		Camera->PostProcessSettings.AutoExposureMinBrightness = IndoorExposure[0];
		Camera->PostProcessSettings.bOverride_AutoExposureMaxBrightness = true;
		Camera->PostProcessSettings.AutoExposureMaxBrightness = IndoorExposure[1];
		Camera->PostProcessSettings.bOverride_AutoExposureBias = true;
		Camera->PostProcessSettings.AutoExposureBias = -0.5f;
	}
	else if (const UDroneSimSubsystem* Sim = GetSim(*this); bDemo && Map && Sim && !Sim->GetWeatherChoice().IsEmpty())
	{
		// Tout droit, le vent sortirait le drone du portique.
		Route = Map->GetRoute();
		RouteSpeed = 3;
		// Plus lent que le record, le fantôme passe devant et se voit.
		DRONE_TEST_VALUE("DroneVitesse=", RouteSpeed);
		DRONE_TEST_VALUE("DroneTours=", LapsDemo);
		if (const DsPackageView* View = Map->GetView(); LapsDemo > 0 && View)
		{
			// La route s'arrête au dernier passage : la prolonger jusqu'à repasser la ligne.
			const uint32 Passes = View->map.pass_count, More = (LapsDemo - 1) * Passes + View->map.finish + 1;
			for (uint32 i = 0; Passes && i < More; ++i)
			{
				Route.Add(FVector(Route[1 + i % Passes]));
			}
		}
	}
	if (DRONE_TEST_FLAG("DroneLatence"))
	{
		Latency = MakeUnique<FDroneLatency>();
	}
	if (DRONE_TEST_FLAG("DroneRendu"))
	{
		RenderTest = MakeUnique<FDroneRenderTest>();
	}
}

/** Changer de niveau arrête le vol : le suivant repart de zéro. */
void ADronePawn::EndPlay(const EEndPlayReason::Type Reason)
{
	if (UDroneSimSubsystem* Sim = GetSim(*this))
	{
		Sim->StopFlight();
	}
	Super::EndPlay(Reason);
}

void ADronePawn::Respawn(UDroneSimSubsystem& Sim)
{
	Sim.ResetDrone();
	bArmed = false;
	Throttle = 0;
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
		if (!Map || !Map->GetView() || RenderTest->Tick(*this, *Camera, Map->GetSceneryBox(), Route))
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
		if (Sim->IsMenu())
		{
			Sim->StartChosen();
		}
		else
		{
			FString Drone = DroneSim::DefaultDrone;
			FParse::Value(FCommandLine::Get(), TEXT("DroneModele="), Drone, /*bShouldStopOnSeparator=*/false);
			Sim->StartFlight(Drone);
		}
		if (const DsVehicle& V = Sim->GetVehicle(); V.diameter_m > 0)
		{
			Camera->SetRelativeLocation(DroneSim::ToUnreal(V.camera_pos_m));
			const FDronePilotOptions& Pilot = Sim->GetOptions();
			Camera->SetRelativeRotation(FRotator(Pilot.CameraTilt.Get(FMath::RadiansToDegrees(V.camera_tilt_rad)), 0, 0));
			Camera->SetFieldOfView(Pilot.FieldOfView.Get(FMath::RadiansToDegrees(V.camera_fov_rad)));
			const FDroneContent* Other = Sim->FindOtherWorld();
			const float Carried = Other ? DroneSim::SoundLevel(Other->World.Density, Other->World.SoundSpeed) : 1;
			Sound->SetVolumes(Carried * Pilot.MotorVolume, Carried * Pilot.WindVolume);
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
		Sound->Follow(S, Sim->GetVehicle().hover_rad_s, Sim->GetAirSpeed());
		ShowGhost(*Sim);
		if (Sim->IsLesson())
		{
			if (!LessonZone)
			{
				LessonZone = GetWorld()->SpawnActor<ADroneLessonZone>();
			}
			LessonZone->Follow(Sim->GetLesson(), Camera->GetComponentLocation(), DroneSim::CmPerPixel(*Camera));
		}
		if (Sim->GetDuel())
		{
			// Le viseur est l'axe de la caméra : inclinaison et champ imposés, mêmes valeurs que l'arbitre.
			const DsVehicle& V = Sim->GetVehicle();
			Camera->SetRelativeRotation(FRotator(FMath::RadiansToDegrees(V.camera_tilt_rad), 0, 0));
			Camera->SetFieldOfView(FMath::RadiansToDegrees(V.camera_fov_rad));
		}
		ShowRivals(*Sim, Camera->GetComponentLocation(), DroneSim::CmPerPixel(*Camera));
	}
}

void ADronePawn::ShowGhost(UDroneSimSubsystem& Sim)
{
	const DsGameState* Game = Sim.GetGame();
	if (!Game || !Sim.GetGhost() || (!Ghost && !Game->has_ghost))
	{
		return;
	}
	if (!Ghost)
	{
		Ghost = GetWorld()->SpawnActor<ADroneGhost>();
	}
	Ghost->Follow(*Game, 100 * Sim.GetVehicle().diameter_m, *Sim.GetGhost(), Camera->GetComponentLocation(), DroneSim::CmPerPixel(*Camera));
	if (Game->has_ghost && Game->has_delta && Game->next_gate != GhostGate)
	{
		// À chaque portique : la distance entre les deux drones montrés, et l'écart de temps du simulateur. L'essai les compare.
		GhostGate = Game->next_gate;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_FANTOME suivant=%u ecart_cm=%.0f delta_ms=%lld"), GhostGate, FVector::Dist(GetActorLocation(), Ghost->GetActorLocation()), Game->delta_ns / 1000000);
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
		Respawn(Sim);
	}
	// Après une chute : T, le pilote va retourner son drone ; R, il change les hélices et remet la batterie.
	if (Player->WasInputKeyJustPressed(EKeys::T))
	{
		static_cast<IDroneSimFlight&>(Sim).TurnDroneOver();
	}
	if (Player->WasInputKeyJustPressed(EKeys::R))
	{
		static_cast<IDroneSimFlight&>(Sim).RepairOnSite();
	}
	// Avec les menus, P ouvre celui de la pause, comme Échap.
	if (!Sim.IsMenu() && Player->WasInputKeyJustPressed(EKeys::P))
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

void ADronePawn::FollowRoute(const DsSeatState& S, double& Roll, double& Pitch, double& Height)
{
	/** Chaque passage est traversé de cette longueur, à plat : la table fait 56 cm de profondeur. */
	constexpr double Beyond = 0.6;
	const FVector At(S.position_m[0], S.position_m[1], S.position_m[2]), Speed(S.velocity_mps[0], S.velocity_mps[1], S.velocity_mps[2]);
	// D'abord monter à la hauteur du premier portique, au-dessus du départ.
	FVector Wanted = (Route[0] - At) * 1.5;
	Height = Route[1].Z;
	if (NextPoint > 0)
	{
		const FVector Back = Route[NextPoint - 1], Goal = Route[NextPoint];
		const double Length = FMath::Max(0.1, FVector::DistXY(Goal, Back));
		const FVector Along = (Goal - Back).GetSafeNormal2D();
		const double Done = (At - Back).Dot(Along);
		const FVector Aside = Back + Along * Done - At;
		Wanted = Along * RouteSpeed + Aside * 1.5;
		Height = NextPoint == 1 ? Goal.Z : FMath::Lerp(Back.Z, Goal.Z, FMath::Clamp((Done - Beyond) / FMath::Max(0.1, Length - 2 * Beyond), 0.0, 1.0));
		if (Done > Length + Beyond)
		{
			bRouteDone |= NextPoint + 1 == Route.Num();
			NextPoint = FMath::Min(NextPoint + 1, Route.Num() - 1);
		}
	}
	else if (FMath::Abs(Height - At.Z) < 0.12)
	{
		++NextPoint;
	}
	const FVector Ahead = FVector(GetActorForwardVector().X, -GetActorForwardVector().Y, 0).GetSafeNormal(), Left(-Ahead.Y, Ahead.X, 0);
	const bool bWindy = RouteSpeed > 2;
	if (bWindy && NextPoint > 0)
	{
		AgainstWind = (AgainstWind + 0.4 * GetWorld()->GetDeltaSeconds() * (Wanted - Speed) * FVector(1, 1, 0)).GetClampedToMaxSize(0.4);
	}
	const double Most = bWindy ? 0.6 : 0.4;
	auto Lean = [&](const FVector& Axis) { return FMath::Clamp((0.5 * (Wanted - Speed) + AgainstWind).Dot(Axis), -Most, Most); };
	Pitch = Lean(Ahead);
	Roll = -Lean(Left);
}

bool ADronePawn::PlayRecover(UDroneSimSubsystem& Sim)
{
	const double Now = FPlatformTime::Seconds();
	const DsSeatState& S = Sim.GetState();
	IDroneSimFlight& Flight = Sim;
	FString Capture;
	DRONE_TEST_VALUE("DroneCapture=", Capture);
	auto Tell = [&](const TCHAR* Step)
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_REPRISE etape=%s z=%.2f haut_z=%.2f arme=%u retourner=%d reparer=%d reapparitions=%d etat=%s"), Step, S.position_m[2], GetActorUpVector().Z, S.armed,
			Flight.CanTurnDroneOver(), Flight.CanRepairOnSite(), Sim.GetRespawns(), *Sim.GetDamageText());
		if (!Capture.IsEmpty())
		{
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), *FString::Printf(TEXT("-%s.png"), Step)), true, false);
		}
	};
	const double Speed = FVector(S.velocity_mps[0], S.velocity_mps[1], S.velocity_mps[2]).Size();
	if (Recover == ERecover::Fly && bWallHit && S.position_m[2] < DemoGround + 0.3 && Speed < 0.05)
	{
		// Le pilote voit son drone au sol : il désarme.
		Recover = ERecover::Down;
		RecoverTime = Now;
	}
	else if (Recover == ERecover::Down && Now - RecoverTime > 2)
	{
		// Ce que font les deux lignes du menu de pause.
		Tell(TEXT("tombe"));
		Flight.TurnDroneOver();
		Flight.RepairOnSite();
		Recover = ERecover::Asked;
		RecoverTime = Now;
	}
	else if (Recover == ERecover::Asked && Now - RecoverTime > 3)
	{
		Tell(TEXT("repare"));
		Recover = ERecover::Up;
		RecoverTime = Now;
	}
	else if (Recover == ERecover::Up && Now - RecoverTime > 5)
	{
		Tell(TEXT("reparti"));
		Recover = ERecover::Flown;
		FPlatformMisc::RequestExit(false);
	}
	return Recover == ERecover::Fly || Recover == ERecover::Up || Recover == ERecover::Flown;
}

bool ADronePawn::PlayRestart(UDroneSimSubsystem& Sim)
{
	const double Now = FPlatformTime::Seconds();
	const DsSeatState& S = Sim.GetState();
	if (Restart == ERestart::Fly && bWallHit)
	{
		Restart = ERestart::Down;
		RestartTime = Now;
		RestartsBefore = Sim.GetRespawns();
	}
	else if (Restart == ERestart::Down && !bAskedBack && Sim.GetRespawns() == RestartsBefore && Now - RestartTime > 3)
	{
		// Dégâts actifs : l'interrupteur baissé ne ramène plus le drone, il reste où il est tombé.
		// Revenir au départ est le choix du pilote : le bouton « Réapparaître ».
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_SUR_PLACE secondes=%.1f reapparitions=%d z=%.2f"), Now - RestartTime, Sim.GetRespawns() - RestartsBefore, S.position_m[2]);
		bAskedBack = true;
		RestartTime = Now;
		Sim.Respawn();
	}
	else if (Restart == ERestart::Down && Sim.GetRespawns() > RestartsBefore && Sim.GetGame() && Sim.GetGame()->ready)
	{
		if (FString Capture; ReadyTime == 0 && DRONE_TEST_VALUE("DroneCapture=", Capture))
		{
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), TEXT("-pret.png")), true, false);
		}
		ReadyTime = ReadyTime > 0 ? ReadyTime : Now;
		// Le temps de réaction d'un doigt, et d'une image.
		if (Now - ReadyTime > 0.2)
		{
			Restart = ERestart::Up;
		}
	}
	else if (Restart == ERestart::Up && S.armed)
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_RECOMMENCER secondes=%.2f pret=%.2f x=%.2f y=%.2f z=%.2f"), Now - RestartTime, ReadyTime - RestartTime, S.position_m[0], S.position_m[1], S.position_m[2]);
		if (bButton)
		{
			FPlatformMisc::RequestExit(false);
			return true;
		}
		// Ce qu'appelle le bouton du menu de pause.
		bButton = true;
		Restart = ERestart::Held;
		RestartTime = Now;
		RestartsBefore = Sim.GetRespawns();
		Sim.Respawn();
	}
	else if (Restart == ERestart::Held)
	{
		const bool bBack = Sim.GetRespawns() > RestartsBefore;
		// Betaflight met quelques images à désarmer ; ensuite, plus rien ne doit changer.
		bDisarmed |= bBack && !S.armed;
		bArmedAlone |= bDisarmed && (S.armed || !Sim.GetGame() || Sim.GetGame()->ready);
		if (Now - RestartTime > 4)
		{
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_BOUTON revenu=%d arme_seul=%d"), bBack, bArmedAlone || !bDisarmed);
			Restart = ERestart::Down;
			RestartTime = Now;
			RestartsBefore = Sim.GetRespawns() - 1;
			ReadyTime = 0;
		}
	}
	return Restart != ERestart::Down;
}

/** Vol sans pilote, pour les essais : décollage, premier portique, puis le mur du fond. */
void ADronePawn::FlyDemo(UDroneSimSubsystem& Sim)
{
	// Tout échec, avant ou pendant le vol, ferme le jeu : un vol d'essai ne reste jamais ouvert.
	const double Real = GetWorld()->GetRealTimeSeconds();
	if (Sim.HasFailed() || (!Sim.IsFlying() && Real > 20))
	{
		UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_DEMO %s : %s"), Sim.IsFlying() ? TEXT("vol arrêté") : TEXT("vol non lancé"), Sim.HasFailed() ? *Sim.GetFailure() : *Sim.GetMessage());
		FPlatformMisc::RequestExit(false);
		return;
	}
	// Durée maximale, en temps réel : chargement compris, un vol d'essai dure moins d'une minute.
	if (Real > 180)
	{
		UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_DEMO vol trop long : %.0f s, arrêté"), Real);
		FPlatformMisc::RequestExit(false);
		return;
	}
	if (!Sim.IsFlying())
	{
		return;
	}
	if (const DsDuel* Duel = Sim.GetDuel())
	{
		PlayDuel(Sim, *Duel);
		return;
	}
	const DsSeatState& S = Sim.GetState();
	// Contre l'ordinateur, armer avant le signal est un faux départ ; et le classement n'est définitif qu'à la fin de la course.
	const DsRace* Race = Sim.GetRace();
	const bool bReady = S.has_report && (S.armed || S.arming_blocks == 0) && S.phase == DS_PHASE_FLYING && (!Race || Race->phase >= DS_RACE_RUNNING);
	if (bReady && DemoTime == 0)
	{
		DemoGround = S.position_m[2];
		DemoTime = S.time_s;
		// Avant d'armer : le vent annoncé, la manche à air et les drapeaux.
		if (FString Before; !Sim.GetWeatherText().IsEmpty() && DRONE_TEST_VALUE("DroneCapture=", Before))
		{
			FScreenshotRequest::RequestScreenshot(Before.Replace(TEXT(".png"), TEXT("-0.png")), true, false);
		}
	}
	const double Elapsed = DemoTime > 0 ? S.time_s - DemoTime : 0;
	const bool bClimb = S.armed && Elapsed > 0.5;
	// Option d'essai : manche de tangage, pour arriver plus vite sur le mur.
	double Forward = 0.35;
	DRONE_TEST_VALUE("DroneDemoTangage=", Forward);
	double Roll = 0, Pitch = Elapsed > 4 && !Latency ? Forward : 0, Height = Sim.GetFirstGateHeight();
	const bool bLesson = Sim.IsLesson();
	const double Shake = bLesson ? PlayLesson(Sim) : 0;
	if (Route.Num() > 1)
	{
		FollowRoute(S, Roll, Pitch, Height);
	}
	const double Climb = 1.5 * (Height - S.position_m[2]) - S.velocity_mps[2];
	DemoTrim = bClimb ? FMath::Clamp(DemoTrim + 60 * GetWorld()->GetDeltaSeconds() * Climb, -100.0, 150.0) : 0;
	const uint16 Gas = bClimb ? uint16(FMath::Clamp(1270 + DemoTrim + 120 * Climb + Shake, 1050, 1600)) : 1000;
	static const bool bRestart = DRONE_TEST_FLAG("DroneRecommencer");
	const bool bLowered = bLesson && (LessonDemo == ELessonDemo::Back || LessonDemo == ELessonDemo::Advice);
	static const bool bRecover = DRONE_TEST_FLAG("DroneReprise");
	const bool bSwitch = DemoTime > 0 && !bLowered && (!bRestart || PlayRestart(Sim)) && (!bRecover || PlayRecover(Sim));
	if (Recover != ERecover::Fly)
	{
		// Après la chute, le pilote ne pousse plus vers le mur : il remonte droit.
		Roll = Pitch = 0;
	}
	uint16 Channels[16] = { Stick(Roll), Stick(Pitch), Restart == ERestart::Fly ? Gas : uint16(1000), 1500, uint16(bSwitch ? 2000 : 1000), 2000,
		1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000 };
	if (bLesson)
	{
		SteerLesson(Sim, Channels);
		Sim.SetKeyboard(Channels);
		return;
	}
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
	if (!bCaptured && Elapsed > 3.5 && DRONE_TEST_VALUE("DroneCapture=", Capture))
	{
		bCaptured = true;
		FScreenshotRequest::RequestScreenshot(Capture, true, false);
		// Vue vraiment utilisée pour l'image, pas les réglages demandés.
		const FMinimalViewInfo& View = GetWorld()->GetFirstPlayerController()->PlayerCameraManager->GetCameraCacheView();
		const FVector At = GetActorTransform().InverseTransformPosition(View.Location);
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CAMERA proche_cm=%.2f champ=%.1f x_cm=%.1f z_cm=%.1f"), View.GetFinalPerspectiveNearClipPlane(), View.FOV, At.X, At.Z);
	}
	if (Route.Num() > 1)
	{
		// Une image à chaque passage, et la fin après le dernier.
		if (Photos < Sim.GetCrossings() && DRONE_TEST_VALUE("DroneCapture=", Capture))
		{
			++Photos;
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), *FString::Printf(TEXT("-%d.png"), Photos)), LapsDemo > 0, false);
		}
		if (DemoEnd == 0 && bRouteDone && (!Race || Race->phase == DS_RACE_OVER))
		{
			// Le résultat du tour doit avoir le temps de s'afficher.
			DemoEnd = Elapsed + (LapsDemo > 0 ? 1 : 0.3);
			if (LapsDemo > 0 && DRONE_TEST_VALUE("DroneCapture=", Capture))
			{
				FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), TEXT("-tour.png")), true, false);
			}
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_PARCOURS portiques=%d traversees=%d chocs=%d secondes=%.1f"), Sim.GetGates(), Sim.GetCrossings(), Sim.GetImpacts(), Elapsed);
		}
	}
	if (Sim.GetImpacts() > SeenImpacts)
	{
		// Le jeu peut se figer pendant une capture et le drone retomber au sol : ce choc-là
		// n'est pas le mur. Un choc en vol se fait au-dessus de la mi-hauteur.
		SeenImpacts = Sim.GetImpacts();
		if (!bWallHit && S.position_m[2] > 0.5 * (DemoGround + Height))
		{
			bWallHit = true;
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_MUR z=%.2f secondes=%.1f"), S.position_m[2], Elapsed);
		}
	}
	if (Route.Num() <= 1 && Sim.GetGates() > 0 && bWallHit && DemoEnd == 0)
	{
		// Option de mise au point : secondes de vol après le premier choc.
		double After = 1;
		DRONE_TEST_VALUE("DroneApresChoc=", After);
		DemoEnd = Elapsed + (bRestart ? 15 : bRecover ? 60 : After);
	}
	if (bWallHit)
	{
		// Courbe de la chute après un choc : une ligne par image.
		const FVector Up = GetActorUpVector(), Front = GetActorForwardVector();
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CHUTE t=%.3f x=%.2f y=%.2f z=%.2f haut_z=%.2f cap_deg=%.0f vz=%.2f rad_s=%.0f/%.0f/%.0f/%.0f"), S.time_s, S.position_m[0], S.position_m[1], S.position_m[2],
			Up.Z, FMath::RadiansToDegrees(FMath::Atan2(Front.Y, Front.X)), S.velocity_mps[2], S.rotor_rad_s[0], S.rotor_rad_s[1], S.rotor_rad_s[2], S.rotor_rad_s[3]);
	}
	// Un tour dehors demande plus de temps qu'une maison.
	if (Elapsed > (DemoEnd > 0 ? DemoEnd : RouteSpeed > 2 ? 90 * FMath::Max(1, LapsDemo) : 25))
	{
		FPlatformMisc::RequestExit(false);
	}
	static double NextLine = 0;
	if (S.time_s > NextLine)
	{
		NextLine = S.time_s + 1;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DEMO t=%.1f x=%.2f y=%.2f z=%.2f arme=%u haut_z=%.2f gaz=%u rad_s=%.0f/%.0f/%.0f/%.0f A=%.0f vent=%.1f hauteur=%.2f"), Elapsed, S.position_m[0], S.position_m[1], S.position_m[2], S.armed,
			GetActorUpVector().Z, Gas, S.rotor_rad_s[0], S.rotor_rad_s[1], S.rotor_rad_s[2], S.rotor_rad_s[3], S.current_a, Sim.GetWind().Size(), Sim.GetHeight());
	}
}

void ADroneOsd::Write(const FString& Text, float X, float Y, const FColor& Color, float Size)
{
	if (Text.IsEmpty())
	{
		return;
	}
	const UDroneSimSubsystem* Sim = GetSim(*this);
	const FDroneOsdOptions Look = Sim ? Sim->GetOptions().Osd : FDroneOsdOptions();
	const float Usual = Size * FMath::Max(1.5f, Canvas->ClipY / 480);
	UFont* Font = GEngine->GetMediumFont();
	float Width = 0, Height = 0;
	GetTextSize(Text, Width, Height, Font, Usual);
	const float Growth = DroneSim::OsdGrowth(Look.Size, X, Y, Width / Canvas->ClipX), Scale = Growth * Usual;
	Width *= Growth;
	Height *= Growth;
	const float Left = X * Canvas->ClipX - X * Width;
	// Fond léger, de la couleur des panneaux de nuit : lisible aussi sur un plafond blanc.
	if (Look.bBack)
	{
		DrawRect(FLinearColor(0.01f, 0.02f, 0.05f, 0.4f), Left - 4 * Scale, Y * Canvas->ClipY - Scale, Width + 8 * Scale, Height + 2 * Scale);
	}
	DrawText(Text, FLinearColor::Black, Left + Scale, Y * Canvas->ClipY + Scale, Font, Scale);
	DrawText(Text, DroneSim::OsdColor(Color, Look.bDistinct), Left, Y * Canvas->ClipY, Font, Scale);
}

void ADroneOsd::DrawHUD()
{
	Super::DrawHUD();
	UDroneSimSubsystem* Sim = GetSim(*this);
	if (!Sim || !Canvas)
	{
		return;
	}
	const FString Message = Sim->GetMessage();
	if (!Message.IsEmpty())
	{
		// En leçon, cette place est à la consigne.
		Write(Message, 0.5f, Sim->IsLesson() ? 0.62f : 0.25f, FColor::Yellow);
	}
	if (!Sim->IsFlying())
	{
		return;
	}
	// Petit drone armé sur le dos : les règles viennent de dire la même phrase, une fois suffit.
	if (!Sim->GetDamageText().IsEmpty() && Sim->GetDamageText() != Message)
	{
		// Sous le dernier message, qui ne le cache pas. Le geste vient d'abord ; la liste des dégâts,
		// longue, passe à la ligne entre deux mots au lieu de sortir de l'écran.
		TArray<FString> Words;
		Sim->GetDamageText().ParseIntoArray(Words, TEXT(" "));
		float Y = Sim->IsLesson() ? 0.68f : 0.31f;
		FString Line;
		for (const FString& Word : Words)
		{
			if (Line.Len() + Word.Len() > 60)
			{
				Write(Line, 0.5f, Y, FColor::Orange);
				Y += 0.05f;
				Line.Reset();
			}
			Line += (Line.IsEmpty() ? TEXT("") : TEXT(" ")) + Word;
		}
		Write(Line, 0.5f, Y, FColor::Orange);
	}
	const DsSeatState& S = Sim->GetState();
	const FDroneOsdOptions& Osd = Sim->GetOptions().Osd;
	auto Shows = [&](EDroneOsdItem Item) { return DroneSim::OsdShows(Item, Osd); };
	auto Said = [bEnglish = Sim->GetFlightView().bEnglish](const TCHAR* Key, const DroneSim::FTextValues& Values = {}) { return DroneSim::Said(Key, bEnglish, Values); };
	const bool bMetres = Osd.Speed == 2;
	const TCHAR* const Unit = bMetres ? TEXT("m/s") : TEXT("km/h");
	const double PerMetre = bMetres ? 1 : 3.6;
	const double Speed = PerMetre * FMath::Sqrt(FMath::Square(S.velocity_mps[0]) + FMath::Square(S.velocity_mps[1]) + FMath::Square(S.velocity_mps[2]));
	if (Shows(EDroneOsdItem::Battery))
	{
		Write(FString::Printf(TEXT("%.1f V"), S.battery_v) + (Shows(EDroneOsdItem::Current) ? FString::Printf(TEXT("   %.0f A   %.0f mAh"), S.current_a, S.used_mah) : FString()), 0.05f, 0.90f);
		Write((Shows(EDroneOsdItem::Speed) ? FString::Printf(TEXT("%.0f %s   "), Speed, Unit) : FString()) + FString::Printf(TEXT("%.1f m"), Sim->GetHeight()), 0.95f, 0.90f);
	}
	const DsGameState* Game = Sim->GetGame();
	const bool bRace = Game && (Game->kind == DS_MODE_RACE || Game->kind == DS_MODE_VERSUS);
	const int32 Flown = Game ? int32(Game->flight_s) : 0;
	const DsDuel* Duel = Sim->GetDuel();
	// En duel, seul le temps du duel est montré.
	if (Shows(EDroneOsdItem::Clock) && !Duel)
	{
		Write(FString::Printf(TEXT("%02d:%02d"), Flown / 60, Flown % 60), 0.95f, 0.05f);
	}
	if (bRace)
	{
		DrawRace(*Sim, *Game);
		if (const DsRace* Versus = Sim->GetRace())
		{
			DrawVersus(*Sim, *Versus);
		}
	}
	else if (Duel)
	{
		DrawDuel(*Sim, *Duel);
	}
	else if (Sim->IsLesson())
	{
		DrawLesson(*Sim, *Game);
	}
	else if (Game)
	{
		if (Shows(EDroneOsdItem::Speed))
		{
			Write(Said(TEXT("vol.vitesse_max"), { { TEXT("vitesse"), FString::Printf(TEXT("%.0f"), PerMetre * Game->max_speed_mps) }, { TEXT("unite"), Unit } }), 0.05f, 0.05f);
		}
		if (Shows(EDroneOsdItem::Laps))
		{
			Write(Said(TEXT("vol.portiques"), { { TEXT("nombre"), FString::FromInt(Sim->GetGates()) } }), 0.05f, 0.11f);
		}
	}
	// Dans l'ordre de EDroneAlert. Betaflight et la batterie ne sont connus qu'une fois lancés.
	static const TCHAR* const Alerts[] = { nullptr, TEXT("alerte.bord"), TEXT("alerte.batterie_faible"), TEXT("alerte.poser"), TEXT("alerte.batterie_vide"), TEXT("alerte.dehors"), TEXT("alerte.betaflight") };
	const EDroneAlert Alert = DroneSim::WorstAlert(S.running && S.phase == DS_PHASE_FROZEN, S.running ? S.battery_alert : 0, Game ? Game->place : DS_PLACE_INSIDE);
	if (const TCHAR* Key = Alerts[(int32)Alert])
	{
		Write(Said(Key), 0.5f, 0.42f, Alert == EDroneAlert::Edge ? FColor::Yellow : FColor::Red);
	}
	if (Alert == EDroneAlert::Outside)
	{
		Write(Said(TEXT("geste.retour")), 0.5f, 0.48f, FColor::Yellow);
	}
	// Le menu de pause dit la même chose, au même endroit.
	if (!Sim->IsMenu() || !Sim->IsPaused() || Sim->IsResuming())
	{
		Write(Sim->GetNotice(), 0.5f, 0.05f);
	}
	if (!S.armed && !Sim->IsPaused() && !Sim->GetWeatherText().IsEmpty())
	{
		Write(Sim->GetWeatherText(), 0.5f, 0.10f);
		if (Sim->GetWind().Size() > 0)
		{
			Write(Said(Sim->HasWallWind() ? TEXT("meteo.murs") : TEXT("meteo.sans_abri")), 0.5f, 0.15f);
		}
		Write(Sim->GetFallText(), 0.5f, 0.20f);
	}
	if (!S.running)
	{
		return;
	}
	const TCHAR* Status = S.phase == DS_PHASE_PAUSED ? TEXT("vol.pause")
		: S.phase == DS_PHASE_FROZEN ? nullptr
		: !S.has_report ? TEXT("vol.demarrage")
		: S.armed ? nullptr
		: Game && Game->ready ? TEXT("vol.pret") : TEXT("vol.pas_pret");
	if (Status)
	{
		Write(Said(Status), 0.5f, 0.75f);
	}
	const FString Hint = Sim->GetStickHint();
	Write(Hint, 0.5f, 0.35f, FColor::Yellow);
	if (Hint != LoggedHint)
	{
		LoggedHint = Hint;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_GESTE %s"), *Hint);
	}
	if (const DsRadioState& Radio = Sim->GetRadio(); Sim->IsResuming() && Radio.held_throttle_us > 0)
	{
		// Manche des gaz : le trait blanc est le pilote, la bande jaune l'endroit à rejoindre.
		const float High = 0.2f * Canvas->ClipY, Wide = 0.02f * Canvas->ClipX, Left = 0.5f * (Canvas->ClipX - Wide), Bottom = 0.65f * Canvas->ClipY;
		auto Bar = [&](double Low, double Top, float Extra, const FLinearColor& Color)
		{
			DrawRect(Color, Left - Extra, Bottom - High * Top, Wide + 2 * Extra, High * (Top - Low));
		};
		auto Part = [](uint32 Pulse) { return FMath::Clamp((double(Pulse) - 1000) / 1000, 0.0, 1.0); };
		const double Held = Part(Radio.held_throttle_us), Mine = Part(Radio.throttle_us);
		Bar(0, 1, 0, FLinearColor(0, 0, 0, 0.6f));
		Bar(FMath::Max(0.0, Held - 0.05), FMath::Min(1.0, Held + 0.05), 0, FLinearColor::Yellow);
		// Bord noir : le trait reste visible sur un fond clair.
		Bar(Mine - 0.02, Mine + 0.02, Wide + 0.01f * High, FLinearColor::Black);
		Bar(Mine - 0.01, Mine + 0.01, Wide, FLinearColor::White);
	}
	if (S.has_report)
	{
		TArray<FString> Modes = { Said(S.armed ? TEXT("vol.arme") : TEXT("vol.desarme")), Said(S.angle_mode ? TEXT("vol.angle") : TEXT("vol.acro")) };
		if (Game && Game->assisted)
		{
			Modes.Add(Said(TEXT("vol.assiste")));
		}
		Write(FString::Join(Modes, TEXT("   ")), 0.5f, 0.90f);
		if (!S.armed && S.arming_blocks)
		{
			Write(DroneSim::ArmingText(S.arming_blocks, Sim->GetFlightView().bEnglish), 0.5f, 0.81f);
		}
		else if (!S.armed && Game && !Game->ready && S.phase == DS_PHASE_FLYING)
		{
			Write(Said(TEXT("geste.baisser")), 0.5f, 0.81f);
		}
	}
}

ADroneGameMode::ADroneGameMode()
{
	DefaultPawnClass = ADronePawn::StaticClass();
	HUDClass = ADroneOsd::StaticClass();
}

void ADroneGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);
	if (auto* Sim = GetSim(*this))
	{
		Sim->EnterLevel();
		if (Sim->IsMenu() && !Sim->HasChoice())
		{
			DefaultPawnClass = nullptr;
		}
	}
}

void ADroneGameMode::StartPlay()
{
	UWorld* World = GetWorld();
	auto* Sim = GetSim(*this);
	if (!DefaultPawnClass)
	{
		Super::StartPlay();
		return;
	}
	auto* Sun = World->SpawnActor<ADirectionalLight>();
	Sun->SetMobility(EComponentMobility::Movable);
	Cast<UDirectionalLightComponent>(Sun->GetLightComponent())->SetAtmosphereSunLight(true);
	auto* Sky = World->SpawnActor<ASkyLight>();
	Sky->GetLightComponent()->SetMobility(EComponentMobility::Movable);
	Sky->GetLightComponent()->SetRealTimeCapture(true);
	DsWeather Weather = {};
	const FString WeatherId = Sim->GetWeatherChoice();
	const bool bWeather = !WeatherId.IsEmpty() && Sim->ReadWeather(WeatherId, Weather);
	const FDroneFlightView View = Sim->GetFlightView();
	FString Choice;
	const bool bMenu = Sim->IsMenu();
	bool bIndoors = false;
	UMaterialInstanceDynamic* Far = nullptr;
	const FDroneContent* Other = Sim->FindOtherWorld();
	double Lowest = 0;
	if (bMenu || FParse::Value(FCommandLine::Get(), TEXT("DroneCarte="), Choice, /*bShouldStopOnSeparator=*/false))
	{
		auto* Map = World->SpawnActor<ADroneGeneratedMap>();
		Map->bManga = View.bManga;
		if (Other)
		{
			Map->WorldGround = DroneSim::GroundColor(Other->World.Sky);
		}
		// Pendant le chargement du niveau, avant tout vol : lire une grande carte prend des dizaines de ms.
		if (bMenu)
		{
			Map->Build(Sim->TakeMap());
		}
		else
		{
			Map->Load(Choice, Sim->GetCatalog());
		}
		if (!Map->GetView())
		{
			Sim->MarkRefused(TEXT("map"), Choice, Map->GetError());
		}
		bIndoors = Map->IsIndoors();
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_ECLAIRAGE %s"), bIndoors ? TEXT("lampes") : TEXT("soleil"));
		Lowest = Map->GetComponentsBoundingBox(/*bNonColliding=*/true).Min.Z;
		// Un autre monde a son propre sol lointain.
		Far = bIndoors || Other || !CVarHorizon.GetValueOnGameThread() ? nullptr : Map->AddHorizon();
	}
	else
	{
		DroneSim::BuildTestField(*World);
	}
	// Dans une maison, aucune ambiance : ni ciel, ni soleil, ni image modifiée.
	const FDroneLook& Look = DroneSim::ChooseLook(bIndoors || Other ? FString() : View.Look, bWeather && !Other ? &Weather : nullptr);
	DroneSim::ShowLook(Look, *Sun, *Sky);
	Sim->SetShownLook(Look.Id);
	if (bIndoors)
	{
		// Sans Lumen, la lumière du ciel traverserait les murs. Aucune fenêtre pour l'instant.
		Sky->GetLightComponent()->SetVisibility(false);
		Sun->GetLightComponent()->SetVisibility(false);
	}
	if (Far)
	{
		DroneSim::TintHorizon(*Far, Look, bWeather ? &Weather : nullptr);
	}
	if (View.bManga)
	{
		DroneSim::ShowInk(*World, Look);
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_AMBIANCE %s style=%s"), *Look.Id ? Look.Id : TEXT("clair"), View.bManga ? TEXT("manga") : TEXT("realiste"));
	if (FCString::Strcmp(Look.Id, TEXT("night")) == 0)
	{
		World->SpawnActor<ADroneNight>()->Show();
	}
	// Sans météo demandée, rien ne change à l'image.
	if (bWeather)
	{
		World->SpawnActor<ADroneWeather>()->Show(Weather, *Sun, bIndoors, Look.Haze);
		// La météo est lue sans son monde : hors de la Terre, aucune eau ne tombe.
		if (!bIndoors && !Other)
		{
			World->SpawnActor<ADroneFall>()->Show(Weather, Look.Haze, Sim->GetOptions().Rain);
		}
	}
	if (const TActorIterator<ASkyAtmosphere> Air(World); Other && !bIndoors && Air)
	{
		DroneSim::ShowWorld(*World, Other->World.Sky, Lowest - 1, *Sun, *Sky, **Air);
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
