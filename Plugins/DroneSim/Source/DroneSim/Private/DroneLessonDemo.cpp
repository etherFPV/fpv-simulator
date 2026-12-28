// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessonFlight.h"
#include "DronePawn.h"
#include "DroneSimLibrary.h"
#include "DroneSimSubsystem.h"
#include "DroneTestOptions.h"
#include "UnrealClient.h"

double ADronePawn::PlayLesson(UDroneSimSubsystem& Sim)
{
	const FDroneLessonFlight& Lesson = Sim.GetLesson();
	const DsGameState* Game = Sim.GetGame();
	const double Now = FPlatformTime::Seconds();
	if (LessonTime == 0)
	{
		LessonTime = Now;
		// Deux fois le même point : `FollowRoute` y tient le drone.
		const double(&Center)[3] = Lesson.GetZone().center_m;
		Route.Init(FVector(Center[0], Center[1], Center[2]), 2);
		RouteSpeed = 1.2;
	}
	const double Since = Now - LessonTime;
	auto Next = [&](ELessonDemo To)
	{
		LessonDemo = To;
		LessonTime = Now;
		bLessonPhoto = false;
		NextPoint = 0;
		RestartsBefore = Sim.GetRespawns();
	};
	auto Photo = [&](const TCHAR* Name)
	{
		if (FString Capture; !bLessonPhoto && DRONE_TEST_VALUE("DroneCapture=", Capture))
		{
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), *FString::Printf(TEXT("-%s.png"), Name)), true, false);
			TArray<FString> Shown;
			for (const FDroneLessonLine& Line : Lesson.Lines(FString(), Sim.GetFlightView().bEnglish))
			{
				Shown.Add(Line.Text);
			}
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LECON_ECRAN photo=%s trace=%d texte=%s"), Name, Lesson.GetTrace().Num(), *FString::Join(Shown, TEXT(" ")));
		}
		bLessonPhoto = true;
	};
	const bool bBack = Sim.GetRespawns() > RestartsBefore && Game && Game->ready;
	switch (LessonDemo)
	{
	case ELessonDemo::First:
		if (Lesson.GetEnd())
		{
			Next(ELessonDemo::Passed);
		}
		break;
	case ELessonDemo::Passed:
		// Le résultat doit avoir le temps de s'enregistrer et de s'afficher.
		if (Since > 1)
		{
			Photo(TEXT("reussite"));
		}
		if (Since > 2)
		{
			Next(ELessonDemo::Back);
		}
		break;
	case ELessonDemo::Back:
		if (bBack && Since > 1)
		{
			Photo(TEXT("trace"));
		}
		if (bBack && Since > 2)
		{
			Next(ELessonDemo::Second);
		}
		break;
	case ELessonDemo::Second:
		if (Since > 5)
		{
			Photo(TEXT("consigne"));
		}
		if (Since > 7 && Lesson.GetEnd())
		{
			Next(ELessonDemo::Advice);
			break;
		}
		// Baisser l'interrupteur ne donnerait aucun conseil de pilotage : il faut une vraie chute.
		if (Since > 11)
		{
			return -1000;
		}
		// Cinq inversions par seconde ; le conseil en demande deux pendant 3 s.
		return Since > 6 ? (FMath::Fmod(Since, 0.4) < 0.2 ? 150 : -150) : 0;
	case ELessonDemo::Advice:
		if (Since > 1.5)
		{
			Photo(TEXT("conseil"));
		}
		if (Since > 3)
		{
			FPlatformMisc::RequestExit(false);
		}
		break;
	}
	return 0;
}
