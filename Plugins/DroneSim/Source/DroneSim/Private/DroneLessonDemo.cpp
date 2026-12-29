// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessonFlight.h"
#include "DronePawn.h"
#include "DroneSimLibrary.h"
#include "DroneSimSubsystem.h"
#include "DroneTestOptions.h"
#include "RHI.h"
#include "UnrealClient.h"

double ADronePawn::PlayLesson(UDroneSimSubsystem& Sim)
{
	const FDroneLessonFlight& Lesson = Sim.GetLesson();
	const DsGameState* Game = Sim.GetGame();
	const double Now = FPlatformTime::Seconds();
	if (LessonTime == 0)
	{
		LessonTime = Now;
		FString Mode;
		FParse::Value(FCommandLine::Get(), TEXT("DroneMode="), Mode, /*bShouldStopOnSeparator=*/false);
		LessonNumber = Mode.IsEmpty() ? 2 : FCString::Atoi(*Mode.Right(1));
		// Préparation A2 : numéros du pilote d'essai.
		const TCHAR* const A2[] = { TEXT("a2-un-pour-un"), TEXT("a2-arret"), TEXT("a2-basse-vitesse") };
		for (int32 i = 0; i < UE_ARRAY_COUNT(A2); ++i)
		{
			if (Mode.EndsWith(A2[i]))
			{
				LessonNumber = 21 + i;
			}
		}
		LessonNumber = DRONE_TEST_FLAG("DroneVersPersonne") ? 24 : LessonNumber;
		if (LessonNumber == 2)
		{
			// Deux fois le même point : `FollowRoute` y tient le drone.
			const double(&Center)[3] = Lesson.GetZone().center_m;
			Route.Init(FVector(Center[0], Center[1], Center[2]), 2);
			RouteSpeed = 1.2;
		}
	}
	const double Since = Now - LessonTime;
	if (static double NextLine = 0; LessonNumber > 20 && Now > NextLine)
	{
		// Préparation A2 : où est le drone et à quelle vitesse, une fois par seconde.
		NextLine = Now + 1;
		const DsSeatState& S = Sim.GetState();
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_A2 etape=%d x=%.1f y=%.1f z=%.1f m_s=%.1f"), Game ? int32(Game->lesson_step) : -1, S.position_m[0], S.position_m[1], S.position_m[2],
			FMath::Sqrt(FMath::Square(S.velocity_mps[0]) + FMath::Square(S.velocity_mps[1]) + FMath::Square(S.velocity_mps[2])));
	}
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
		if (LessonNumber == 24)
		{
			// Les 30 m arrêtent l'essai avant le choc : la distance se photographie en route.
			static double Touched = 0;
			if (Lesson.GetEnd() && !Lesson.GetEnd()->bPerson)
			{
				Photo(TEXT("distance"));
			}
			else if (Lesson.GetEnd() && Touched == 0)
			{
				Touched = Now;
				bLessonPhoto = false;
			}
			if (Touched > 0 && Now - Touched > 1)
			{
				Photo(TEXT("personne"));
			}
			if ((Touched > 0 && Now - Touched > 3) || Since > 90)
			{
				FPlatformMisc::RequestExit(false);
			}
		}
		else if (Lesson.GetEnd())
		{
			Next(ELessonDemo::Passed);
		}
		else if (LessonNumber > 20 && Game && Game->lesson_step == (LessonNumber == 21 ? 2u : 1u))
		{
			// Préparation A2 : la consigne de l'étape jugée, en vol. Un pour un : juste sous le cadre.
			static double StepTime = 0;
			StepTime = StepTime > 0 ? StepTime : Now;
			if (Now - StepTime > (LessonNumber == 21 ? 20 : 2))
			{
				Photo(TEXT("consigne"));
			}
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
			if (FString Points; DRONE_TEST_VALUE("DroneTracePoints=", Points))
			{
				if (MeasureTrace(Sim, Since - 2))
				{
					FPlatformMisc::RequestExit(false);
				}
			}
			else if (LessonNumber != 2)
			{
				FPlatformMisc::RequestExit(false);
			}
			else
			{
				Next(ELessonDemo::Second);
			}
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

void ADronePawn::SteerLesson(const UDroneSimSubsystem& Sim, uint16 (&Channels)[16])
{
	const DsGameState* Game = Sim.GetGame();
	if (LessonNumber == 2)
	{
		return;
	}
	if (!Game || Route.Num() < 2)
	{
		// Rien à suivre : ne pas armer, l'essai échoue par sa durée.
		Channels[4] = 1000;
		return;
	}
	auto At = [this](int32 i, double (&Out)[3])
	{
		Out[0] = Route[i].X;
		Out[1] = Route[i].Y;
		Out[2] = Route[i].Z;
	};
	double Start[3], Gate[3], Last[3];
	At(0, Start);
	At(1, Gate);
	At(Route.Num() - 1, Last);
	if (LessonNumber == 24)
	{
		FMemory::Memcpy(Last, Sim.GetLesson().GetPerson().center_m, sizeof(Last));
	}
	uint16 Flown[16];
	LessonPilot.Fly(LessonNumber, Game->lesson_step, Sim.GetState(), Start, Gate, Last, Flown);
	// Le mode de vol est choisi avant d'armer ; l'interrupteur d'armement reste celui du vol d'essai.
	Flown[4] = Channels[4];
	if (Channels[4] < 1500)
	{
		Flown[2] = 1000;
	}
	FMemory::Memcpy(Channels, Flown, sizeof(Flown));
}

bool ADronePawn::MeasureTrace(UDroneSimSubsystem& Sim, double Since)
{
	/** Douze tranches alternées ; la première seconde de chacune, avec le dessin, n'est pas comptée. */
	constexpr double Length = 5;
	constexpr int32 Windows = 12;
	const int32 Window = int32(Since / Length);
	if (Window >= Windows)
	{
		for (const bool bWith : { false, true })
		{
			auto Text = [](TArray<double>& All)
			{
				All.Sort();
				return All.IsEmpty() ? FString(TEXT("aucune")) : FString::Printf(TEXT("%.3f/%.3f"), All[All.Num() / 2], All[All.Num() * 99 / 100]);
			};
			const int32 Count = TraceFrames[bWith].Num();
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_TRACE_COUT avec=%d images=%d image_ms=%s gpu_ms=%s (médiane/p99)"), bWith, Count, *Text(TraceFrames[bWith]), *Text(TraceGpu[bWith]));
		}
		return true;
	}
	const bool bWith = Window % 2 == 1;
	if (Window != TraceWindow)
	{
		TraceWindow = Window;
		int32 Count = 0;
		DRONE_TEST_VALUE("DroneTracePoints=", Count);
		// 30 m devant le départ : toute la spirale est dans l'image.
		Sim.FillTrace(bWith ? Count : 0, GetActorLocation() + 3000 * GetActorForwardVector());
	}
	if (Since - Window * Length > 1)
	{
		TraceFrames[bWith].Add(1000 * FApp::GetDeltaTime());
		TraceGpu[bWith].Add(FPlatformTime::ToMilliseconds(RHIGetGPUFrameCycles()));
	}
	return false;
}
