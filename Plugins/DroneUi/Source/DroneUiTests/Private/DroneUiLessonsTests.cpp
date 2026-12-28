// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiLessons.h"
#include "DroneUiTestTools.h"
#include "SDroneUiLessons.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
/** Leçons inventées, et un vol qui ne fait que retenir ce qu'on lui demande. */
class FFakeLessons : public IDroneUiLessons
{
public:
	TArray<FDroneUiLesson> List;
	bool bReading = true;
	TArray<FString> Flights;
	TOptional<FDroneUiTryEnd> End;
	TOptional<FDroneUiFlightEvent> Event;
	bool bPaused = false;
	int32 Respawns = 0, Ends = 0;

	FFakeLessons()
	{
		for (int32 i = 1; i <= 3; ++i)
		{
			FDroneUiLesson& One = List.AddDefaulted_GetRef();
			One.Id = FString::Printf(TEXT("lecon-%d"), i);
			One.Name = FString::Printf(TEXT("Leçon %d"), i);
			One.NameEn = FString::Printf(TEXT("Lesson %d"), i);
			One.Goal = FString::Printf(TEXT("But %d."), i);
			One.GoalEn = FString::Printf(TEXT("Goal %d."), i);
			One.Requires = i > 1 ? FString::Printf(TEXT("lecon-%d"), i - 1) : FString();
			One.Flight = EDroneUiFlight::Angle;
			One.Needed = 3;
			One.Last = 5;
		}
	}
	virtual const TArray<FDroneUiLesson>* Lessons() override { return bReading ? nullptr : &List; }
	virtual void Fly(const FDroneUiLesson& Lesson) override { Flights.Add(Lesson.Id); }
	virtual TOptional<FDroneUiTryEnd> LastTry() const override { return End; }
	virtual TOptional<FDroneUiFlightEvent> Poll() override { return Event; }
	virtual void SetPaused(bool bNow) override { bPaused = bNow; }
	virtual void Respawn() override { ++Respawns; }
	virtual void EndFlight() override { ++Ends; }
};

FDroneUiTexts LessonTexts(const TCHAR* Language)
{
	FDroneUiTexts Out = DroneUiLoadTexts(*(FString(TEXT("Lecons/")) + Language));
	// Un arrêt du vol se dit avec les textes des menus.
	Out.Table.Append(DroneUiLoadTexts(Language).Table);
	return Out;
}

using EKind = FDroneUiFlightEvent::EKind;

/** Une image où le vol répond ceci. */
void Answer(FFakeLessons& Fake, FDroneUiLessonsModel& M, EKind Kind, const FDroneUiMessage& Message = {})
{
	Fake.Event = FDroneUiFlightEvent{ Kind, -1, Message };
	M.Tick();
}
}

DRONEUI_TEST(FDroneUiLessonsListTest, "DroneUi.Lecons.Liste")

/** L'ordre est conseillé, jamais imposé ; radio et manette ne se mélangent pas. */
bool FDroneUiLessonsListTest::RunTest(const FString&)
{
	const TSharedRef<FFakeLessons> Fake = MakeShared<FFakeLessons>();
	FDroneUiLessonsModel M(Fake, LessonTexts(TEXT("fr")), false);
	TestTrue(TEXT("lecture dite, rien à choisir"), M.Rows().IsEmpty() && M.Subtitle() == TEXT("Lecture des leçons."));
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("valider trop tôt ne fait rien"), Fake->Flights.IsEmpty());

	Fake->bReading = false;
	Fake->List[0].Radio = { 3, 5, 9, true };
	Fake->List[0].Gamepad = { 1, 2, 2, false };
	const uint32 Before = M.Revision();
	M.Tick();
	TestTrue(TEXT("réponse montrée sans geste"), M.Revision() != Before && M.Rows().Num() == 3);
	TestEqual(TEXT("la première à faire est choisie"), M.Selected(), 1);
	TestEqual(TEXT("un état par appareil"), M.Rows()[0].Value, FString(TEXT("Radio : terminée ; Manette : réussites : 1 sur 3 dans les 5 derniers essais")));
	TestTrue(TEXT("conseillée"), M.Rows()[1].Value.Contains(TEXT("conseillée")) && !M.Rows()[2].Value.Contains(TEXT("conseillée")));
	TestFalse(TEXT("celle d'avant est finie"), M.Subtitle().Contains(TEXT("Conseil")));
	TestTrue(TEXT("limite toujours dite"), M.Limits().Contains(TEXT("effet de sol")));

	M.Do(EDroneUiAction::Down);
	TestTrue(TEXT("ordre conseillé"), M.Subtitle().Contains(TEXT("« Leçon 2 »")));
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("mais pas imposé"), Fake->Flights == TArray<FString>{ TEXT("lecon-3") } && M.Screen() == EDroneUiLessonScreen::Loading);
	M.Do(EDroneUiAction::Back);
	TestTrue(TEXT("chargement annulé"), Fake->Ends == 1 && M.Screen() == EDroneUiLessonScreen::List && M.Selected() == 2);

	Fake->List[2].Problem = TEXT("fichier abîmé");
	M.Tick();
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("refusée : raison dite, aucun vol"), Fake->Flights.Num() == 1 && M.Subtitle() == TEXT("fichier abîmé") && M.Rows()[2].Value == TEXT("refusée"));
	M.Do(EDroneUiAction::Back);
	TestTrue(TEXT("retour à l'accueil"), M.IsClosed());

	FDroneUiLessonsModel English(Fake, LessonTexts(TEXT("en")), true);
	TestTrue(TEXT("anglais"), English.Title() == TEXT("Lessons") && English.Rows()[1].Label == TEXT("Lesson 2") && English.Subtitle().StartsWith(TEXT("Goal 2.")));
	return true;
}

DRONEUI_TEST(FDroneUiLessonsFlightTest, "DroneUi.Lecons.Vol")

/** Après un essai, « Recommencer » est choisi et le conseil vient de la leçon, avec son compte. */
bool FDroneUiLessonsFlightTest::RunTest(const FString&)
{
	const TSharedRef<FFakeLessons> Fake = MakeShared<FFakeLessons>();
	Fake->bReading = false;
	FDroneUiLessonsModel M(Fake, LessonTexts(TEXT("fr")), false);
	M.Do(EDroneUiAction::Accept);
	Answer(*Fake, M, EKind::Loading, { TEXT("chargement.carte"), {} });
	TestEqual(TEXT("chargement dit"), M.Subtitle(), FString(TEXT("Lecture de la carte.")));
	Answer(*Fake, M, EKind::Flying);
	TestTrue(TEXT("en vol"), M.Screen() == EDroneUiLessonScreen::Flight);
	M.Do(EDroneUiAction::Accept);
	TestEqual(TEXT("en vol, les menus ne prennent rien"), Fake->Respawns, 0);

	Answer(*Fake, M, EKind::PauseAsked);
	TestTrue(TEXT("pause pendant un essai : reprendre d'abord"), Fake->bPaused && M.Rows().Num() == 3 && M.Rows()[0].Label == TEXT("Reprendre"));
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("reprise"), !Fake->bPaused && M.Screen() == EDroneUiLessonScreen::Flight && Fake->Respawns == 0);

	Fake->End.Emplace();
	Fake->End->Advice = TEXT("Conseil inventé.");
	Fake->End->bAdvice = true;
	Fake->End->Seen = 2;
	Fake->End->Of = 4;
	Fake->End->Saved = FDroneUiTries{ 1, 4, 4, false };
	Answer(*Fake, M, EKind::PauseAsked);
	TestTrue(TEXT("conseil et compte"), M.Subtitle().Contains(TEXT("Conseil inventé. Vu dans 2 de tes 4 derniers essais.")) && M.Subtitle().Contains(TEXT("réussites : 1 sur 3")));
	TestTrue(TEXT("recommencer par défaut"), M.Selected() == 0 && M.Rows()[0].Label == TEXT("Recommencer") && M.Rows()[1].Label == TEXT("Leçon suivante"));
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("retour au départ, même vol"), Fake->Respawns == 1 && !Fake->bPaused && Fake->Flights.Num() == 1);

	Answer(*Fake, M, EKind::PauseAsked);
	M.Do(EDroneUiAction::Down);
	M.Do(EDroneUiAction::Accept);
	TestTrue(TEXT("leçon suivante"), Fake->Ends == 1 && Fake->Flights.Last() == TEXT("lecon-2") && M.Title() == TEXT("Leçon 2"));
	Answer(*Fake, M, EKind::Flying);

	// Manette débranchée : plus de reprise possible, même par le retour.
	Answer(*Fake, M, EKind::PauseAsked, { TEXT("pause.manette"), {} });
	for (const FDroneUiLessonsModel::FRow& Row : M.Rows())
	{
		TestFalse(TEXT("sans reprise"), Row.Label == TEXT("Reprendre"));
	}
	M.Do(EDroneUiAction::Back);
	TestTrue(TEXT("toujours en pause"), Fake->bPaused && M.Screen() == EDroneUiLessonScreen::Pause);

	Answer(*Fake, M, EKind::Ended, { TEXT("refus.texte"), { { TEXT("texte"), TEXT("Betaflight s'est arrêté") } } });
	TestTrue(TEXT("arrêt expliqué, dans la liste"), M.Screen() == EDroneUiLessonScreen::List && M.Subtitle().Contains(TEXT("Betaflight s'est arrêté")));
	return true;
}

DRONEUI_TEST(FDroneUiLessonsPadTest, "DroneUi.Lecons.Manette")

/** Une manette suffit, par sa croix, ses boutons ou son manche droit, sur le vrai écran ; aucun texte ne manque. */
bool FDroneUiLessonsPadTest::RunTest(const FString&)
{
	const FDroneUiTexts Fr = LessonTexts(TEXT("fr")), En = LessonTexts(TEXT("en"));
	TestTrue(TEXT("mêmes textes dans les deux langues"), Fr.Table.Num() > 0 && FDroneUiTexts::Differences(Fr, En).IsEmpty());
	const TSharedRef<FFakeLessons> Fake = MakeShared<FFakeLessons>();
	Fake->bReading = false;
	const TSharedRef<FDroneUiLessonsModel> M = MakeShared<FDroneUiLessonsModel>(Fake, Fr, false);
	const TSharedRef<SDroneUiLessons> Ui = SNew(SDroneUiLessons, M).Theme(DroneUiStyle::Theme(true));
	auto Press = [&](const FKey& Key, bool bRepeat = false)
	{
		return Ui->OnKeyDown(FGeometry(), FKeyEvent(Key, FModifierKeysState(), 0, bRepeat, 0, 0)).IsEventHandled();
	};
	TestTrue(TEXT("croix vers le bas"), Press(EKeys::Gamepad_DPad_Down) && M->Selected() == 1);
	Press(EKeys::Gamepad_FaceButton_Bottom, true);
	TestTrue(TEXT("un bouton tenu ne lance rien"), Fake->Flights.IsEmpty());
	Press(EKeys::Gamepad_FaceButton_Bottom);
	TestTrue(TEXT("lancée"), Fake->Flights == TArray<FString>{ TEXT("lecon-2") });
	Press(EKeys::Gamepad_FaceButton_Right);
	TestTrue(TEXT("retour"), M->Screen() == EDroneUiLessonScreen::List);
	// Le manche doit passer par le centre après un changement d'écran.
	M->PadStick(FVector2D(0, 1), 0);
	TestEqual(TEXT("manche encore poussé"), M->Selected(), 1);
	M->PadStick(FVector2D::ZeroVector, 0.1);
	M->PadStick(FVector2D(0, 1), 0.2);
	TestEqual(TEXT("manche vers le haut"), M->Selected(), 0);
	return true;
}

#endif
