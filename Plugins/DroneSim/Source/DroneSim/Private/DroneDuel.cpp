// Copyright 2026 etherFPV contributors. Apache-2.0.
// Duel laser contre l'ordinateur, côté jeu. Touches, jauges, temps et angles viennent du simulateur : ici, rien n'est jugé.
#include "DroneDuel.h"

#include "Camera/PlayerCameraManager.h"
#include "DroneOsdRules.h"
#include "DronePawn.h"
#include "DroneRivals.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "Engine/Canvas.h"
#include "GameFramework/PlayerController.h"
#include "HAL/PlatformTime.h"

static const TCHAR* const DuelId = TEXT("etherfpv.base/duel-ordinateur");

EDroneAim DroneSim::AimOf(const DsDuel& Duel)
{
	const DsDuelSeat& Me = Duel.seats[0];
	return Duel.result != DS_RESULT_NONE || Me.is_protected ? EDroneAim::Off
		: Me.reload > 0										? EDroneAim::Reloading
		: Me.gauge > 0										? EDroneAim::Filling
															: EDroneAim::Ready;
}

FString DroneSim::DuelScore(const DsDuel& Duel, bool bEnglish)
{
	// Un point dû à l'inactivité de l'autre se distingue d'une touche.
	auto Points = [bEnglish](const DsDuelSeat& Seat)
	{
		const FString All = FString::FromInt(Seat.points);
		return Seat.idle_points ? All + FString::Printf(TEXT(" (%s %u)"), bEnglish ? TEXT("idle") : TEXT("inactivité"), Seat.idle_points) : All;
	};
	return FString::Printf(TEXT("%s %s - %s %s"), *SeatName(0, 0, bEnglish), *Points(Duel.seats[0]), *Points(Duel.seats[1]), *RivalName(Duel.level, bEnglish));
}

FString DroneSim::DuelClock(uint64 Nanoseconds)
{
	const uint64 Seconds = (Nanoseconds + 999999999) / 1000000000;
	return FString::Printf(TEXT("%llu:%02llu"), Seconds / 60, Seconds % 60);
}

FString DroneSim::DuelNews(const DsEvent& Event, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return FString(bEnglish ? En : Fr); };
	const bool bMe = Event.seat == 0;
	switch (Event.object)
	{
	case DS_DUEL_HIT:
		return bMe ? Said(TEXT("Tu es touché : hélice bridée"), TEXT("You are hit: one propeller is weaker")) : Said(TEXT("Adversaire touché !"), TEXT("Opponent hit!"));
	case DS_DUEL_RESPAWN:
		return bMe ? Said(TEXT("Nouveau drone. Baisse puis lève l'interrupteur"), TEXT("New drone. Lower the switch, then raise it")) : Said(TEXT("L'ordinateur repart avec un nouveau drone"), TEXT("The computer restarts with a new drone"));
	case DS_DUEL_REPAIRED:
		return bMe ? Said(TEXT("Hélices réparées"), TEXT("Propellers repaired")) : Said(TEXT("L'ordinateur a réparé ses hélices"), TEXT("The computer repaired its propellers"));
	case DS_DUEL_IDLE:
		return bMe ? Said(TEXT("Point perdu : tu es resté posé"), TEXT("Point lost: you stayed on the ground")) : Said(TEXT("Point pour toi : l'ordinateur est resté posé"), TEXT("Point for you: the computer stayed on the ground"));
	case DS_DUEL_OVER:
		return Said(TEXT("Duel fini"), TEXT("Duel over"));
	case DS_DUEL_REFUSED:
	{
		const FString Why = Event.data[0] == DS_REFUSED_PRIORITY ? Said(TEXT("cette machine ne donne pas la priorité au vol"), TEXT("this computer gives the flight no priority"))
			: Event.data[0] == DS_REFUSED_BUSY					 ? Said(TEXT("cette machine est trop lente pour deux drones"), TEXT("this computer is too slow for two drones"))
			: Event.data[0] == DS_REFUSED_PLAYER				 ? Said(TEXT("ton drone n'est pas prêt après une minute"), TEXT("your drone is not ready after one minute"))
																 : Said(TEXT("l'adversaire n'a pas démarré"), TEXT("the opponent did not start"));
		return Said(TEXT("Pas de duel : "), TEXT("No duel: ")) + Why;
	}
	default:
		return FString();
	}
}

FString DroneSim::DuelResult(uint32 Result, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return FString(bEnglish ? En : Fr); };
	switch (Result)
	{
	case DS_RESULT_WON:
		return Said(TEXT("GAGNÉ"), TEXT("YOU WIN"));
	case DS_RESULT_LOST:
		return Said(TEXT("PERDU"), TEXT("YOU LOSE"));
	case DS_RESULT_DRAW:
		return Said(TEXT("ÉGALITÉ"), TEXT("DRAW"));
	case DS_RESULT_NO_RESULT:
		return Said(TEXT("SANS RÉSULTAT : ADVERSAIRE EN PANNE"), TEXT("NO RESULT: THE OPPONENT STOPPED"));
	case DS_RESULT_REFUSED:
		return Said(TEXT("VOL LIBRE : PAS DE DUEL"), TEXT("FREE FLIGHT: NO DUEL"));
	default:
		return FString();
	}
}

FString DroneSim::DuelReturn(const DsDuel& Duel, bool bEnglish)
{
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return FString(bEnglish ? En : Fr); };
	const DsDuelSeat& Me = Duel.seats[0];
	if (Duel.result != DS_RESULT_NONE)
	{
		return FString();
	}
	if (Me.respawn_ns > 0)
	{
		return Said(TEXT("Nouveau drone dans "), TEXT("New drone in ")) + DuelClock(Me.respawn_ns);
	}
	// Le simulateur dit quand prévenir, et combien de temps il reste.
	const FString Late = Me.idle_ns > 0 ? Said(TEXT("un point perdu dans "), TEXT("one point lost in ")) + DuelClock(Me.idle_ns) : FString();
	if (Me.fallen)
	{
		return Said(TEXT("Baisse l'interrupteur d'armement : nouveau drone"), TEXT("Lower the arm switch: new drone")) + (Late.IsEmpty() ? Late : TEXT(", ") + Late);
	}
	if (!Late.IsEmpty())
	{
		return Said(TEXT("Décolle : "), TEXT("Take off: ")) + Late;
	}
	return Me.is_protected ? Said(TEXT("Protégé : ni tir ni touche"), TEXT("Protected: no shot, no hit")) : FString();
}

double DroneSim::ClearLabel(const FVector2D& At, TConstArrayView<FVector> Bands)
{
	/** Hauteur d'une étiquette, en part d'écran [supposé]. */
	constexpr double Tall = 0.03;
	double Y = At.Y;
	for (const FVector& Band : Bands)
	{
		if (FMath::Abs(At.X - 0.5) < Band.Z && Y < Band.Y && Y + Tall > Band.X)
		{
			Y = Band.Y;
		}
	}
	return Y;
}

FVector2D DroneSim::OnCircle(const FVector2D& Center, double Radius, double Bearing)
{
	return Center + Radius * FVector2D(FMath::Sin(Bearing), -FMath::Cos(Bearing));
}

FString UDroneSimSubsystem::DuelMap() const
{
	DsModeInfo Info = {};
	const bool bRead = Catalog && DroneSim::Api()->mode_info(Catalog, TCHAR_TO_UTF8(DuelId), &Info, nullptr, 0) == DS_OK;
	return bRead ? FString(UTF8_TO_TCHAR(reinterpret_cast<const char*>(Info.map))) : FString();
}

void UDroneSimSubsystem::HandleDuel(const DsEvent& Event, const FString& Text)
{
	// Même place à l'écran que les nouvelles d'une course.
	MessageEnd = 0;
	RaceNews = DroneSim::DuelNews(Event, GetFlightView().bEnglish);
	RaceNewsEnd = FPlatformTime::Seconds() + (Event.object == DS_DUEL_HIT ? 1.5 : 5);
	if (Event.object == DS_DUEL_HIT && Event.seat < UE_ARRAY_COUNT(BeamEnd))
	{
		// Seule source du faisceau : un tir manqué n'a pas d'événement, donc pas de faisceau.
		BeamEnd[Event.seat] = FPlatformTime::Seconds() + DroneSim::BeamSeconds;
	}
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DUEL place=%u nouvelle=%llu texte=%s"), Event.seat, Event.object, *Text);
}

bool UDroneSimSubsystem::IsBeaming(uint32 Touched) const
{
	return FPlatformTime::Seconds() < BeamEnd[Touched];
}

void ADroneOsd::DrawDuel(const UDroneSimSubsystem& Sim, const DsDuel& Duel)
{
	const bool bEnglish = Sim.GetFlightView().bEnglish, bDistinct = Sim.GetOptions().Osd.bDistinct;
	auto Said = [bEnglish](const TCHAR* Fr, const TCHAR* En) { return bEnglish ? En : Fr; };
	const DsDuelSeat &Me = Duel.seats[0], &Rival = Duel.seats[1];
	const bool bOver = Duel.result != DS_RESULT_NONE;
	const float Thick = FMath::Max(2.f, Canvas->ClipY / 400);
	// Bord noir : visible sur le béton clair comme sur le ciel.
	auto Line = [&](const FVector2D& A, const FVector2D& B, const FColor& Color, float Wide)
	{
		DrawLine(A.X, A.Y, B.X, B.Y, FLinearColor::Black, Wide + 0.8f * Thick);
		DrawLine(A.X, A.Y, B.X, B.Y, FLinearColor(DroneSim::OsdColor(Color, bDistinct)), Wide);
	};
	/** Part d'un cercle depuis le haut, dans le sens des aiguilles ; en pointillés, un côté sur deux. */
	auto Arc = [&](const FVector2D& Center, double Radius, double Part, const FColor& Color, float Wide, bool bDotted)
	{
		constexpr int32 Sides = 48;
		for (int32 i = 0; i < Sides && i < Part * Sides; i += bDotted ? 2 : 1)
		{
			const double End = FMath::Min(double(i + 1), Part * Sides);
			Line(DroneSim::OnCircle(Center, Radius, UE_TWO_PI * i / Sides), DroneSim::OnCircle(Center, Radius, UE_TWO_PI * End / Sides), Color, Wide);
		}
	};

	const FVector2D Middle(Canvas->ClipX / 2, Canvas->ClipY / 2);
	const double Aim = Duel.cone_in_image * Canvas->ClipX / 2, Gauge = Aim + 4 * Thick;
	// Places prises au milieu de l'écran : nouvelle, viseur avec sa barre, consigne, réparation.
	constexpr double Phrase = 0.2;
	TArray<FVector> Bands;
	const FString News = Sim.GetRaceNews(), Return = bOver || Sim.IsPaused() ? FString() : DroneSim::DuelReturn(Duel, bEnglish);
	if (!News.IsEmpty())
	{
		Bands.Add(FVector(0.31, 0.365, Phrase));
	}
	Bands.Add(FVector(0.5 - (Gauge + 2 * Thick) / Canvas->ClipY, 0.5 + (Gauge + 10 * Thick) / Canvas->ClipY, Gauge / Canvas->ClipX + 0.03));
	if (!Return.IsEmpty())
	{
		Bands.Add(FVector(0.57, 0.63, Phrase));
	}
	if (Me.repair > 0)
	{
		Bands.Add(FVector(0.645, 0.72, Phrase));
	}

	const APlayerController* Player = GetOwningPlayerController();
	auto Seen = [&](const FVector& At, FVector& Out)
	{
		Out = Project(At, false);
		return Out.Z > 0 && Out.X > 0 && Out.Y > 0 && Out.X < Canvas->ClipX && Out.Y < Canvas->ClipY;
	};
	const FVector Eye = Player && Player->PlayerCameraManager ? Player->PlayerCameraManager->GetCameraCacheView().Location : FVector::ZeroVector;
	if (FVector At; Rival.shown && Me.sees && Seen(DroneSim::ToUnreal(Rival.position_m), At))
	{
		// Quatre coins autour de l'adversaire, jamais à travers un mur : le simulateur dit s'il est visible.
		const FVector Center = DroneSim::ToUnreal(Rival.position_m);
		const double Across = 0.75 * 100 * Sim.GetVehicle().diameter_m * Canvas->ClipX / (2 * FMath::Tan(Sim.GetVehicle().camera_fov_rad / 2) * FMath::Max(1.0, FVector::Dist(Eye, Center)));
		const double Half = FMath::Max(0.018 * Canvas->ClipY, Across);
		for (const FVector2D& Way : { FVector2D(-1, -1), FVector2D(1, -1), FVector2D(1, 1), FVector2D(-1, 1) })
		{
			const FVector2D Corner = FVector2D(At) + Half * Way;
			Line(Corner, Corner - FVector2D(0.5 * Half * Way.X, 0), DroneSim::RivalColor(1), Thick);
			Line(Corner, Corner - FVector2D(0, 0.5 * Half * Way.Y), DroneSim::RivalColor(1), Thick);
		}
		const double Y = DroneSim::ClearLabel(FVector2D(At.X / Canvas->ClipX, (At.Y + Half) / Canvas->ClipY + 0.005), Bands);
		Write(FString::Printf(TEXT("%.0f m"), FVector::Dist(Eye, Center) / 100), At.X / Canvas->ClipX, Y, DroneSim::RivalColor(1), 0.6f);
		// Un stand s'écrit sous la distance, pas dessus.
		Bands.Add(FVector(Y, Y + 0.035, FMath::Abs(At.X / Canvas->ClipX - 0.5) + 0.04));
		Bands.Sort([](const FVector& A, const FVector& B) { return A.X < B.X; });
	}
	for (const DsStand& Stand : Duel.stands)
	{
		if (FVector At; !bOver && Seen(DroneSim::ToUnreal(Stand.center_m), At))
		{
			Write(FString(Said(TEXT("Stand"), TEXT("Repair pad"))) + (Stand.rest_ns ? TEXT("  ") + DroneSim::DuelClock(Stand.rest_ns) : FString()), At.X / Canvas->ClipX, DroneSim::ClearLabel(FVector2D(At.X, At.Y) / FVector2D(Canvas->ClipX, Canvas->ClipY), Bands), Stand.rest_ns ? FColor(170, 170, 170) : FColor::Cyan, 0.55f);
		}
	}

	if (!bOver)
	{
		const EDroneAim State = DroneSim::AimOf(Duel);
		Arc(Middle, Aim, 1, FColor::White, 0.7f * Thick, State == EDroneAim::Off || State == EDroneAim::Reloading);
		if (State == EDroneAim::Filling)
		{
			Arc(Middle, Gauge, Me.gauge, FColor::Yellow, 2 * Thick, false);
		}
		else if (State == EDroneAim::Reloading)
		{
			const FVector2D From = Middle + FVector2D(-Aim, Gauge + 6 * Thick);
			Line(From, From + FVector2D(2 * Aim * Me.reload, 0), FColor(170, 170, 170), 1.5f * Thick);
		}
	}
	if (Sim.IsBeaming(1))
	{
		// Touche donnée : quatre traits verts en croix autour du cercle, avec le faisceau et la phrase.
		for (int32 i = 0; i < 4; ++i)
		{
			const double Way = UE_PI * (0.25 + 0.5 * i);
			Line(DroneSim::OnCircle(Middle, Gauge + 3 * Thick, Way), DroneSim::OnCircle(Middle, Gauge + 14 * Thick, Way), FColor::Green, 2.5f * Thick);
		}
	}
	if (Me.shot && !bOver)
	{
		// Touche subie : une flèche pleine vers celui qui a tiré, loin du viseur.
		const double Far = 0.24 * Canvas->ClipY, Size = 0.05 * Canvas->ClipY;
		const FVector2D Tip = DroneSim::OnCircle(Middle, Far + Size, Me.shot_bearing_rad), Foot = DroneSim::OnCircle(Middle, Far, Me.shot_bearing_rad);
		const FVector2D Way = (Tip - Foot).GetSafeNormal(), Side(-Way.Y, Way.X);
		// Tout le bord noir d'abord : trait par trait, il rayerait la flèche.
		for (const bool bEdge : { true, false })
		{
			for (int32 i = -4; i <= 4; ++i)
			{
				const FVector2D From = Foot + 0.15 * i * Size * Side;
				DrawLine(From.X, From.Y, Tip.X, Tip.Y, bEdge ? FLinearColor::Black : FLinearColor(DroneSim::OsdColor(FColor::Red, bDistinct)), (bEdge ? 4.5f : 3.f) * Thick);
			}
		}
	}

	if (bOver)
	{
		Write(DroneSim::DuelResult(Duel.result, bEnglish), 0.5f, 0.526f, FColor::White, 1.2f);
	}
	// Pendant le duel, en haut ; à la fin, sous le résultat. Un duel refusé n'a pas de points.
	const FString Score = DroneSim::DuelScore(Duel, bEnglish);
	if (Duel.result != DS_RESULT_REFUSED)
	{
		Write(Score, 0.5f, bOver ? 0.59f : 0.1f, FColor::White, bOver ? 1.f : 0.9f);
	}
	if (bOver && !bRaceLogged)
	{
		// Les points du simulateur et la ligne dessinée : l'essai les compare.
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_DUEL_FIN resultat=%u touches=%u/%u inactivite=%u/%u ligne=%s"), Duel.result, Me.score, Rival.score, Me.idle_points, Rival.idle_points, *Score);
	}
	// Remis à zéro pour la revanche.
	bRaceLogged = bOver;
	Write(News, 0.5f, 0.32f, Sim.IsBeaming(1) ? FColor::Green : Me.shot && !bOver ? FColor::Red : FColor::Yellow);
	if (bOver)
	{
		DrawNextStep(Sim, 0.66f);
		return;
	}
	Write(FString::Printf(TEXT("%s   %u %s"), *DroneSim::DuelClock(Duel.left_ns), Duel.touches, Said(TEXT("points pour gagner"), TEXT("points to win"))), 0.5f, 0.15f, FColor::White, 0.7f);

	// Hélices vues de dessus, nez en haut, dans l'ordre de Betaflight : arrière droite, avant droite, arrière gauche, avant gauche.
	static const FVector2D Places[] = { { 1, 1 }, { 1, -1 }, { -1, 1 }, { -1, -1 } };
	const double Arm = 0.022 * Canvas->ClipY;
	const FVector2D Drone(0.09 * Canvas->ClipX, 0.8 * Canvas->ClipY);
	for (int32 i = 0; i < 4; ++i)
	{
		const uint32 Hits = Me.rotor_hits[i];
		const FVector2D Hub = Drone + 1.3 * Arm * Places[i];
		// Couleur et nombre : une hélice intacte n'a pas de chiffre.
		Arc(Hub, 0.9 * Arm, 1, Hits ? FColor::Orange : FColor::White, Thick, false);
		if (Hits)
		{
			Write(FString::FromInt(Hits), Hub.X / Canvas->ClipX, Hub.Y / Canvas->ClipY - 0.014f, FColor::Orange, 0.6f);
		}
	}
	if (Me.repair > 0)
	{
		const FVector2D From = Middle + FVector2D(-0.1 * Canvas->ClipX, 0.2 * Canvas->ClipY);
		Write(Said(TEXT("Réparation : reste posé"), TEXT("Repairing: stay on the pad")), 0.5f, 0.655f, FColor::Cyan, 0.8f);
		Line(From, From + FVector2D(0.2 * Canvas->ClipX * Me.repair, 0), FColor::Cyan, 2 * Thick);
	}
	Write(Return, 0.5f, 0.58f, FColor::Yellow, 0.9f);
}
