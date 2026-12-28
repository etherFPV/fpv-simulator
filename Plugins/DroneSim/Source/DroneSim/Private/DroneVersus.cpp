// Copyright 2026 etherFPV contributors. Apache-2.0.
// Course contre l'ordinateur, côté jeu : adversaires, nouvelles et écran. Les règles et les temps viennent du simulateur.
#include "Camera/PlayerCameraManager.h"
#include "DroneGhost.h"
#include "DronePawn.h"
#include "DroneRaceOsd.h"
#include "DroneRivals.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "DroneTestOptions.h"
#include "Engine/Canvas.h"
#include "GameFramework/PlayerController.h"
#include "HAL/PlatformTime.h"
#include "Misc/CommandLine.h"
#include "Misc/Guid.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"

bool UDroneSimSubsystem::HasRivals() const
{
	return FPaths::FileExists(DroneSim::GameFile(DroneSim::EGameFile::Rival));
}

bool UDroneSimSubsystem::RivalsFly(const FString& Map, const FString& Drone) const
{
	uint32_t Fly = 0;
	return Catalog && DroneSim::Api()->rivals_fly(Catalog, TCHAR_TO_UTF8(*Map), TCHAR_TO_UTF8(*Drone), &Fly) == DS_OK && Fly != 0;
}

bool UDroneSimSubsystem::AddRivals(const FString& Folder)
{
	const DsApi* Api = DroneSim::Api();
	FDroneFlightChoice Choice = Wanted.Choice;
	if (!IsMenu())
	{
		const TCHAR* Line = FCommandLine::Get();
		FParse::Value(Line, TEXT("DroneCarte="), Choice.Map, /*bShouldStopOnSeparator=*/false);
		FParse::Value(Line, TEXT("DroneAdversaires="), Choice.Rivals);
		FParse::Value(Line, TEXT("DroneNiveau="), Choice.Level);
		FParse::Value(Line, TEXT("DroneVisee="), Choice.Cone);
	}
	// D'autres défauts à chaque course, sauf dans un essai qui donne sa graine.
	uint64 Seed = 0;
	if (!DRONE_TEST_VALUE("DroneGraine=", Seed))
	{
		const FGuid Any = FGuid::NewGuid();
		Seed = uint64(Any.A) << 32 | Any.B;
	}
	const FTCHARToUTF8 Program(*DroneSim::GameFile(DroneSim::EGameFile::Rival)), Extension(*DroneSim::BaseFolder()), Map(*Choice.Map);
	for (int32 i = 0; i < Choice.Rivals; ++i)
	{
		const FTCHARToUTF8 Workdir(*FString::Printf(TEXT("%s-%d"), *Folder, i + 1));
		DsOpponent One = {};
		One.program = (const char*)Program.Get();
		One.extension = (const char*)Extension.Get();
		One.map = (const char*)Map.Get();
		One.workdir = (const char*)Workdir.Get();
		One.seed = Seed + i;
		One.level = Choice.Level;
		One.cone = Choice.Cone;
		if (!Require(Api->add_opponent(Session, Catalog, &One)))
		{
			return false;
		}
	}
	UE_CLOG(Choice.Rivals > 0, LogDroneSim, Display, TEXT("DRONESIM_COURSE adversaires=%d niveau=%d visee=%d graine=%llu"), Choice.Rivals, Choice.Level, Choice.Cone, Seed);
	return true;
}

void UDroneSimSubsystem::HandleRace(const DsEvent& Event, const FString& Text)
{
	// À part des autres messages : un retour au départ les efface, et « Faux départ » doit rester lisible.
	MessageEnd = 0;
	RaceNews = DroneSim::RaceNews(Event, GetFlightView().bEnglish);
	RaceNewsEnd = FPlatformTime::Seconds() + 5;
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_COURSE place=%u nouvelle=%llu texte=%s"), Event.seat, Event.object, *Text);
}

FString UDroneSimSubsystem::GetRaceNews() const
{
	return FPlatformTime::Seconds() < RaceNewsEnd ? RaceNews : FString();
}

void ADronePawn::ShowRivals(UDroneSimSubsystem& Sim, const FVector& Eye, double CmPerPixel)
{
	const DsRace* Race = Sim.GetRace();
	const DsDuel* Duel = Sim.GetDuel();
	if (!Race && !Duel)
	{
		return;
	}
	if (!Rivals)
	{
		Rivals = GetWorld()->SpawnActor<ADroneRivals>();
	}
	const double Diameter = 100 * Sim.GetVehicle().diameter_m;
	if (Race)
	{
		Rivals->Follow(*Race, Diameter, Eye, CmPerPixel);
	}
	else
	{
		Rivals->Follow(*Duel, Sim.IsBeaming(1), Sim.IsBeaming(0), Diameter, Eye, CmPerPixel);
	}
}

void ADroneOsd::DrawNextStep(const UDroneSimSubsystem& Sim, float Y)
{
	// Sans les menus, ces boutons ne font rien ; l'essai du duel demande la ligne pour la montrer.
	static const bool bAsked = DRONE_TEST_FLAG("DroneAideFin");
	if ((Sim.IsMenu() || bAsked) && !Sim.IsPaused())
	{
		const DsRadioState& Radio = Sim.GetRadio();
		Write(DroneSim::NextStep(Radio.connected && Radio.gamepad, Sim.GetFlightView().bEnglish), 0.5f, Y, FColor::White, 0.9f);
	}
}

void ADroneOsd::DrawVersus(const UDroneSimSubsystem& Sim, const DsRace& Race)
{
	const bool bEnglish = Sim.GetFlightView().bEnglish;
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	const APlayerController* Player = GetOwningPlayerController();
	if (Player && Player->PlayerCameraManager)
	{
		const FVector Eye = Player->PlayerCameraManager->GetCameraCacheView().Location;
		for (uint32 Seat = 1; Seat < FMath::Min<uint32>(Race.seat_count, DS_MAX_RACE_SEATS); ++Seat)
		{
			const DsRaceSeat& S = Race.seats[Seat];
			const FVector Drone = DroneSim::ToUnreal(S.position_m);
			const FVector Above = Project(Drone + FVector(0, 0, 100 * Sim.GetVehicle().diameter_m), false);
			if (S.shown && Above.Z > 0 && Above.X > 0 && Above.X < Canvas->ClipX && Above.Y > 0 && Above.Y < Canvas->ClipY)
			{
				Write(FString::Printf(TEXT("%s  %.0f m"), *DroneSim::SeatName(Seat, S.level, bEnglish), FVector::Dist(Eye, Drone) / 100), Above.X / Canvas->ClipX, Above.Y / Canvas->ClipY - 0.045f, DroneSim::RivalColor(Seat), 0.6f);
			}
		}
	}

	const bool bOver = Race.phase == DS_RACE_OVER;
	// Pendant la course, au bord ; à la fin, au milieu.
	const float X = bOver ? 0.5f : 0.95f, Size = bOver ? 1.f : 0.7f;
	// Sous « Hors de la carte » et sa consigne, au-dessus de « Pause ».
	float Y = bOver ? 0.576f : 0.16f;
	if (bOver)
	{
		Write(Said(TEXT("RÉSULTATS"), TEXT("RESULTS")), X, Y - 0.05f, FColor::White, 1.2f);
	}
	for (const int32 Seat : DroneSim::SeatOrder(Race))
	{
		const FString Line = DroneSim::SeatLine(Race, Seat, bEnglish);
		Write(Line, X, Y, DroneSim::RivalColor(Seat), Size);
		if (bOver && !bRaceLogged)
		{
			// Le temps du simulateur et la ligne dessinée : l'essai les compare.
			UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_CLASSEMENT place=%d rang=%u etat=%u ns=%llu ligne=%s"), Seat, Race.seats[Seat].rank, Race.seats[Seat].state, Race.seats[Seat].time_ns, *Line);
		}
		Y += 0.045f;
	}
	// Remis à zéro pour la revanche.
	bRaceLogged = bOver;
	if (bOver)
	{
		DrawNextStep(Sim, Y + 0.02f);
	}

	// Sous le temps du tour fini, montré en même temps à l'arrivée.
	Write(Sim.GetRaceNews(), 0.5f, 0.36f, FColor::Yellow);
	if (Sim.IsPaused())
	{
		return;
	}
	if (Race.phase == DS_RACE_WAITING)
	{
		// Le vent repart de zéro avec le décompte : le simulateur attend que les moteurs soient arrêtés.
		const bool bArmed = Sim.GetState().armed != 0;
		Write(bArmed ? Said(TEXT("Baisse l'interrupteur d'armement : le départ t'attend"), TEXT("Lower the arm switch: the start is waiting for you")) : Said(TEXT("Tous se préparent"), TEXT("Everyone is getting ready")), 0.5f, 0.46f, bArmed ? FColor::Yellow : FColor::White);
	}
	else if (Race.phase == DS_RACE_COUNTDOWN)
	{
		// Puis une attente tirée au sort : rien ne permet de deviner le signal.
		Write(Race.countdown_s ? FString::FromInt(Race.countdown_s) : FString(Said(TEXT("Attends le signal"), TEXT("Wait for the signal"))), 0.5f, 0.46f, FColor::Yellow, Race.countdown_s ? 3 : 1.5f);
	}
	else if (Race.phase == DS_RACE_RUNNING && Race.time_ns < 1500000000)
	{
		Write(Said(TEXT("PARTEZ"), TEXT("GO")), 0.5f, 0.46f, FColor::Green, 2.5f);
	}
}
