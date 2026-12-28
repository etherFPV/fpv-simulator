// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRaceOsd.h"

#include "Camera/PlayerCameraManager.h"
#include "DroneGeneratedMap.h"
#include "DronePawn.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "Engine/Canvas.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"

/** Même repère que `Gate::axes` de drone-course : avant, gauche, haut. */
static void GateAxes(const DsGate& Gate, FVector (&Out)[3])
{
	const double A = FMath::DegreesToRadians(Gate.azimuth_deg), T = FMath::DegreesToRadians(Gate.tilt_deg);
	const double SA = FMath::Sin(A), CA = FMath::Cos(A), ST = FMath::Sin(T), CT = FMath::Cos(T);
	const double Axes[3][3] = { { CA * CT, SA * CT, ST }, { -SA, CA, 0 }, { -CA * ST, -SA * ST, CT } };
	for (int32 i = 0; i < 3; ++i)
	{
		Out[i] = DroneSim::ToUnreal(Axes[i]);
	}
}

FString DroneSim::LapText(uint64 Nanoseconds)
{
	const uint64 Ms = Nanoseconds / 1000000;
	const uint64 Minutes = Ms / 60000;
	return Minutes ? FString::Printf(TEXT("%llu:%02llu.%03llu"), Minutes, Ms / 1000 % 60, Ms % 1000) : FString::Printf(TEXT("%llu.%03llu"), Ms / 1000, Ms % 1000);
}

FString DroneSim::DeltaText(int64 Nanoseconds)
{
	return (Nanoseconds < 0 ? TEXT("-") : TEXT("+")) + LapText(uint64(FMath::Abs(Nanoseconds)));
}

TStaticArray<FVector, 4> DroneSim::GateCorners(const DsGate& Gate)
{
	FVector Axes[3];
	GateAxes(Gate, Axes);
	const FVector Center = ToUnreal(Gate.center_m), Left = Axes[1] * (Gate.width_m / 2), Up = Axes[2] * (Gate.height_m / 2);
	TStaticArray<FVector, 4> Out;
	Out[0] = Center + Left + Up;
	Out[1] = Center - Left + Up;
	Out[2] = Center - Left - Up;
	Out[3] = Center + Left - Up;
	return Out;
}

bool DroneSim::IsBehindGate(const DsGate& Gate, bool bForward, const FVector& Eye)
{
	FVector Axes[3];
	GateAxes(Gate, Axes);
	const FVector Way = Axes[0].GetSafeNormal() * (bForward ? 1 : -1);
	// Un demi-mètre : à la traversée, le portique suivant est déjà demandé.
	return Way.Dot(Eye - ToUnreal(Gate.center_m)) > 50;
}

void ADroneOsd::DrawNextGate(const DsGameState& Game, bool bEnglish)
{
	const TActorIterator<ADroneGeneratedMap> Map(GetWorld());
	const DsPackageView* View = Map ? Map->GetView() : nullptr;
	const APlayerController* Player = GetOwningPlayerController();
	if (!View || Game.next_gate >= View->map.gate_count || !Player || !Player->PlayerCameraManager)
	{
		return;
	}
	const DsGate& Gate = View->map.gates[Game.next_gate];
	const FMinimalViewInfo& Eye = Player->PlayerCameraManager->GetCameraCacheView();
	const FVector Center = DroneSim::ToUnreal(Gate.center_m);
	const float Thick = FMath::Max(2.f, Canvas->ClipY / 300);
	// Bord noir : visible sur le ciel comme sur l'herbe.
	auto Line = [&](const FVector2D& A, const FVector2D& B)
	{
		DrawLine(A.X, A.Y, B.X, B.Y, FLinearColor::Black, 2.5f * Thick);
		DrawLine(A.X, A.Y, B.X, B.Y, FLinearColor(0, 0.9f, 1), Thick);
	};
	auto InView = [&](const FVector& P) { return P.Z > 0 && P.X > 0 && P.Y > 0 && P.X < Canvas->ClipX && P.Y < Canvas->ClipY; };
	const FVector Middle = Project(Center, false);
	if (InView(Middle))
	{
		const TStaticArray<FVector, 4> Corners = DroneSim::GateCorners(Gate);
		FVector Seen[4];
		bool bWhole = true;
		for (int32 i = 0; i < 4; ++i)
		{
			Seen[i] = Project(Corners[i], false);
			bWhole &= Seen[i].Z > 0;
		}
		// Un coin derrière la caméra : le drone est dans le portique, il n'y a plus rien à montrer.
		for (int32 i = 0; bWhole && i < 4; ++i)
		{
			Line(FVector2D(Seen[i]), FVector2D(Seen[(i + 1) % 4]));
		}
		if (bWhole)
		{
			const double Low = FMath::Max(FMath::Max(Seen[0].Y, Seen[1].Y), FMath::Max(Seen[2].Y, Seen[3].Y));
			const double High = FMath::Min(FMath::Min(Seen[0].Y, Seen[1].Y), FMath::Min(Seen[2].Y, Seen[3].Y));
			const double Under = Low / Canvas->ClipY + 0.01;
			const bool bAround = DroneSim::IsBehindGate(Gate, Game.next_forward != 0, Eye.Location);
			Write(bAround ? FString(bEnglish ? TEXT("Go around") : TEXT("Fais le tour")) : FString::Printf(TEXT("%.0f m"), FVector::Dist(Eye.Location, Center) / 100),
				Middle.X / Canvas->ClipX, Under < 0.7 ? Under : FMath::Max(0.2, High / Canvas->ClipY - 0.045), FColor::Cyan, 0.7f);
		}
		return;
	}
	// Hors de l'image : une flèche au bord, du côté où tourner.
	const FVector Local = Eye.Rotation.UnrotateVector(Center - Eye.Location);
	FVector2D Way = FVector2D(Local.Y, -Local.Z).GetSafeNormal();
	Way = Way.IsZero() ? FVector2D(0, 1) : Way;
	const FVector2D Tip(Canvas->ClipX * (0.5 + 0.42 * Way.X), Canvas->ClipY * (0.5 + 0.38 * Way.Y));
	const FVector2D Side(-Way.Y, Way.X);
	const double Size = 0.05 * Canvas->ClipY;
	Line(Tip, Tip - Way * Size + Side * 0.6 * Size);
	Line(Tip, Tip - Way * Size - Side * 0.6 * Size);
	Line(Tip - Way * Size + Side * 0.6 * Size, Tip - Way * Size - Side * 0.6 * Size);
}

/** Chaque temps vient du simulateur : ici, rien n'est mesuré ni additionné. */
void ADroneOsd::DrawLaps(const DsGameState& Game, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	Write(Game.lap_running ? DroneSim::LapText(Game.lap_ns) : FString(Said(TEXT("Passe la ligne"), TEXT("Cross the line"))), 0.05f, 0.05f, FColor::White, 1.5f);
	if (Game.has_delta)
	{
		Write(DroneSim::DeltaText(Game.delta_ns), 0.05f, 0.13f, Game.delta_ns < 0 ? FColor::Green : FColor::Orange);
	}
	auto Time = [&](const TCHAR* Name, uint64 Ns, float Y)
	{
		if (Ns)
		{
			Write(FString(Name) + DroneSim::LapText(Ns), 0.05f, Y, FColor::White, 0.8f);
		}
	};
	Time(Said(TEXT("Dernier  "), TEXT("Last  ")), Game.last_lap_ns, 0.19f);
	Time(Said(TEXT("Meilleur  "), TEXT("Best  ")), Game.best_lap_ns, 0.235f);
	Time(Said(TEXT("3 tours  "), TEXT("3 laps  ")), Game.best_three_ns, 0.28f);
	Time(TEXT("Record  "), Game.record_lap_ns, 0.325f);
}

void ADroneOsd::DrawRace(UDroneSimSubsystem& Sim, const DsGameState& Game)
{
	const FDroneOsdOptions& Osd = Sim.GetOptions().Osd;
	const bool bEnglish = Sim.GetFlightView().bEnglish;
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	const bool bLaps = DroneSim::OsdShows(EDroneOsdItem::Laps, Osd);
	if (bLaps)
	{
		DrawLaps(Game, bEnglish);
	}
	// Imposés : un temps perdu ou non classé se dit toujours.
	if (Game.saved == DS_SAVED_FAILED)
	{
		Write(Said(TEXT("Tours non enregistrés"), TEXT("Laps not saved")), 0.95f, 0.13f, FColor::Yellow, 0.7f);
	}
	if (Game.record_lap_ns != LoggedRecord)
	{
		LoggedRecord = Game.record_lap_ns;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_RECORD affiche=%s"), *DroneSim::LapText(LoggedRecord));
	}
	// Une course contre l'ordinateur n'a jamais de record : le menu l'a déjà dit.
	const bool bRanks = Game.kind != DS_MODE_VERSUS;
	if (bRanks && Game.unranked)
	{
		Write(TEXT("Non classé : ") + Sim.GetUnrankedText(Game.unranked), 0.5f, 0.955f, FColor::Yellow, 0.7f);
	}
	// Course finie : le cadre passerait sur le classement.
	const DsRace* Race = Sim.GetRace();
	if (DroneSim::OsdShows(EDroneOsdItem::Gate, Osd) && !(Race && Race->phase == DS_RACE_OVER))
	{
		DrawNextGate(Game, bEnglish);
	}
	FDroneLap& Lap = Sim.GetLap();
	if (!bLaps || !Lap.Number || FPlatformTime::Seconds() > Lap.ShownUntil)
	{
		return;
	}
	const FString Shown = DroneSim::LapText(Game.last_lap_ns);
	Write(FString::Printf(TEXT("%s %u   %s"), Said(TEXT("Tour"), TEXT("Lap")), Lap.Number, *Shown), 0.5f, 0.19f, FColor::White, 1.5f);
	if (bRanks && Lap.Unranked)
	{
		Write(Said(TEXT("Non classé"), TEXT("Unranked")), 0.5f, 0.27f, FColor::Yellow, 0.8f);
	}
	else if (Game.best_lap_ns == Game.last_lap_ns)
	{
		Write(Said(TEXT("Meilleur tour"), TEXT("Best lap")), 0.5f, 0.27f, FColor::Green, 0.8f);
	}
	if (Game.worst_pass != MAX_uint32)
	{
		Write(FString(Said(TEXT("Le plus de temps perdu : passage "), TEXT("Most time lost: gate "))) + FString::FromInt(Game.worst_pass + 1), 0.5f, 0.315f, FColor::White, 0.7f);
	}
	if (!Lap.bLogged)
	{
		// Le temps de l'événement et celui dessiné arrivent par deux chemins : l'essai les compare.
		Lap.bLogged = true;
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_TOUR numero=%u ns=%llu affiche=%s ecart=%s raisons=%s"), Lap.Number, Lap.Ns, *Shown, Game.has_delta ? *DroneSim::DeltaText(Game.delta_ns) : TEXT("aucun"), *Sim.GetUnrankedText(Lap.Unranked));
	}
}
