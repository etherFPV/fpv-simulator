// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiSimLessons.h"

static FDroneUiTries ForUi(const FDroneLessonProgress& In)
{
	return { In.Successes, In.Seen, In.Total, In.bDone };
}

const TArray<FDroneUiLesson>* FDroneUiSimLessons::Lessons()
{
	const TArray<FDroneLesson>* Found = Sim.ReadLessons();
	if (!Found)
	{
		return nullptr;
	}
	Shown.Reset();
	Choices.Reset();
	for (const FDroneLesson& One : *Found)
	{
		FDroneUiLesson& New = Shown.AddDefaulted_GetRef();
		New.Id = One.Id;
		New.Name = One.TitleFr;
		New.NameEn = One.TitleEn;
		New.Goal = One.GoalFr;
		New.GoalEn = One.GoalEn;
		New.Requires = One.Requires;
		New.Flight = One.Flight == EDroneLessonFlight::Angle ? EDroneUiFlight::Angle : One.Flight == EDroneLessonFlight::Acro ? EDroneUiFlight::Acro : EDroneUiFlight::Any;
		New.Needed = One.Needed;
		New.Last = One.Last;
		New.Radio = ForUi(One.Radio);
		New.Gamepad = ForUi(One.Gamepad);
		New.Problem = One.Problem;
		New.Unread = One.Unread;
		FDroneFlightChoice Choice;
		Choice.Drone = One.Drone;
		Choice.Map = One.Map;
		Choice.Weather = One.Weather;
		Choice.Mode = One.Id;
		// Les règles refusent tout essai avec des dégâts.
		Choice.Damage = 0;
		Choices.Add(One.Id, Choice);
	}
	return &Shown;
}

void FDroneUiSimLessons::Fly(const FDroneUiLesson& Lesson)
{
	if (const FDroneFlightChoice* Choice = Choices.Find(Lesson.Id))
	{
		StartFlight(*Choice);
	}
}

TOptional<FDroneUiTryEnd> FDroneUiSimLessons::LastTry() const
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
