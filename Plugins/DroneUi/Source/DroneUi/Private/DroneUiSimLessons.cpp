// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiPrefs.h"
#include "DroneUiSimBackend.h"

static FDroneUiTries ForUi(const FDroneLessonProgress& In)
{
	return { In.Successes, In.Seen, In.Total, In.bDone };
}

const TArray<FDroneUiLesson>* FDroneUiSimBackend::Lessons()
{
	const TArray<FDroneLesson>* Found = Sim.ReadLessons();
	if (!Found)
	{
		return nullptr;
	}
	SimLessons.Reset();
	for (const FDroneLesson& One : *Found)
	{
		FDroneUiLesson& New = SimLessons.AddDefaulted_GetRef();
		New.Id = One.Id;
		New.Name = One.TitleFr;
		New.NameEn = One.TitleEn;
		New.Goal = One.GoalFr;
		New.GoalEn = One.GoalEn;
		New.Map = One.Map;
		New.Drone = One.Drone;
		New.Weather = One.Weather;
		New.Requires = One.Requires;
		New.Flight = One.Flight == EDroneLessonFlight::Angle ? EDroneUiFlight::Angle : One.Flight == EDroneLessonFlight::Acro ? EDroneUiFlight::Acro : EDroneUiFlight::Any;
		New.Needed = One.Needed;
		New.Last = One.Last;
		New.Radio = ForUi(One.Radio);
		New.Gamepad = ForUi(One.Gamepad);
		New.Problem = One.Problem;
		New.Unread = One.Unread;
		New.Note = One.Note;
	}
	return &SimLessons;
}

void FDroneUiSimBackend::StartLesson(const FDroneUiLesson& Lesson, const FDroneUiPrefs& Prefs)
{
	Sim.SetOptions(ForFlight(Prefs));
	// Sans dégâts : les règles refusent sinon tout essai. Ni fantôme, ni ambiance au choix.
	Sim.Fly({ Lesson.Drone, Lesson.Map, Lesson.Weather, Lesson.Id, 0 }, { {}, {}, Prefs.bManga, Prefs.Language == TEXT("en") });
}

TOptional<FDroneUiTryEnd> FDroneUiSimBackend::LastTry() const
{
	const FDroneLessonEnd* End = Sim.GetLessonEnd();
	if (!End)
	{
		return {};
	}
	FDroneUiTryEnd Out;
	Out.bSuccess = End->bSuccess;
	Out.Advice = End->AdviceFr;
	Out.AdviceEn = End->AdviceEn;
	Out.bAdvice = End->bAdvice;
	Out.Seen = End->Seen;
	Out.Of = End->Of;
	if (End->Saved)
	{
		Out.Saved = ForUi(*End->Saved);
	}
	return Out;
}
