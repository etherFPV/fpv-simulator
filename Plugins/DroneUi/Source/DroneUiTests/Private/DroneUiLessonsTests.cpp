// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTestTools.h"
#include "SDroneUi.h"

#if WITH_DEV_AUTOMATION_TESTS

namespace
{
/** Les menus ouverts sur la liste des leçons, avec le faux simulateur. */
struct FSchool
{
	TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	TSharedPtr<FDroneUiModel> M;
	double Now = 0;

	explicit FSchool(bool bRead = true, const TCHAR* Language = TEXT("fr"))
	{
		Fake->bLessonsRead = bRead;
		Fake->bFlies = true;
		FDroneUiPrefs Prefs;
		Prefs.Language = Language;
		M = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(Language), Prefs);
		using enum EDroneUiAction;
		Do({ Down, Accept });
	}
	void Do(std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction One : Actions)
		{
			M->Do(One, EDroneUiInput::Keyboard);
		}
	}
	void Tick(int32 Count = 1)
	{
		for (int32 i = 0; i < Count; ++i)
		{
			M->Tick(Now += 0.01);
		}
	}
	void Pause()
	{
		Fake->bAskPause = true;
		Tick();
	}
	FString Label(int32 Row) const { return M->Rows()[Row].Label; }
};
}

DRONEUI_TEST(FDroneUiLessonsListTest, "DroneUi.Lecons")

/** L'ordre est conseillé, jamais imposé ; radio et manette ne se mélangent pas. */
bool FDroneUiLessonsListTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	FSchool S(false);
	FDroneUiModel& M = *S.M;
	TArray<FDroneUiLesson>& All = S.Fake->FakeLessons;
	TestTrue(TEXT("lecture dite, rien à choisir"), M.Screen() == EDroneUiScreen::Lessons && M.Rows().IsEmpty() && M.Subtitle() == TEXT("Lecture des leçons."));
	S.Do({ Accept });
	TestEqual(TEXT("valider trop tôt ne fait rien"), S.Fake->Flights, 0);

	S.Fake->bLessonsRead = true;
	All[0].Radio = { 3, 5, 9, true };
	All[0].Gamepad = { 1, 2, 2, false };
	const uint32 Before = M.Revision();
	S.Tick();
	TestTrue(TEXT("réponse montrée sans geste"), M.Revision() != Before && M.Rows().Num() == 5);
	TestEqual(TEXT("la première à faire est choisie"), M.Selected(), 1);
	TestTrue(TEXT("états"), M.Rows()[0].Value == TEXT("terminée") && M.Rows()[1].Value.Contains(TEXT("conseillée")) && !M.Rows()[2].Value.Contains(TEXT("conseillée")));
	TestFalse(TEXT("celle d'avant est finie"), M.Note().Contains(TEXT("Conseil")));
	TestTrue(TEXT("limites toujours dites"), M.Note().Contains(TEXT("effet de sol")) && M.Note().Contains(TEXT("pas encore un drone d’école")));
	S.Do({ Up });
	TestTrue(TEXT("un compte par appareil"), M.Note().Contains(TEXT("Radio : terminée ; Manette : 1/3")));

	S.Do({ Down, Down });
	TestTrue(TEXT("ordre conseillé"), M.Note().Contains(All[1].Name));
	S.Fake->FakeDevice = EDroneUiDevice::None;
	S.Do({ Accept });
	TestTrue(TEXT("sans appareil : dit, aucun vol"), S.Fake->Flights == 0 && M.Subtitle().Contains(TEXT("Branche une radio")));
	S.Fake->FakeDevice = EDroneUiDevice::Radio;
	S.Fake->FakeBetaflight = EDroneUiBetaflight::Missing;
	S.Do({ Accept });
	TestTrue(TEXT("sans Betaflight : dit, aucun vol"), S.Fake->Flights == 0 && M.Subtitle().Contains(TEXT("Betaflight manque")));
	S.Fake->FakeBetaflight = EDroneUiBetaflight::Installed;
	S.Do({ Accept });
	TestTrue(TEXT("mais pas imposé"), S.Fake->FlownLesson == All[2].Id && M.Title() == All[2].Name);
	S.Do({ Back });
	TestTrue(TEXT("chargement annulé"), !S.Fake->Loading && M.Screen() == EDroneUiScreen::Lessons && M.Selected() == 2 && M.Rows().Num() == 5);

	All[2].Problem = TEXT("fichier abîmé");
	All[1].Note = TEXT("Progression abîmée");
	All[1].Radio = { 1, 2, 2, false };
	S.Tick();
	S.Do({ Accept });
	TestTrue(TEXT("refusée : raison dite, aucun vol"), S.Fake->Flights == 1 && M.Subtitle() == TEXT("fichier abîmé") && M.Rows()[2].Value == TEXT("refusée"));
	S.Fake->FakeDevice = EDroneUiDevice::None;
	All[2].Problem.Reset();
	S.Tick();
	S.Do({ Accept });
	TestTrue(TEXT("message montré"), M.Subtitle().Contains(TEXT("Branche une radio")));
	M.Hover(1);
	TestFalse(TEXT("il part avec la souris"), M.Subtitle().Contains(TEXT("Branche une radio")));
	S.Fake->FakeDevice = EDroneUiDevice::Radio;
	All[2].Problem = TEXT("fichier abîmé");
	S.Tick();
	TestTrue(TEXT("note du profil dite"), M.Note().Contains(TEXT("Progression abîmée")) && M.Note().Contains(TEXT("Radio : 1/3")));
	S.Do({ Back });
	TestTrue(TEXT("retour à l'accueil, sur Leçons"), M.Screen() == EDroneUiScreen::Home && M.Selected() == 1);

	const FSchool English(true, TEXT("en"));
	TestTrue(TEXT("anglais"), English.M->Title() == TEXT("Lessons") && English.Label(1) == English.Fake->FakeLessons[1].NameEn && English.M->Subtitle().StartsWith(English.Fake->FakeLessons[0].GoalEn));
	return true;
}

DRONEUI_TEST(FDroneUiLessonsFlightTest, "DroneUi.LeconsVol")

/** Après un essai, « Recommencer » est choisi et le conseil vient de la leçon, avec son compte. */
bool FDroneUiLessonsFlightTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	FSchool S;
	FDroneUiModel& M = *S.M;
	const TArray<FDroneUiLesson>& All = S.Fake->FakeLessons;
	S.Do({ Accept });
	S.Tick(200);
	TestTrue(TEXT("en vol"), M.Screen() == EDroneUiScreen::Flight);
	S.Do({ Accept });
	TestEqual(TEXT("en vol, les menus ne prennent rien"), S.Fake->Respawns, 0);

	S.Pause();
	TestTrue(TEXT("pause pendant un essai : reprendre d'abord"), M.Screen() == EDroneUiScreen::Pause && S.Fake->bPaused && M.Rows().Num() == 3 && S.Label(0) == TEXT("Reprendre"));
	TestTrue(TEXT("but rappelé"), M.Subtitle() == All[0].Goal && M.Note().IsEmpty());
	S.Do({ Accept });
	TestTrue(TEXT("reprise"), !S.Fake->bPaused && M.Screen() == EDroneUiScreen::Flight && S.Fake->Respawns == 0);

	FDroneUiTryEnd End;
	End.Advice = TEXT("Conseil inventé.");
	End.bAdvice = true;
	End.Seen = 2;
	End.Of = 4;
	End.Saved = FDroneUiTries{ 1, 4, 4, false };
	S.Fake->FakeTry = End;
	S.Pause();
	TestTrue(TEXT("conseil et compte"), M.Note().Contains(TEXT("Conseil inventé. Vu dans 2 de tes 4 derniers essais.")) && M.Note().Contains(TEXT("1/3")));
	TestTrue(TEXT("recommencer par défaut"), M.Selected() == 0 && S.Label(0) == TEXT("Recommencer") && S.Label(1) == TEXT("Leçon suivante"));
	S.Do({ Accept });
	TestTrue(TEXT("retour au départ, même vol"), S.Fake->Respawns == 1 && !S.Fake->bPaused && S.Fake->Flights == 1);

	S.Pause();
	S.Do({ Down, Accept });
	TestTrue(TEXT("leçon suivante"), S.Fake->Flights == 2 && S.Fake->FlownLesson == All[1].Id && M.Title() == All[1].Name);
	S.Tick(200);

	// Manette débranchée : plus de reprise possible, même par le retour.
	S.Fake->FakeTry.Reset();
	S.Fake->Stuck = FDroneUiMessage{ TEXT("pause.manette"), {} };
	S.Tick();
	TestTrue(TEXT("raison dite"), M.Screen() == EDroneUiScreen::Pause && M.Subtitle().Contains(TEXT("Manette débranchée")));
	for (const FDroneUiModel::FRow& Row : M.Rows())
	{
		TestFalse(TEXT("sans reprise"), Row.Label == TEXT("Reprendre"));
	}
	S.Do({ Back });
	TestTrue(TEXT("toujours en pause"), S.Fake->bPaused && M.Screen() == EDroneUiScreen::Pause);
	S.Do({ Accept });
	TestTrue(TEXT("recommencer débloque"), M.Screen() == EDroneUiScreen::Flight && S.Fake->Respawns == 2);

	S.Fake->Crash = FDroneUiMessage{ TEXT("refus.texte"), { { TEXT("texte"), TEXT("Betaflight s'est arrêté") } } };
	S.Tick();
	TestTrue(TEXT("arrêt expliqué, dans la liste"), M.Screen() == EDroneUiScreen::Lessons && M.Subtitle().Contains(TEXT("Betaflight s'est arrêté")));
	// Par le vrai écran, puis retour à la liste des leçons.
	auto Told = [&]
	{
		S.Do({ Back });
		auto Go = [&](const TCHAR* Entry)
		{
			while (M.Selected() > 0)
			{
				S.Do({ Up });
			}
			for (int32 i = 0; i + 1 < M.Rows().Num() && S.Label(M.Selected()) != Entry; ++i)
			{
				S.Do({ Down });
			}
			S.Do({ Accept });
		};
		Go(TEXT("Problèmes"));
		TestTrue(TEXT("écran des problèmes"), M.Screen() == EDroneUiScreen::Problems);
		const FString Flight = DroneUiLoadTexts(TEXT("fr")).Get(TEXT("probleme.vol"));
		const bool bFound = M.Rows().ContainsByPredicate([&](const FDroneUiModel::FRow& Row) { return Row.Label == Flight; });
		S.Do({ Back });
		Go(TEXT("Leçons"));
		return bFound;
	};
	TestTrue(TEXT("arrêt noté dans Problèmes"), Told());
	S.Fake->Crash.Reset();
	S.Do({ Accept });
	S.Tick(200);
	TestTrue(TEXT("reparti"), M.Screen() == EDroneUiScreen::Flight);
	S.Pause();
	S.Do({ Up, Accept });
	TestTrue(TEXT("quitté"), M.Screen() == EDroneUiScreen::Lessons);
	TestFalse(TEXT("oublié dès qu'un vol part"), Told());
	return true;
}

DRONEUI_TEST(FDroneUiLessonsPadTest, "DroneUi.LeconsManette")

/** Une manette suffit, par sa croix, ses boutons ou son manche droit, sur le vrai écran. */
bool FDroneUiLessonsPadTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	FSchool S;
	FDroneUiModel& M = *S.M;
	S.Fake->FakeDevice = EDroneUiDevice::Gamepad;
	S.Tick();
	const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, S.M.ToSharedRef());
	auto Press = [&](const FKey& Key, bool bRepeat = false)
	{
		return Ui->OnKeyDown(FGeometry(), FKeyEvent(Key, FModifierKeysState(), 0, bRepeat, 0, 0)).IsEventHandled();
	};
	TestTrue(TEXT("croix vers le bas"), Press(EKeys::Gamepad_DPad_Down) && M.Selected() == 1);
	Press(EKeys::Gamepad_FaceButton_Bottom, true);
	TestEqual(TEXT("un bouton tenu ne lance rien"), S.Fake->Flights, 0);
	Press(EKeys::Gamepad_FaceButton_Bottom);
	TestEqual(TEXT("lancée"), S.Fake->FlownLesson, S.Fake->FakeLessons[1].Id);
	Press(EKeys::Gamepad_FaceButton_Right);
	TestTrue(TEXT("retour"), M.Screen() == EDroneUiScreen::Lessons && M.Rows().Num() == 5);
	// Le manche doit passer par le centre après un changement d'écran.
	M.PadStick(FVector2D(0, 1), 1);
	TestEqual(TEXT("manche encore poussé"), M.Selected(), 1);
	M.PadStick(FVector2D::ZeroVector, 1.1);
	M.PadStick(FVector2D(0, 1), 1.2);
	TestEqual(TEXT("manche vers le haut"), M.Selected(), 0);
	return true;
}

#endif
