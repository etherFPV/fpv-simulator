// Copyright 2026 etherFPV contributors. Apache-2.0.
// Vol d'essai du duel : montre chaque état de l'écran une fois. Il ne prouve rien sur l'équilibre du jeu.
#include "DroneDuel.h"
#include "DronePawn.h"
#include "DroneSimSubsystem.h"
#include "DroneTestOptions.h"
#include "HAL/PlatformTime.h"
#include "UnrealClient.h"

void ADronePawn::PlayDuel(UDroneSimSubsystem& Sim, const DsDuel& Duel)
{
	const DsSeatState& S = Sim.GetState();
	const DsDuelSeat &Me = Duel.seats[0], &Rival = Duel.seats[1];
	const double Now = FPlatformTime::Seconds();
	auto Photo = [&](const TCHAR* Name, bool bNow)
	{
		FString Capture;
		// Une image à la fois : deux demandes de suite s'écrasent.
		if (bNow && Now - DuelPhotoTime > 0.3 && !DuelPhotos.Contains(Name) && DRONE_TEST_VALUE("DroneCapture=", Capture))
		{
			DuelPhotos.Add(Name);
			DuelPhotoTime = Now;
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), *FString::Printf(TEXT("-%s.png"), Name)), true, false);
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DUEL_ECRAN photo=%s points=%u/%u reste=%s jauge=%.2f a_faire=%s"), Name, Me.points, Rival.points, *DroneSim::DuelClock(Duel.left_ns), Me.gauge, *DroneSim::DuelReturn(Duel, Sim.GetFlightView().bEnglish));
		}
	};
	Photo(TEXT("touche"), Sim.IsBeaming(1));
	Photo(TEXT("subie"), Me.shot != 0);
	Photo(TEXT("vise"), Me.gauge > 0.4);
	Photo(TEXT("vu"), Rival.shown && Me.sees && !Me.is_protected);
	Photo(TEXT("pose"), Me.idle_ns > 0);
	Photo(TEXT("tombe"), Me.fallen != 0);
	Photo(TEXT("protege"), Me.is_protected && S.has_report);
	if (Duel.result != DS_RESULT_NONE)
	{
		DuelEndTime = DuelEndTime > 0 ? DuelEndTime : Now;
		Photo(TEXT("fin"), Now - DuelEndTime > 1);
		if (Now - DuelEndTime > 2)
		{
			FPlatformMisc::RequestExit(false);
		}
		return;
	}

	const bool bReady = S.has_report && S.phase == DS_PHASE_FLYING && (S.armed || S.arming_blocks == 0) && !Me.fallen && Me.respawn_ns == 0;
	if (bReady && DemoTime == 0)
	{
		DemoTime = S.time_s;
		// De là, il a vu l'adversaire toucher un drone posé au départ.
		Route.Init(FVector(16, 21, 2.5), 2);
		RouteSpeed = 0;
	}
	double Roll = 0, Pitch = 0, Height = 0, Turn = 0;
	uint16 Gas = 1000;
	const double Elapsed = DemoTime > 0 ? S.time_s - DemoTime : 0;
	double Hunt = 50;
	DRONE_TEST_VALUE("DroneDuelChasse=", Hunt);
	if (S.armed && Elapsed > 0.5 && bReady)
	{
		FollowRoute(S, Roll, Pitch, Height);
		const FVector Way(Rival.position_m[0] - S.position_m[0], Rival.position_m[1] - S.position_m[1], 0);
		if (Rival.shown)
		{
			// Sous la cible, de l'inclinaison de la caméra : le viseur monte jusqu'à elle.
			Height = FMath::Clamp(Rival.position_m[2] - Way.Size() * FMath::Tan(Sim.GetVehicle().camera_tilt_rad), 1.2, 8.0);
			const FVector Nose = GetActorForwardVector();
			const double Gap = FMath::UnwindRadians(FMath::Atan2(Way.Y, Way.X) - FMath::Atan2(-Nose.Y, Nose.X));
			Turn = FMath::Clamp(-0.8 * Gap, -0.6, 0.6);
		}
		const bool bLand = Elapsed > Hunt;
		const double Climb = bLand ? -0.6 - S.velocity_mps[2] : FMath::Clamp(1.5 * (Height - S.position_m[2]), -1.5, 2.0) - S.velocity_mps[2];
		DemoTrim = FMath::Clamp(DemoTrim + 60 * GetWorld()->GetDeltaSeconds() * Climb, -150.0, 150.0);
		Gas = bLand && S.position_m[2] < 0.12 ? 1000 : uint16(FMath::Clamp(1270 + DemoTrim + 120 * Climb, 1050, 1600));
	}
	auto Stick = [](double Value) { return uint16(1500 + 500 * FMath::Clamp(Value, -1.0, 1.0)); };
	const uint16 Channels[16] = { Stick(Roll), Stick(Pitch), Gas, Stick(Turn), uint16(bReady ? 2000 : 1000), 2000,
		1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000 };
	Sim.SetKeyboard(Channels);
}
