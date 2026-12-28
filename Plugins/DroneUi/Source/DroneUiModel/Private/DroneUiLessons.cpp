// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiLessons.h"

FDroneUiLessonsModel::FDroneUiLessonsModel(TSharedRef<IDroneUiBackend> InBackend, const FDroneUiTexts& InTexts, const FDroneUiPrefs& InPrefs)
	: Backend(InBackend), Texts(InTexts), Pilot(InPrefs)
{
	Tick();
}

const FDroneUiLesson* FDroneUiLessonsModel::Find(const FString& Id) const
{
	return Known.FindByPredicate([&](const FDroneUiLesson& One) { return One.Id.Equals(Id, ESearchCase::CaseSensitive); });
}

const FDroneUiLesson* FDroneUiLessonsModel::Advised() const
{
	return Known.FindByPredicate([](const FDroneUiLesson& One) { return !One.IsDone() && One.Problem.IsEmpty(); });
}

const FDroneUiLesson* FDroneUiLessonsModel::Next() const
{
	const FDroneUiLesson* One = Find(Flown);
	const int32 After = One ? int32(One - Known.GetData()) + 1 : Known.Num();
	return Known.IsValidIndex(After) && Known[After].Problem.IsEmpty() ? &Known[After] : nullptr;
}

TArray<EDroneUiLessonRow> FDroneUiLessonsModel::PauseRows() const
{
	using ERow = EDroneUiLessonRow;
	TArray<ERow> Out;
	const bool bEnded = Backend->LastTry().IsSet();
	if (!bEnded && !Stuck)
	{
		Out.Add(ERow::Resume);
	}
	// Essai fini : recommencer passe devant, donc par défaut.
	Out.Add(ERow::Restart);
	if (bEnded && Next())
	{
		Out.Add(ERow::Next);
	}
	if (bEnded && !Stuck)
	{
		Out.Add(ERow::Resume);
	}
	Out.Add(ERow::Leave);
	return Out;
}

int32 FDroneUiLessonsModel::RowCount() const
{
	return Current == EDroneUiLessonScreen::List ? Known.Num() : Current == EDroneUiLessonScreen::Pause ? PauseRows().Num() : 0;
}

void FDroneUiLessonsModel::Open(EDroneUiLessonScreen Screen)
{
	++Changes;
	Current = Screen;
	Chosen = 0;
	if (Screen == EDroneUiLessonScreen::List)
	{
		const FDroneUiLesson* One = Find(Flown);
		One = One ? One : Advised();
		Chosen = One ? int32(One - Known.GetData()) : 0;
	}
}

void FDroneUiLessonsModel::Start(const FDroneUiLesson& Lesson)
{
	Flown = Lesson.Id;
	Notice.Reset();
	Stuck.Reset();
	Backend->StartLesson(Lesson, Pilot);
	Open(EDroneUiLessonScreen::Loading);
}

void FDroneUiLessonsModel::Resume()
{
	Backend->SetPaused(false);
	Open(EDroneUiLessonScreen::Flight);
}

void FDroneUiLessonsModel::Accept()
{
	if (Current == EDroneUiLessonScreen::List && Known.IsValidIndex(Chosen) && Known[Chosen].Problem.IsEmpty())
	{
		const bool bNone = Backend->Device() == EDroneUiDevice::None;
		const bool bMissing = Backend->Betaflight() == EDroneUiBetaflight::Missing;
		if (bNone || bMissing || !Backend->IsCalibrated())
		{
			Notice = FDroneUiMessage{ bNone ? TEXT("refus.appareil") : bMissing ? TEXT("refus.betaflight.absent") : TEXT("refus.etalonnage"), {} };
			++Changes;
			return;
		}
		// Copie : la liste peut être relue pendant le vol.
		Start(FDroneUiLesson(Known[Chosen]));
	}
	else if (Current == EDroneUiLessonScreen::Pause && PauseRows().IsValidIndex(Chosen))
	{
		switch (PauseRows()[Chosen])
		{
		case EDroneUiLessonRow::Restart:
			Backend->Respawn();
			Stuck.Reset();
			[[fallthrough]];
		case EDroneUiLessonRow::Resume:
			Resume();
			break;
		case EDroneUiLessonRow::Next:
		{
			const FDroneUiLesson After = *Next();
			Backend->EndFlight();
			Start(After);
			break;
		}
		case EDroneUiLessonRow::Leave:
			Backend->EndFlight();
			Open(EDroneUiLessonScreen::List);
			break;
		}
	}
}

void FDroneUiLessonsModel::Back()
{
	switch (Current)
	{
	case EDroneUiLessonScreen::List:
		bClosed = true;
		++Changes;
		break;
	case EDroneUiLessonScreen::Loading:
		Backend->EndFlight();
		Notice.Reset();
		Open(EDroneUiLessonScreen::List);
		break;
	case EDroneUiLessonScreen::Pause:
		if (!Stuck)
		{
			Resume();
		}
		break;
	default:
		break;
	}
}

void FDroneUiLessonsModel::Do(EDroneUiAction Action)
{
	if (Current == EDroneUiLessonScreen::Flight)
	{
		return;
	}
	const int32 Count = RowCount();
	if (Action == EDroneUiAction::Accept)
	{
		Accept();
	}
	else if (Action == EDroneUiAction::Back)
	{
		Back();
	}
	else if (Count && (Action == EDroneUiAction::Up || Action == EDroneUiAction::Down))
	{
		++Changes;
		Notice.Reset();
		Chosen = (Chosen + (Action == EDroneUiAction::Down ? 1 : Count - 1)) % Count;
	}
}

void FDroneUiLessonsModel::Notify(const FDroneUiMessage& Message)
{
	++Changes;
	Notice = Message;
}

void FDroneUiLessonsModel::Hover(int32 Row)
{
	if (Row != Chosen && Row >= 0 && Row < RowCount())
	{
		++Changes;
		Notice.Reset();
		Chosen = Row;
	}
}

void FDroneUiLessonsModel::Tick()
{
	// En vol, le disque n'est pas relu : la liste l'est à son retour.
	if (Current == EDroneUiLessonScreen::List)
	{
		if (const TArray<FDroneUiLesson>* Found = Backend->Lessons())
		{
			Known = *Found;
			if (!bKnown)
			{
				bKnown = true;
				Open(EDroneUiLessonScreen::List);
			}
			Chosen = FMath::Clamp(Chosen, 0, FMath::Max(0, Known.Num() - 1));
		}
	}
	else if (const TOptional<FDroneUiFlightEvent> Event = Backend->Poll())
	{
		using EKind = FDroneUiFlightEvent::EKind;
		switch (Event->Kind)
		{
		case EKind::Loading:
			Notice = Event->Message.Key.IsEmpty() ? FDroneUiMessage{ TEXT("chargement.carte"), {} } : Event->Message;
			break;
		case EKind::Flying:
			if (Current == EDroneUiLessonScreen::Loading)
			{
				Notice.Reset();
				Failed = false;
				Open(EDroneUiLessonScreen::Flight);
			}
			break;
		case EKind::PauseAsked:
			if (Current == EDroneUiLessonScreen::Flight)
			{
				Backend->SetPaused(true);
				Open(EDroneUiLessonScreen::Pause);
			}
			if (!Event->Message.Key.IsEmpty())
			{
				Stuck = Event->Message;
			}
			break;
		case EKind::Ended:
			Notice.Reset();
			if (!Event->Message.Key.IsEmpty())
			{
				Notice = Event->Message;
				Failed = true;
			}
			Open(EDroneUiLessonScreen::List);
			break;
		}
	}
	// Une ligne a pu disparaître : la radio débranchée pendant la pause, par exemple.
	Chosen = FMath::Clamp(Chosen, 0, FMath::Max(0, RowCount() - 1));
	FString Now = Title() + TEXT("\n") + Subtitle() + TEXT("\n") + Note();
	for (const FRow& Row : Rows())
	{
		Now += TEXT("\n") + Row.Label + TEXT("\t") + Row.Value;
	}
	if (Now != Seen)
	{
		Seen = MoveTemp(Now);
		++Changes;
	}
}

FString FDroneUiLessonsModel::Tries(const FDroneUiTries& One, const FDroneUiLesson& Lesson) const
{
	return One.bDone ? Texts.Get(TEXT("lecon.terminee"))
					 : Texts.Get(TEXT("lecon.reussites"), { { TEXT("n"), LexToString(One.Successes) }, { TEXT("but"), LexToString(Lesson.Needed) }, { TEXT("derniers"), LexToString(Lesson.Last) } });
}

FString FDroneUiLessonsModel::State(const FDroneUiLesson& Lesson) const
{
	if (!Lesson.Problem.IsEmpty())
	{
		return Texts.Get(TEXT("lecon.refusee"));
	}
	if (!Lesson.Unread.IsEmpty())
	{
		return Texts.Get(TEXT("lecon.illisible"));
	}
	if (Lesson.IsDone())
	{
		return Texts.Get(TEXT("lecon.terminee"));
	}
	return Texts.Get(Lesson.Radio.Total + Lesson.Gamepad.Total > 0 ? TEXT("lecon.en_cours") : &Lesson == Advised() ? TEXT("lecon.conseillee") : TEXT("lecon.a_faire"));
}

FString FDroneUiLessonsModel::Note() const
{
	if (Current == EDroneUiLessonScreen::Pause)
	{
		return Result();
	}
	if (Current != EDroneUiLessonScreen::List || !Known.IsValidIndex(Chosen))
	{
		return {};
	}
	const FDroneUiLesson& One = Known[Chosen];
	// Radio et manette n'apprennent pas le même geste : jamais additionnées.
	TArray<FString> Parts, Out;
	for (const auto& [Key, Made] : { TPair<const TCHAR*, const FDroneUiTries*>(TEXT("lecon.radio"), &One.Radio), { TEXT("lecon.manette"), &One.Gamepad } })
	{
		if (Made->Total > 0)
		{
			Parts.Add(Texts.Get(Key, { { TEXT("etat"), Tries(*Made, One) } }));
		}
	}
	const FString& Told = One.Unread.IsEmpty() ? One.Note : One.Unread;
	if (const FDroneUiLesson* First = Find(One.Requires); !Told.IsEmpty())
	{
		Out.Add(Told);
	}
	else if (First && !First->IsDone() && !Parts.Num())
	{
		Out.Add(Texts.Get(TEXT("lecon.avant"), { { TEXT("nom"), Said(First->Name, First->NameEn) } }));
	}
	if (Parts.Num())
	{
		Out.Add(FString::Join(Parts, TEXT(" ; ")));
	}
	Out.Append({ Texts.Get(TEXT("lecon.drone")), Texts.Get(TEXT("lecon.limites")) });
	return FString::Join(Out, TEXT("\n"));
}

FString FDroneUiLessonsModel::Result() const
{
	const TOptional<FDroneUiTryEnd> End = Backend->LastTry();
	const FDroneUiLesson* Lesson = Find(Flown);
	if (!End || !Lesson)
	{
		return {};
	}
	FString Out = End->bSuccess ? Texts.Get(TEXT("lecon.reussie")) : Said(End->Advice, End->AdviceEn);
	if (End->bAdvice && End->Of > 1)
	{
		Out += TEXT(" ") + Texts.Get(TEXT("lecon.vu"), { { TEXT("n"), LexToString(End->Seen) }, { TEXT("sur"), LexToString(End->Of) } });
	}
	if (End->Saved)
	{
		Out += TEXT("\n") + Tries(*End->Saved, *Lesson);
	}
	return Out;
}

FString FDroneUiLessonsModel::Title() const
{
	const FDroneUiLesson* Lesson = Current == EDroneUiLessonScreen::List ? nullptr : Find(Flown);
	return Lesson ? Said(Lesson->Name, Lesson->NameEn) : Texts.Get(TEXT("lecon.titre"));
}

FString FDroneUiLessonsModel::Subtitle() const
{
	if (Current == EDroneUiLessonScreen::Pause)
	{
		const FDroneUiLesson* Lesson = Find(Flown);
		return Stuck ? Texts.Get(Stuck->Key, Stuck->Values) : Lesson ? Said(Lesson->Goal, Lesson->GoalEn) : FString();
	}
	if (Notice)
	{
		return Texts.Get(Notice->Key, Notice->Values);
	}
	if (Current != EDroneUiLessonScreen::List)
	{
		return FString();
	}
	if (!Known.IsValidIndex(Chosen))
	{
		return Texts.Get(bKnown ? TEXT("lecon.aucune") : TEXT("lecon.lecture"));
	}
	const FDroneUiLesson& One = Known[Chosen];
	if (!One.Problem.IsEmpty())
	{
		return One.Problem;
	}
	FString Out = Said(One.Goal, One.GoalEn);
	if (One.Flight != EDroneUiFlight::Any)
	{
		Out += TEXT(" ") + Texts.Get(One.Flight == EDroneUiFlight::Angle ? TEXT("lecon.angle") : TEXT("lecon.acro"));
	}
	return Out;
}

TArray<FDroneUiLessonsModel::FRow> FDroneUiLessonsModel::Rows() const
{
	TArray<FRow> Out;
	if (Current == EDroneUiLessonScreen::List)
	{
		for (const FDroneUiLesson& One : Known)
		{
			Out.Add({ Said(One.Name, One.NameEn), State(One) });
		}
	}
	else if (Current == EDroneUiLessonScreen::Pause)
	{
		static const TCHAR* Keys[] = { TEXT("lecon.reprendre"), TEXT("lecon.recommencer"), TEXT("lecon.suivante"), TEXT("lecon.quitter") };
		for (const EDroneUiLessonRow Row : PauseRows())
		{
			Out.Add({ Texts.Get(Keys[(int32)Row]) });
		}
	}
	return Out;
}
