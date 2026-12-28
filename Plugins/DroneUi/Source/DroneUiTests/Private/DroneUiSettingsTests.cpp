// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Écrans ouverts depuis les réglages : commandes, étalonnage, image et son. */
#include "DroneUiTestTools.h"
#include "HAL/FileManager.h"
#include "Misc/Paths.h"

#if WITH_DEV_AUTOMATION_TESTS
namespace
{
using enum EDroneUiAction;

struct FPilot
{
	TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	TSharedPtr<FDroneUiModel> Menu;
	int32 Saves = 0;
	/** Ce qui est dans le fichier. */
	FDroneUiPrefs Kept;

	explicit FPilot(void (*Setup)(FDroneUiFakeBackend&) = nullptr, const FDroneUiPrefs& Prefs = {})
	{
		if (Setup)
		{
			Setup(*Fake);
		}
		Menu = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(TEXT("fr")), Prefs);
		Menu->OnPrefs = [this](const FDroneUiPrefs& Now) { ++Saves; Kept = Now; return true; };
	}
	FDroneUiModel& M() { return *Menu; }
	void Play(std::initializer_list<EDroneUiAction> Actions, EDroneUiInput From = EDroneUiInput::Keyboard)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M().Do(Action, From);
		}
	}
	/** Depuis l'accueil. */
	void Open(EDroneUiScreen Screen)
	{
		Play({ Down, Down, Down, Down, Accept });
		for (int32 i = 0; i < DroneUiSettings + (int32)Screen - (int32)EDroneUiScreen::Controls; ++i)
		{
			Play({ Down });
		}
		Play({ Accept });
	}
	FString Value() { return M().Rows()[M().Selected()].Value; }
};

void AddPad(FDroneUiFakeBackend& F)
{
	F.FakeControls.Devices.Add({ TEXT("0000:0002:manette"), TEXT("Manette"), true });
}
}

DRONEUI_TEST(FDroneUiOptionsTest, "DroneUi.Options")

/** Image et son : chaque valeur de chaque ligne s'atteint avec haut, bas, valider et retour, puis se garde. */
bool FDroneUiOptionsTest::RunTest(const FString&)
{
	for (const EDroneUiScreen Screen : { EDroneUiScreen::Image, EDroneUiScreen::Sound })
	{
		FPilot P;
		P.Open(Screen);
		TestTrue(TEXT("écran ouvert"), P.M().Screen() == Screen);
		const int32 First = Screen == EDroneUiScreen::Image ? 0 : (int32)EDroneUiOption::General;
		const int32 Above = Screen == EDroneUiScreen::Image ? 3 : 0;
		// Le style, dernière ligne d'Image, a son propre essai plus bas.
		const int32 Rows = P.M().Rows().Num() - Above - (Screen == EDroneUiScreen::Image);
		for (int32 i = 0; i < Above; ++i)
		{
			P.Play({ Down });
		}
		for (int32 Row = 0; Row < Rows; ++Row, P.Play({ Down }))
		{
			const EDroneUiOption Option = EDroneUiOption(First + Row);
			const TArray<int32>& Values = DroneUiOption(Option).Values;
			TSet<FString> Seen;
			P.Play({ Accept });
			const int32 Before = P.Saves;
			for (int32 i = 0; i < Values.Num(); ++i, P.Play({ Down }))
			{
				Seen.Add(P.Value());
				TestEqual(TEXT("vu tout de suite"), P.Fake->FakeOptions[Option], P.M().Prefs().Options[Option]);
			}
			TestEqual(P.M().Rows()[P.M().Selected()].Label, Seen.Num(), Values.Num());
			TestEqual(TEXT("pas enregistré avant d'être gardé"), P.Saves, Before);
			P.Play({ Down, Back });
			TestEqual(TEXT("annulé, dans le jeu aussi"), P.Fake->FakeOptions[Option], DroneUiOption(Option).Default);
			P.Play({ Accept, Down, Accept });
			TestTrue(TEXT("gardé"), P.Saves == Before + 1 && P.M().Prefs().Options[Option] != DroneUiOption(Option).Default);
		}
		if (Screen == EDroneUiScreen::Image)
		{
			const int32 Before = P.Saves;
			TestEqual(TEXT("réaliste par défaut"), P.Value(), FString(TEXT("Réaliste")));
			P.Play({ Accept, Down, Back });
			TestTrue(TEXT("style annulé"), P.Saves == Before && !P.M().Prefs().bManga);
			P.Play({ Accept, Down, Accept });
			TestTrue(TEXT("style gardé"), P.Saves == Before + 1 && P.Kept.bManga && P.Value() == TEXT("Manga"));
		}
		// Relu du fichier : la même chose.
		const FString File = FPaths::CreateTempFilename(*FPaths::ConvertRelativePathToFull(FPaths::ProjectIntermediateDir()), TEXT("options"));
		FDroneUiPrefs Wanted = P.M().Prefs(), Read;
		Wanted.Device = TEXT("1234:5678:Une radio (USB)");
		Wanted.Window = { true, { 1920, 1080 } };
		TestTrue(TEXT("relu"), Wanted.Save(File) && Read.Load(File) == FDroneUiPrefs::EFile::Good && Read == Wanted);
		IFileManager::Get().Delete(*File);
		P.Play({ Back });
		TestTrue(TEXT("retour sur la même ligne des réglages"), P.M().Screen() == EDroneUiScreen::Settings && P.M().Selected() == DroneUiSettings + (int32)Screen - (int32)EDroneUiScreen::Controls);
		P.Play({ Back });
		TestTrue(TEXT("accueil"), P.M().Screen() == EDroneUiScreen::Home);
	}
	return true;
}

DRONEUI_TEST(FDroneUiTrialTest, "DroneUi.ImageRevient")

/** Une fenêtre illisible ne se garde jamais seule. */
bool FDroneUiTrialTest::RunTest(const FString&)
{
	const FDroneUiWindow Old{ true, { 1920, 1080 } }, New{ true, { 1280, 720 } };
	FPilot P;
	P.Open(EDroneUiScreen::Image);
	P.Play({ Down, Down, Accept });
	TestTrue(TEXT("rien à essayer"), P.M().Rows().Num() > 2 && P.Fake->FakeWindow == Old);
	P.Play({ Up, Accept, Down, Back });
	TestEqual(TEXT("définition annulée"), P.Value(), FString(TEXT("1920 × 1080")));
	P.Play({ Right, Down });
	TestTrue(TEXT("pas appliquée avant l'essai"), P.Fake->FakeWindow == Old && P.Saves == 0);
	P.Play({ Accept });
	TestTrue(TEXT("à l'essai"), P.Fake->FakeWindow == New && P.M().Rows().Num() == 2);
	{
		// Quitté maintenant, puis relancé : Unreal rouvre la taille essayée, le jeu remet l'ancienne.
		FPilot Later([](FDroneUiFakeBackend& F) { F.FakeWindow = { true, { 1280, 720 } }; }, P.Kept);
		TestTrue(TEXT("quitté pendant l'essai : l'ancienne au lancement"), Later.Fake->FakeWindow == Old);
	}
	const int32 Before = P.Saves;
	P.M().Tick(100);
	P.M().Tick(114.9);
	TestTrue(TEXT("encore à l'essai à 14,9 s"), P.Fake->FakeWindow == New);
	P.M().Tick(115);
	TestTrue(TEXT("revenue à 15 s, et dit"), P.Fake->FakeWindow == Old && P.M().Subtitle().Contains(TEXT("revenue")));
	TestTrue(TEXT("jamais enregistrée"), P.Saves == Before && P.Kept.Window == Old);

	for (const bool bBack : { true, false })
	{
		P.Play({ Up, Right, Down, Accept });
		TestTrue(TEXT("de nouveau à l'essai"), P.Fake->FakeWindow == New);
		if (bBack)
		{
			P.Play({ Back });
		}
		else
		{
			P.Play({ Down, Accept });
		}
		TestTrue(TEXT("refusée"), P.Fake->FakeWindow == Old && P.Saves == Before && P.M().Screen() == EDroneUiScreen::Image);
	}
	P.Play({ Up, Right, Down, Accept, Accept });
	P.M().Tick(500);
	P.M().Tick(600);
	TestTrue(TEXT("gardée"), P.Fake->FakeWindow == New && P.Saves == Before + 1 && P.Kept.Window == New);
	P.Play({ Up, Left, Down, Accept });
	TestTrue(TEXT("nouvel essai : le choix gardé ne bouge pas"), P.Fake->FakeWindow == Old && P.Kept.Window == New);
	P.Play({ Back });
	// En fenêtre, la plus grande taille proposée remplace une définition absente de la liste.
	P.Fake->FakeWindow = Old;
	P.Play({ Back, Accept, Right, Down });
	TestEqual(TEXT("taille de fenêtre"), P.Value(), FString(TEXT("1600 × 900")));
	return true;
}

DRONEUI_TEST(FDroneUiControlsTest, "DroneUi.Commandes")

/** Choix de l'appareil et réglage des axes ; l'appareil est rendu en quittant l'écran. */
bool FDroneUiControlsTest::RunTest(const FString&)
{
	FPilot P(&AddPad);
	const FString Radio = P.Fake->FakeControls.Devices[0].Key, Pad = P.Fake->FakeControls.Devices[1].Key;
	P.Open(EDroneUiScreen::Controls);
	TestTrue(TEXT("lu à l'ouverture"), P.Fake->bControlsKept);
	TestTrue(TEXT("deux appareils : aucun n'est pris au hasard, et c'est dit"), P.Value() == TEXT("À choisir") && P.M().Subtitle().Contains(TEXT("Plusieurs")));
	P.Play({ Down, Accept });
	TestTrue(TEXT("pas d'étalonnage sans appareil"), P.M().Screen() == EDroneUiScreen::Controls);
	P.Play({ Up, Accept, Down, Back });
	TestTrue(TEXT("choix annulé"), P.M().Prefs().Device.IsEmpty() && !P.Fake->FakeControls.Device());
	P.Play({ Accept, Down, Down, Accept });
	TestTrue(TEXT("manette gardée"), P.M().Prefs().Device == Pad && P.Fake->FakeControls.Device()->Key == Pad);
	TestEqual(TEXT("zone morte de la manette"), P.M().Rows().Num(), 7);

	P.Play({ Down, Down, Down, Accept });
	TestTrue(TEXT("tangage inversé, lui seul"), P.Fake->FakeControls.bInverted[1] && !P.Fake->FakeControls.bInverted[0] && P.Value() == TEXT("Inversé") && !P.M().IsEditing());
	P.Play({ Accept });
	TestFalse(TEXT("remis"), P.Fake->FakeControls.bInverted[1]);
	P.Play({ Down, Down, Down, Accept });
	TestEqual(TEXT("zone morte"), P.Fake->FakeControls.DeadZone, 1);

	// Les manches servent à voir les axes, pas à changer de ligne.
	const int32 Row = P.M().Selected();
	P.Fake->FakeStick = FVector2D(0, 1);
	for (int32 i = 0; i < 100; ++i)
	{
		P.M().PadStick(FVector2D(0, 1), i * 0.05);
		P.M().Tick(i * 0.05);
	}
	TestEqual(TEXT("ligne gardée"), P.M().Selected(), Row);
	P.Fake->FakeStick.Reset();
	const uint32 Revision = P.M().Revision();
	P.M().Tick(6);
	TestEqual(TEXT("rien ne bouge, rien ne se redessine"), P.M().Revision(), Revision);
	P.Fake->FakeControls.Sticks[2] = 45;
	P.M().Tick(6.1);
	TestTrue(TEXT("gaz montrés"), P.M().Revision() != Revision && P.M().Rows()[4].Count.Contains(TEXT("+45")));

	P.Fake->FakeControls.Devices.RemoveAt(1);
	P.Fake->ChooseDevice(Pad);
	P.M().Tick(7);
	TestTrue(TEXT("débranchée : la radio ne la remplace pas"), P.M().Rows().Num() == 6 && P.M().Rows()[0].Value == TEXT("À choisir") && P.M().Prefs().Device == Pad);
	P.Play({ Back });
	TestFalse(TEXT("rendu aux vols"), P.Fake->bControlsKept);

	FDroneUiPrefs Kept;
	Kept.Device = Radio;
	FPilot Later(&AddPad, Kept);
	Later.Open(EDroneUiScreen::Controls);
	TestTrue(TEXT("retrouvé au lancement suivant"), Later.Fake->FakeControls.Device() && Later.Fake->FakeControls.Device()->Key == Radio);
	return true;
}

DRONEUI_TEST(FDroneUiWizardTest, "DroneUi.Assistant")

/** Étalonnage : enregistré à la fin seulement, abandonné à toute étape, et jamais mené par les gestes à apprendre. */
bool FDroneUiWizardTest::RunTest(const FString&)
{
	const int32 Last = (int32)EDroneUiStep::Done;
	auto State = [](FPilot& P) { return P.Fake->FakeControls.Devices[0].State; };
	for (int32 Step = 0; Step <= Last; ++Step)
	{
		FPilot P;
		P.Open(EDroneUiScreen::Controls);
		P.Play({ Down, Accept });
		for (int32 i = 0; i < Step; ++i)
		{
			P.Play({ Accept });
		}
		const FString Where = FString::Printf(TEXT("étape %d : "), Step);
		TestTrue(Where + TEXT("atteinte"), P.M().Screen() == EDroneUiScreen::Wizard && (int32)P.Fake->FakeControls.Step == Step);
		bool bSave = false, bSkip = false;
		for (const FDroneUiModel::FRow& Row : P.M().Rows())
		{
			bSave |= Row.Label == TEXT("Enregistrer");
			bSkip |= Row.Label == TEXT("Passer");
		}
		TestEqual(Where + TEXT("« Enregistrer » à la fin seulement"), bSave, Step == Last);
		TestEqual(Where + TEXT("« Passer » si facultative"), bSkip, Step >= (int32)EDroneUiStep::Angle && Step < Last);
		if (Step < Last)
		{
			for (const EDroneUiInput From : { EDroneUiInput::Radio, EDroneUiInput::Gamepad })
			{
				P.Play({ Accept, Down, Right, Back }, From);
			}
			TestTrue(Where + TEXT("les gestes ne vont pas aux menus"), (int32)P.Fake->FakeControls.Step == Step && P.M().Selected() == 0);
			// Débranché : l'étalonnage reprend au début, et l'écran suit.
			P.Fake->FakeControls.Step = EDroneUiStep::Rest;
			P.Fake->FakeControls.bOptional = false;
			P.Fake->FakeControls.Gesture = 8;
			P.M().Tick(1);
			TestTrue(Where + TEXT("reprise au début, et dit pourquoi"), P.M().Title() == TEXT("Au repos") && P.M().Subtitle().Contains(TEXT("débranché")));
		}
		if (Step % 2)
		{
			P.Play({ Back });
		}
		else
		{
			TestTrue(Where + TEXT("Options abandonne"), P.M().CancelWizard());
		}
		TestTrue(Where + TEXT("abandonné, l'ancien reste"), P.M().Screen() == EDroneUiScreen::Controls && P.Fake->FakeControls.Saves == 0 && State(P) == EDroneUiCalibration::Default);
		TestFalse(TEXT("Options ne fait rien ailleurs"), P.M().CancelWizard());
	}

	FPilot P;
	P.Open(EDroneUiScreen::Controls);
	P.Play({ Down, Accept });
	P.Fake->FakeControls.Gesture = 7;
	P.M().Tick(1);
	TestTrue(TEXT("geste refusé expliqué"), P.M().Subtitle().Contains(TEXT("déjà haut")));
	for (int32 i = 0; i < (int32)EDroneUiStep::Angle; ++i)
	{
		P.Play({ Accept });
	}
	P.Play({ Down, Accept, Down, Accept, Down, Accept });
	TestTrue(TEXT("trois étapes passées"), P.Fake->FakeControls.Step == EDroneUiStep::Done);
	P.Fake->bSaveRefused = true;
	P.Play({ Accept }, EDroneUiInput::Gamepad);
	TestTrue(TEXT("refus dit, rien n'est perdu"), P.M().Screen() == EDroneUiScreen::Wizard && P.M().Subtitle().Contains(TEXT("refuse")) && State(P) == EDroneUiCalibration::Default);
	P.Fake->bSaveRefused = false;
	P.Play({ Accept }, EDroneUiInput::Gamepad);
	TestTrue(TEXT("enregistré, et dit"), P.M().Screen() == EDroneUiScreen::Controls && State(P) == EDroneUiCalibration::Calibrated && P.M().Subtitle().Contains(TEXT("enregistré")));
	return true;
}
#endif
