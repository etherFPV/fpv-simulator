// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessonFlight.h"

#include "Components/LineBatchComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneGhost.h"
#include "DroneMap.h"
#include "DronePawn.h"
#include "DroneSimConvert.h"
#include "DroneSimSubsystem.h"
#include "DroneSimTexts.h"
#include "Engine/Canvas.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"

TArray<FString> DroneSim::WrapText(const FString& Text, int32 Max)
{
	TArray<FString> Words, Out;
	Text.ParseIntoArrayWS(Words);
	for (const FString& Word : Words)
	{
		if (Out.Num() && Out.Last().Len() + 1 + Word.Len() <= Max)
		{
			Out.Last() += TEXT(" ") + Word;
		}
		else
		{
			Out.Add(Word);
		}
	}
	return Out;
}

TArray<DroneSim::FPersonPart> DroneSim::PersonParts()
{
	const FLinearColor Dark(0.05f, 0.05f, 0.07f), Blue(0.04f, 0.1f, 0.3f), Grey(0.4f, 0.4f, 0.4f);
	return {
		{ TEXT("Cylinder"), FVector(0, -9, 42.5), FVector(13, 13, 85), Dark },
		{ TEXT("Cylinder"), FVector(0, 9, 42.5), FVector(13, 13, 85), Dark },
		{ TEXT("Cube"), FVector(0, 0, 115), FVector(20, 38, 60), Blue },
		{ TEXT("Cylinder"), FVector(0, -24.5, 114), FVector(9, 9, 58), Blue },
		{ TEXT("Cylinder"), FVector(0, 24.5, 114), FVector(9, 9, 58), Blue },
		{ TEXT("Sphere"), FVector(0, 0, 162), FVector(21, 21, 26), Grey },
	};
}

TArray<FVector> DroneSim::ZoneLines(const DsLessonZone& Zone)
{
	TArray<FVector> Out;
	const FVector Center = ToUnreal(Zone.center_m), Half = 100 * FVector(Zone.half_m[0], Zone.half_m[1], Zone.half_m[2]);
	if (Zone.shape == DS_SHAPE_SPHERE)
	{
		// Un cercle par plan.
		constexpr int32 Sides = 48;
		for (int32 Axis = 0; Axis < 3; ++Axis)
		{
			auto Point = [&](int32 i)
			{
				const double Turn = UE_DOUBLE_TWO_PI * i / Sides;
				FVector At = FVector::ZeroVector;
				At[(Axis + 1) % 3] = FMath::Cos(Turn);
				At[(Axis + 2) % 3] = FMath::Sin(Turn);
				return Center + At * Half;
			};
			for (int32 i = 0; i < Sides; ++i)
			{
				Out.Append({ Point(i), Point(i + 1) });
			}
		}
	}
	else if (Zone.shape == DS_SHAPE_BOX)
	{
		// Les douze arêtes : deux coins qui ne diffèrent que d'un axe.
		auto Corner = [&](int32 Bits) { return Center + Half * FVector(Bits & 1 ? 1 : -1, Bits & 2 ? 1 : -1, Bits & 4 ? 1 : -1); };
		for (int32 Bits = 0; Bits < 8; ++Bits)
		{
			for (const int32 Axis : { 1, 2, 4 })
			{
				if (!(Bits & Axis))
				{
					Out.Append({ Corner(Bits), Corner(Bits | Axis) });
				}
			}
		}
	}
	return Out;
}

TStaticArray<FVector2D, 2> DroneSim::StickPlaces(const uint16 (&Channels)[16], uint32 Mode)
{
	auto Part = [&](int32 i) { return FMath::Clamp((double(Channels[i]) - 1500) / 500, -1.0, 1.0); };
	TStaticArray<FVector2D, 2> Out;
	// Roulis à gauche en modes 3 et 4, tangage à gauche en modes 1 et 3.
	const bool bRoll = Mode == 3 || Mode == 4, bPitch = Mode == 1 || Mode == 3;
	Out[0] = FVector2D(Part(bRoll ? 0 : 3), Part(bPitch ? 1 : 2));
	Out[1] = FVector2D(Part(bRoll ? 3 : 0), Part(bPitch ? 2 : 1));
	return Out;
}

/** Un point tous les 25 cm, sur 1 km au plus [supposé]. */
static constexpr double TraceGap = 25;
static constexpr int32 Max = 4000;

void FDroneLessonTrace::Add(bool bInFlying, const FVector& Place)
{
	if (bInFlying && !bFlying)
	{
		Points.Reset();
	}
	bFlying = bInFlying;
	if (bFlying && Points.Num() < Max && (Points.IsEmpty() || FVector::Dist(Points.Last(), Place) >= TraceGap))
	{
		Points.Add(Place);
	}
}

void FDroneLessonTrace::Fill(int32 Count, const FVector& Middle)
{
	Points.Reset();
	constexpr double Radius = 2000, Step = TraceGap / Radius;
	for (int32 i = 0; i < Count; ++i)
	{
		Points.Add(Middle + FVector(Radius * FMath::Cos(i * Step), Radius * FMath::Sin(i * Step), 0.25 * i));
	}
}

bool FDroneTraceView::Update(int32 InPoints, const FVector& InEye, double InCmPerPixel)
{
	const bool bMoved = FVector::Dist(Eye, InEye) > 100 || !FMath::IsNearlyEqual(CmPerPixel, InCmPerPixel);
	if (Points == InPoints && (!Points || !bMoved))
	{
		return false;
	}
	*this = { InPoints, InEye, InCmPerPixel };
	return true;
}

void FDroneLessonFlight::Handle(DsSession* Session, const DsEvent& Event)
{
	if (Event.kind == DS_EVENT_GAME && Event.object == DS_GAME_LESSON_STEP)
	{
		// Le conseil reste lisible au départ, jusqu'au décollage.
		End.Reset();
	}
	else if (Event.kind == DS_EVENT_GAME && Event.object == DS_GAME_LESSON_END)
	{
		End.Emplace();
		End->bSuccess = Event.data[0] == DS_OUTCOME_SUCCESS;
		End->bPerson = Event.data[0] == DS_OUTCOME_PERSON;
		End->bAdvice = Event.data[1] > 0;
		End->Seen = int32(Event.data[2]);
		End->Of = int32(Event.data[3]);
		ReadAdvice(Session);
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LECON fin=%.0f conseil=%s vu=%d/%d"), Event.data[0], *End->AdviceFr, End->Seen, End->Of);
	}
	else if (Event.kind == DS_EVENT_GAME && Event.object == DS_GAME_LESSON_PERSON)
	{
		// L'essai est déjà fini, ou n'a pas commencé : son résultat gardé ne change pas.
		if (!End)
		{
			End.Emplace();
		}
		End->bSuccess = End->bAdvice = false;
		End->bPerson = true;
		ReadAdvice(Session);
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LECON personne touchee apres l'essai conseil=%s"), *End->AdviceFr);
	}
	else if (Event.kind == DS_EVENT_RECORD && Event.object == DS_RECORD_TRY && End)
	{
		End->Saved = FDroneLessonProgress{ int32(Event.data[0]), int32(Event.data[1]), int32(Event.data[2]), Event.data[3] > 0 };
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LECON reussites=%.0f/%.0f total=%.0f terminee=%.0f"), Event.data[0], Event.data[1], Event.data[2], Event.data[3]);
	}
}

void FDroneLessonFlight::ReadAdvice(DsSession* Session)
{
	DsText Text = {};
	if (DroneSim::Api()->get_game_text(Session, DS_TEXT_ADVICE, &Text) == DS_OK)
	{
		End->AdviceFr = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text.fr));
		End->AdviceEn = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text.en));
	}
}

FString FDroneLessonFlight::PersonLine(const double (&Place)[3], bool bEnglish) const
{
	if (Person.shape == DS_SHAPE_NONE)
	{
		return {};
	}
	const double Far = FMath::Sqrt(FMath::Square(Place[0] - Person.center_m[0]) + FMath::Square(Place[1] - Person.center_m[1]));
	return DroneSim::Said(TEXT("lecon.personne"), bEnglish, { { TEXT("distance"), FString::FromInt(FMath::FloorToInt32(Far)) } });
}

void FDroneLessonFlight::Update(DsSession* Session, const DsGameState& Game, const DsSeatState& State)
{
	bFlying = Game.lesson_step != MAX_uint32;
	bWrongFlight = Game.wrong_flight != 0;
	bLandFirst = Game.lesson_land != 0;
	bAngleNow = State.angle_mode != 0;
	Trace.Add(bFlying, DroneSim::ToUnreal(State.position_m));
	Steps = Game.lesson_steps;
	if (Read == Game.lesson_step)
	{
		return;
	}
	DsText Text = {};
	if (DroneSim::Api()->get_game_text(Session, DS_TEXT_STEP, &Text) == DS_OK && DroneSim::Api()->get_lesson_zone(Session, &Zone) == DS_OK)
	{
		if (DroneSim::Api()->get_lesson_person(Session, &Person) != DS_OK)
		{
			Person = {};
		}
		Read = Game.lesson_step;
		StepFr = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text.fr));
		StepEn = UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text.en));
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LECON etape=%d consigne=%s"), int32(Game.lesson_step), *StepFr);
	}
}

TArray<FDroneLessonLine> FDroneLessonFlight::Lines(const FString& Refused, bool bEnglish) const
{
	auto Said = [bEnglish](const TCHAR* Key, const DroneSim::FTextValues& Values = {}) { return DroneSim::Said(Key, bEnglish, Values); };
	/** Tient dans l'image à la taille des consignes [supposé]. */
	constexpr int32 Letters = 56;
	constexpr float Top = 0.17f, Space = 0.045f;
	TArray<FDroneLessonLine> Out;
	auto Say = [&](const FString& Text, const FColor& Color, float Size = 0.8f)
	{
		for (const FString& Line : DroneSim::WrapText(Text, Letters))
		{
			Out.Add({ Line, Top + Space * Out.Num(), Color, Size });
		}
	};
	if (End && !bFlying)
	{
		if (End->bSuccess)
		{
			Say(Said(TEXT("lecon.reussi")), FColor::Green, 1);
		}
		else
		{
			Say(bEnglish ? End->AdviceEn : End->AdviceFr, End->bPerson ? FColor::Red : FColor::Yellow, 1);
			if (End->bAdvice && End->Of > 1)
			{
				Say(Said(TEXT("lecon.vu"), { { TEXT("fois"), FString::FromInt(End->Seen) }, { TEXT("essais"), FString::FromInt(End->Of) } }), FColor::White);
			}
		}
		if (End->Saved)
		{
			Say(End->Saved->bDone ? Said(TEXT("lecon.terminee"))
								  : Said(TEXT("lecon.reussites"), { { TEXT("fois"), FString::FromInt(End->Saved->Successes) }, { TEXT("essais"), FString::FromInt(End->Saved->Seen) } }),
				FColor::White);
		}
		// Les manches restent au drone : le choix par défaut est le geste habituel.
		Say(Said(TEXT("lecon.recommencer")), FColor::White);
	}
	else
	{
		const uint32 Rank = bFlying ? Read.Get(0) + 1 : 1;
		Say(Said(TEXT("lecon.etape"), { { TEXT("rang"), FString::FromInt(Rank) }, { TEXT("etapes"), FString::FromInt(Steps) }, { TEXT("consigne"), bEnglish ? StepEn : StepFr } }), FColor::White, 1);
	}
	// Rien ne partira avant : toujours dit.
	if (!Refused.IsEmpty())
	{
		Say(Said(TEXT("lecon.impossible"), { { TEXT("raison"), Refused } }), FColor::Yellow);
	}
	else if (bWrongFlight)
	{
		Say(Said(bAngleNow ? TEXT("lecon.acro") : TEXT("lecon.angle")), FColor::Yellow);
	}
	else if (bLandFirst)
	{
		Say(Said(TEXT("lecon.reposer")), FColor::Yellow);
	}
	return Out;
}

ADroneLessonZone::ADroneLessonZone()
{
	// Ce composant n'a ni collision ni ombre.
	RootComponent = Lines = CreateDefaultSubobject<ULineBatchComponent>(TEXT("Traits"));
	Lines->SetCastShadow(false);
	TraceLines = CreateDefaultSubobject<ULineBatchComponent>(TEXT("Trace"));
	TraceLines->SetupAttachment(RootComponent);
	TraceLines->SetCastShadow(false);
}

void ADroneLessonZone::Follow(const FDroneLessonFlight& Lesson, const FVector& Eye, double CmPerPixel)
{
	Lines->Flush();
	TArray<FBatchedLine> Drawn;
	auto Draw = [&](const FVector& From, const FVector& To, const FLinearColor& Color)
	{
		// Durée nulle : reste jusqu'à `Flush`.
		Drawn.Emplace(From, To, Color, 0.f, 2 * DroneSim::GhostLineWidth(FMath::PointDistToSegment(Eye, From, To), CmPerPixel), SDPG_World);
	};
	// Même couleur que le prochain portique.
	const TArray<FVector> Ends = DroneSim::ZoneLines(Lesson.GetZone());
	for (int32 i = 0; i < Ends.Num(); i += 2)
	{
		Draw(Ends[i], Ends[i + 1], FLinearColor(0, 0.9f, 1));
	}
	Lines->DrawLines(Drawn);
	if (const DsLessonZone& Person = Lesson.GetPerson(); Person.shape != DS_SHAPE_NONE && Body.IsEmpty())
	{
		// Posée une fois : une leçon ne change pas de personne.
		const FVector Feet = DroneSim::ToUnreal(Person.center_m);
		double Top = 0;
		for (const DroneSim::FPersonPart& Part : DroneSim::PersonParts())
		{
			auto* Mesh = NewObject<UStaticMeshComponent>(this);
			Mesh->SetStaticMesh(LoadObject<UStaticMesh>(nullptr, *FString::Printf(TEXT("/Engine/BasicShapes/%s.%s"), Part.Shape, Part.Shape)));
			// Ni choc ni ombre portée sur le drone : la physique de Rust a son propre corps.
			Mesh->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
			DroneSim::Paint(*Mesh, Part.Color);
			Mesh->SetupAttachment(RootComponent);
			Mesh->RegisterComponent();
			Mesh->SetWorldLocation(Feet + Part.Center);
			// Les formes de base font un mètre.
			Mesh->SetWorldScale3D(Part.Size / 100);
			Body.Add(Mesh);
			Top = FMath::Max(Top, Part.Center.Z + Part.Size.Z / 2);
		}
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_PERSONNE x=%.2f y=%.2f z=%.2f haut_cm=%.0f formes=%d"), Person.center_m[0], Person.center_m[1], Person.center_m[2], Top, Body.Num());
	}
	const TConstArrayView<FVector> Trace = Lesson.GetTrace();
	if (!View.Update(Trace.Num(), Eye, CmPerPixel))
	{
		return;
	}
	const double Began = FPlatformTime::Seconds();
	Drawn.Reset();
	TraceLines->Flush();
	for (int32 i = 1; i < Trace.Num(); ++i)
	{
		Draw(Trace[i - 1], Trace[i], FLinearColor(1, 0.6f, 0));
	}
	TraceLines->DrawLines(Drawn);
	if (Trace.Num() >= Max)
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_TRACE_DESSIN points=%d us=%.0f"), Trace.Num(), 1e6 * (FPlatformTime::Seconds() - Began));
	}
}

void ADroneOsd::DrawLesson(UDroneSimSubsystem& Sim, const DsGameState& Game)
{
	// Le menu de pause dit la même chose, au même endroit.
	if (Sim.IsMenu() && Sim.IsPaused() && !Sim.IsResuming())
	{
		return;
	}
	const bool bEnglish = Sim.GetFlightView().bEnglish;
	for (const FDroneLessonLine& Line : Sim.GetLesson().Lines(Sim.GetUnrankedText(Game.lesson_refused), bEnglish))
	{
		Write(Line.Text, 0.5f, Line.Y, Line.Color, Line.Size);
	}
	DrawNextGate(Game, bEnglish);
	const DsSeatState& S = Sim.GetState();
	// Sous la hauteur : les deux se comparent d'un coup d'œil.
	Write(Sim.GetLesson().PersonLine(S.position_m, bEnglish), 0.95f, 0.955f, FColor::White, 0.7f);
	if (!S.has_channels)
	{
		return;
	}
	// Au-dessus des lignes du bas, une manche de chaque côté, comme dans les mains.
	const float Side = 0.14f * Canvas->ClipY, Top = 0.72f * Canvas->ClipY, Dot = 0.012f * Canvas->ClipY, Thin = FMath::Max(1.f, Canvas->ClipY / 600);
	const TStaticArray<FVector2D, 2> Places = DroneSim::StickPlaces(S.channels, Sim.GetRadio().stick_mode);
	for (int32 i = 0; i < 2; ++i)
	{
		const float Left = i ? 0.95f * Canvas->ClipX - Side : 0.05f * Canvas->ClipX;
		const float X = Left + Side * (0.5f + 0.5f * Places[i].X), Y = Top + Side * (0.5f - 0.5f * Places[i].Y);
		DrawRect(FLinearColor(0.01f, 0.02f, 0.05f, 0.5f), Left, Top, Side, Side);
		DrawRect(FLinearColor(1, 1, 1, 0.5f), Left, Top + (Side - Thin) / 2, Side, Thin);
		DrawRect(FLinearColor(1, 1, 1, 0.5f), Left + (Side - Thin) / 2, Top, Thin, Side);
		// Bord noir : visible aussi sur le blanc.
		DrawRect(FLinearColor::Black, X - Dot - Thin, Y - Dot - Thin, 2 * (Dot + Thin), 2 * (Dot + Thin));
		DrawRect(FLinearColor::White, X - Dot, Y - Dot, 2 * Dot, 2 * Dot);
	}
}
