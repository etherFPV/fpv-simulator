// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Écrans ouverts depuis les réglages, et « Problèmes ». */
#include "DroneSimFlight.h"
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

/** Image, son, affichage en vol et accessibilité : chaque valeur de chaque ligne s'atteint avec haut, bas, valider et retour, puis se garde. */
bool FDroneUiOptionsTest::RunTest(const FString&)
{
	for (const EDroneUiScreen Screen : { EDroneUiScreen::Image, EDroneUiScreen::Sound, EDroneUiScreen::Osd, EDroneUiScreen::Access })
	{
		FPilot P;
		P.Open(Screen);
		TestTrue(TEXT("écran ouvert"), P.M().Screen() == Screen);
		const int32 First = Screen == EDroneUiScreen::Image ? 0 : (int32)(Screen == EDroneUiScreen::Sound ? EDroneUiOption::General : Screen == EDroneUiScreen::Osd ? EDroneUiOption::Osd : EDroneUiOption::TextSize);
		const int32 Above = Screen == EDroneUiScreen::Image ? 3 : Screen == EDroneUiScreen::Osd ? 1 : 0;
		const int32 Rows = P.M().Rows().Num() - Above;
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
		// Relu du fichier : la même chose.
		const FString File = FPaths::CreateTempFilename(*FPaths::ConvertRelativePathToFull(FPaths::ProjectIntermediateDir()), TEXT("options"));
		FDroneUiPrefs Wanted = P.M().Prefs(), Read;
		Wanted.Device = TEXT("1234:5678:Une radio (USB)");
		Wanted.Window = { true, { 1920, 1080 } };
		TestTrue(TEXT("relu"), DroneSim::SaveFile(File, Wanted.Write()) && Read.Load(File) == FDroneUiPrefs::EFile::Good && Read == Wanted);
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
	// Le premier geste a enregistré les choix par défaut.
	const int32 Opened = P.Saves;
	P.Play({ Down, Down, Accept });
	TestTrue(TEXT("rien à essayer"), P.M().Rows().Num() > 2 && P.Fake->FakeWindow == Old);
	P.Play({ Up, Accept, Down, Back });
	TestEqual(TEXT("définition annulée"), P.Value(), FString(TEXT("1920 × 1080")));
	P.Play({ Right, Down });
	TestTrue(TEXT("pas appliquée avant l'essai"), P.Fake->FakeWindow == Old && P.Saves == Opened);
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
	TestEqual(TEXT("zone morte de la manette"), P.M().Rows().Num(), 8);

	// Mode de manches : gauche gaz et lacet au départ ; le choix s'enregistre aussitôt et ne touche à rien d'autre.
	P.Play({ Down, Down });
	TestEqual(TEXT("mode de départ"), P.Value(), FString(TEXT("Mode 2 : gaz à gauche")));
	const FDroneUiControls Before = P.Fake->FakeControls;
	P.Play({ Left });
	FDroneUiControls Expected = Before;
	Expected.Mode = 1;
	TestTrue(TEXT("mode 1, seul changé"), P.Fake->FakeControls == Expected && P.Value() == TEXT("Mode 1 : gaz à droite") && !P.M().IsEditing());
	P.Play({ Accept, Accept, Accept, Accept });
	TestEqual(TEXT("quatre modes, en boucle"), P.Fake->FakeControls.Mode, 1);
	P.Play({ Right });
	TestEqual(TEXT("mode 2"), P.Fake->FakeControls.Mode, 2);
	// Roulis, tangage, gaz, lacet : à gauche, ou non.
	const bool Left4[4][4] = { { false, true, false, true }, { false, false, true, true }, { true, true, false, false }, { true, false, true, false } };
	FDroneUiControls Held = P.Fake->FakeControls;
	for (Held.Mode = 1; Held.Mode <= 4; ++Held.Mode)
	{
		for (int32 i = 0; i < 4; ++i)
		{
			TestEqual(FString::Printf(TEXT("mode %d, voie %d"), Held.Mode, i), Held.IsLeft(i), Left4[Held.Mode - 1][i]);
		}
	}
	Held.Devices[Held.Used].Key = TEXT("054c:0ce6:manette");
	TestTrue(TEXT("Triangle en haut, Carré à gauche"), Held.Face(0x133) == 0 && Held.Face(0x134) == 3);
	Held.Devices[Held.Used].Key = TEXT("045e:028e:manette");
	TestTrue(TEXT("type Xbox : X à gauche, Y en haut"), Held.Face(0x133) == 3 && Held.Face(0x134) == 0 && Held.Face(0x13a) == INDEX_NONE);

	P.Play({ Down, Down, Accept });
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
	TestTrue(TEXT("gaz montrés"), P.M().Revision() != Revision && P.M().Rows()[5].Count.Contains(TEXT("+45")));

	FDroneUiControls Bars = P.Fake->FakeControls;
	Bars.bHeld[0] = true;
	TestTrue(TEXT("barres : gaz de 0 à 100, armé, pas en Angle"), Bars.Level(2) == -10 && Bars.Level(4) == 100 && Bars.Level(5) == -100);
	Bars.Sticks[2] = 0;
	TestEqual(TEXT("gaz en bas : barre vide"), Bars.Level(2), -100);

	const FDroneUiPilotDevice Gone = P.Fake->FakeControls.Devices[1];
	TestEqual(TEXT("zone morte : les deux manches"), P.M().ControlsFocus(), FDroneUiControls::Both);
	P.Play({ Up, Up });
	TestEqual(TEXT("sur les gaz"), P.M().ControlsFocus(), 2);
	P.Fake->FakeControls.Devices.RemoveAt(1);
	P.Fake->ChooseDevice(Pad);
	P.M().Tick(6.5);
	TestEqual(TEXT("débranchée : toujours sur les gaz"), P.M().ControlsFocus(), 2);
	P.Fake->FakeControls.Devices.Add(Gone);
	P.Fake->ChooseDevice(Pad);
	P.M().Tick(6.6);
	TestEqual(TEXT("rebranchée : toujours sur les gaz"), P.M().ControlsFocus(), 2);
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

DRONEUI_TEST(FDroneUiDraftTest, "DroneUi.Brouillon")

/** Rien ne part vers Betaflight avant « Appliquer » ; un refus garde le brouillon et dit pourquoi. */
bool FDroneUiDraftTest::RunTest(const FString&)
{
	FPilot P;
	P.Open(EDroneUiScreen::Betaflight);
	FDroneUiTuner& Real = P.Fake->FakeTuner;
	const FDroneUiTuning Old = Real.Now;
	const FString Nothing = P.M().Rows()[2].Value;
	TestTrue(TEXT("réglages du drone choisi"), !P.M().Choice().Drone.IsEmpty() && P.Fake->TunedDrone == P.M().Choice().Drone);

	// Chaque ligne change, et revient.
	for (int32 k = 0; k < 2; ++k)
	{
		P.Play({ Accept });
		for (int32 i = 0; i < P.M().Rows().Num(); ++i, P.Play({ Down }))
		{
			const FString Name = P.M().Rows()[i].Label, Before = P.Value();
			P.Play({ Right });
			TestNotEqual(Name, P.Value(), Before);
			P.Play({ Left });
			TestEqual(Name + TEXT(" : revenue"), P.Value(), Before);
			P.Play({ Accept, Down, Back });
			TestEqual(Name + TEXT(" : annulée"), P.Value(), Before);
		}
		P.Play({ Back, Down });
	}
	TestTrue(TEXT("aucun brouillon"), P.M().Rows()[2].Value == Nothing && Real.Now == Old);

	// Au clavier et à la manette, l'aide dit que gauche et droite changent la valeur ; pas à la radio, où elles valident.
	P.Play({ Up, Up, Accept });
	auto Changes = [&]
	{
		return P.M().Help().ContainsByPredicate([](const FDroneUiModel::FPair& One) { return One.Detail == TEXT("changer"); });
	};
	TestTrue(TEXT("aide au clavier"), Changes());
	for (const EDroneUiInput From : { EDroneUiInput::Gamepad, EDroneUiInput::Radio })
	{
		P.M().Do(Down, From);
		TestEqual(TEXT("aide de l'appareil"), Changes(), From == EDroneUiInput::Gamepad);
	}
	P.Play({ Back, Down, Down });

	// Chaque type nomme et mesure ses nombres comme Betaflight Configurator ; la limite n'est pas la vitesse atteinte.
	P.Play({ Up, Up, Accept });
	auto Numbers = [&]
	{
		TArray<FString> Out;
		for (int32 i = 3; i < P.M().Rows().Num(); ++i)
		{
			Out.Add(P.M().Rows()[i].Label + TEXT(" ") + P.M().Rows()[i].Value);
		}
		return FString::Join(Out, TEXT(", "));
	};
	TestEqual(TEXT("Actual"), Numbers(), FString(TEXT("Sensibilité au centre 400°/s, Vitesse maximale 650°/s, Expo 0,00, Limite 1998°/s")));
	TestTrue(TEXT("vitesse demandée manche à fond : ") + P.M().Subtitle(), P.M().Subtitle().Contains(TEXT("650°/s")));
	P.Play({ Left });
	TestEqual(TEXT("Kiss"), Numbers(), FString(TEXT("RC rate 0,30, Rate 0,65, RC curve 0,00, Limite 1998°/s")));
	P.Play({ Left });
	TestEqual(TEXT("Raceflight"), Numbers(), FString(TEXT("Rate 200°/s, Acro+ 65 %, Expo 0 %, Limite 1998°/s")));
	P.Play({ Right, Right, Back });

	P.Play({ Accept, Accept, Down, Accept });
	TestTrue(TEXT("autre type : préréglage de même force, montré"), P.Value() == TEXT("Quick") && P.M().Rows()[1].Value == TEXT("Normale") && P.M().Rows()[3].Value == TEXT("0,50"));
	P.Play({ Back });
	const FString Pending = P.M().Rows()[2].Value;
	TestTrue(TEXT("brouillon montré, rien d'envoyé"), Pending != Nothing && Real.Now == Old);
	P.Play({ Back });
	TestTrue(TEXT("premier retour : averti"), P.M().Screen() == EDroneUiScreen::Betaflight && P.M().Subtitle().Contains(TEXT("pas appliqués")));
	P.Play({ Down, Back });
	TestTrue(TEXT("averti de nouveau après un autre geste"), P.M().Screen() == EDroneUiScreen::Betaflight);
	P.Play({ Back });
	TestTrue(TEXT("second retour : parti, rien n'a changé"), P.M().Screen() == EDroneUiScreen::Settings && Real.Now == Old && Real.Done == 0 && P.Fake->TunedDrone.IsEmpty());

	// Une valeur réglée hors du jeu, au-delà des limites : montrée, puis refusée en entier.
	Real.Now[DroneUiTune::AngleLimit] = 200;
	P.Play({ Accept });
	TestEqual(TEXT("brouillon abandonné"), P.M().Rows()[2].Value, Nothing);
	P.Play({ Accept, Right, Back, Down, Down, Accept });
	const FString Why = P.M().Subtitle();
	TestTrue(TEXT("refus clair : ") + Why, Why.Contains(TEXT("200")) && Why.Contains(TEXT("10")) && Why.Contains(TEXT("80")));
	TestTrue(TEXT("brouillon intact, rien d'appliqué"), P.M().Rows()[2].Value == Pending && Real.Now[DroneUiTune::Type] == 3);
	P.Play({ Up, Accept, Left, Back, Down, Accept });
	TestTrue(TEXT("corrigé, appliqué en entier"), Real.Now[DroneUiTune::Type] == 4 && Real.Now[DroneUiTune::AngleLimit] == 80 && P.M().Rows()[2].Value == Nothing && P.M().Subtitle().Contains(TEXT("fait")));

	// Changés hors du jeu pendant un brouillon : il repart des valeurs relues, et c'est dit.
	P.Play({ Up, Accept, Down, Right, Back });
	TestNotEqual(TEXT("nouveau brouillon"), P.M().Rows()[2].Value, Nothing);
	Real.Now[DroneUiTune::AngleLimit] = 35;
	Real.Problem = 9;
	P.M().Tick(1);
	TestTrue(TEXT("changements perdus, dits"), P.M().Rows()[2].Value == Nothing && P.M().Subtitle().Contains(TEXT("perdus")));
	P.Play({ Accept });
	TestTrue(TEXT("valeur relue montrée"), P.Value() == P.M().Rows()[0].Value && P.Value().Contains(TEXT("35")));
	P.Play({ Down, Right, Back, Down, Accept });
	TestEqual(TEXT("le changement du dehors survit à « Appliquer »"), Real.Now[DroneUiTune::AngleLimit], 35);
	return true;
}

DRONEUI_TEST(FDroneUiRiskTest, "DroneUi.Risque")

/** Réparer, revenir à l'origine et reprendre une version se tiennent une seconde. */
bool FDroneUiRiskTest::RunTest(const FString&)
{
	FPilot P;
	TOptional<EDroneUiTunerAction>& Asked = P.Fake->TunerAsked;
	double Now = 100;
	auto Hold = [&](double Seconds)
	{
		P.M().Tick(Now);
		P.M().Tick(Now += Seconds);
	};
	P.Open(EDroneUiScreen::Betaflight);
	P.Play({ Down, Down, Down, Down, Down, Accept });
	Hold(0.9);
	TestFalse(TEXT("dit de tenir"), P.M().Rows()[5].Count.IsEmpty());
	P.M().Release();
	Hold(5);
	TestTrue(TEXT("lâché à 0,9 s : rien"), !Asked && P.M().Rows()[5].Count.IsEmpty());
	P.Play({ Accept });
	Hold(0.9);
	P.Play({ Up });
	Hold(5);
	TestFalse(TEXT("autre geste : rien"), Asked.IsSet());
	P.Play({ Accept });
	Hold(1.01);
	TestTrue(TEXT("réparé"), Asked == EDroneUiTunerAction::Repair);
	Asked.Reset();
	Hold(5);
	TestFalse(TEXT("une seule fois"), Asked.IsSet());
	P.Play({ Down, Accept });
	Hold(1.01);
	TestTrue(TEXT("origine"), Asked == EDroneUiTunerAction::Reset);
	Asked.Reset();
	P.Play({ Up, Up, Accept, Accept });
	Hold(1.01);
	TestTrue(TEXT("version reprise"), P.M().Screen() == EDroneUiScreen::Versions && Asked == EDroneUiTunerAction::Restore && P.Fake->TunerValue == 2);
	Asked.Reset();

	// Au manche d'une radio : revenu au centre, c'est lâché.
	for (const bool bLong : { false, true })
	{
		P.Fake->FakeStick = FVector2D::ZeroVector;
		P.M().Tick(Now += 1);
		P.Fake->FakeStick = FVector2D(1, 0);
		Hold(bLong ? 1.01 : 0.9);
		P.Fake->FakeStick = FVector2D::ZeroVector;
		Hold(5);
		TestEqual(TEXT("manche"), Asked.IsSet(), bLong);
	}

	// Aide de Betaflight Configurator : ouverte même si Betaflight travaille ; chaque ligne a son explication, dans les deux langues.
	{
		FPilot Q([](FDroneUiFakeBackend& F) { F.FakeTuner.bBusy = true; });
		Q.Open(EDroneUiScreen::Betaflight);
		TestTrue(TEXT("sur la première ligne, rien à changer"), !Q.M().Help().ContainsByPredicate([](const FDroneUiModel::FPair& One) { return One.Detail == TEXT("changer"); }));
		Q.Play({ Down, Down, Down, Down, Down, Down, Accept });
		TestTrue(TEXT("aide ouverte"), Q.M().Screen() == EDroneUiScreen::Configurator && Q.M().Subtitle().Contains(TEXT("127.0.0.1:5761")) && Q.M().Subtitle().Contains(TEXT("sans pause")));
		const FDroneUiTexts French = DroneUiLoadTexts(TEXT("fr")), English = DroneUiLoadTexts(TEXT("en"));
		TSet<FString> Seen;
		for (int32 i = 0; i < Q.M().Rows().Num(); ++i, Q.Play({ Down }))
		{
			const FString Key = FString::Printf(TEXT("configurator.%d"), i);
			TestTrue(Key, French.Table.Contains(Key) && English.Table.Contains(Key) && English.Table.Contains(Key + TEXT(".detail")) && Q.M().Subtitle() == French.Get(Key + TEXT(".detail")));
			Seen.Add(Q.M().Subtitle());
		}
		TestEqual(TEXT("neuf explications"), Seen.Num(), 9);
		Q.Play({ Back });
		TestTrue(TEXT("retour"), Q.M().Screen() == EDroneUiScreen::Betaflight);
	}

	// Betaflight non isolé : dit à l'ouverture, puis à chaque travail.
	for (const bool bOpen : { false, true })
	{
		FPilot Q;
		Q.Fake->FakeTuner.bOpenNetwork = bOpen;
		Q.Open(EDroneUiScreen::Betaflight);
		const FString Warning = DroneUiLoadTexts(TEXT("fr")).Get(TEXT("betaflight.reseau"));
		TestEqual(TEXT("ports ouverts, à l'ouverture"), Q.M().Subtitle() == Warning, bOpen);
		Q.Play({ Down });
		TestTrue(TEXT("puis l'aide revient"), Q.M().Subtitle() != Warning);
		Q.Fake->FakeTuner.bBusy = true;
		Q.M().Tick(1);
		TestEqual(TEXT("ports ouverts, au travail"), Q.M().Subtitle() == Warning, bOpen);
	}

	// Réglages illisibles : les réglages d'origine restent proposés. Betaflight occupé : rien ne part.
	for (const bool bBusy : { false, true })
	{
		FPilot Q([](FDroneUiFakeBackend& F) { F.FakeTuner.bHasTuning = false; F.FakeTuner.Problem = 6; });
		Q.Fake->FakeTuner.bBusy = bBusy;
		Q.Open(EDroneUiScreen::Betaflight);
		Q.Play({ Accept });
		TestTrue(TEXT("rien à régler"), Q.M().Screen() == EDroneUiScreen::Betaflight);
		Q.Play({ Down, Down, Down, Down, Down, Accept });
		Q.M().Tick(1);
		Q.M().Tick(3);
		TestEqual(TEXT("origine depuis un fichier abîmé"), Q.Fake->TunerAsked.IsSet(), !bBusy);
	}
	return true;
}

DRONEUI_TEST(FDroneUiProblemsTest, "DroneUi.Problemes")

/** Chaque problème dit quoi faire et mène au bon écran, sans rien de la machine dans le texte à copier. */
bool FDroneUiProblemsTest::RunTest(const FString&)
{
	using F = FDroneUiFakeBackend;
	struct FCause
	{
		const TCHAR* Key;
		void (*Setup)(F&);
		EDroneUiScreen Go;
	};
	const FCause Causes[] = {
		{ TEXT("appareil"), [](F& B) { B.FakeDevice = EDroneUiDevice::None; }, EDroneUiScreen::Controls },
		{ TEXT("etalonnage"), [](F& B) { B.bCalibrated = false; }, EDroneUiScreen::Controls },
		{ TEXT("absent"), [](F& B) { B.FakeBetaflight = EDroneUiBetaflight::Missing; }, EDroneUiScreen::Problems },
		{ TEXT("arrete"), [](F& B) { B.FakeBetaflight = EDroneUiBetaflight::Stopped; }, EDroneUiScreen::Betaflight },
		{ TEXT("reglage"), [](F& B) { B.FakeBetaflight = EDroneUiBetaflight::BadSetting; }, EDroneUiScreen::Betaflight },
		{ TEXT("liste"), [](F& B) { B.FakeDrones.Reset(); }, EDroneUiScreen::PreFlight },
		{ TEXT("contenu"), [](F& B) { B.FakeMaps[1].State = EDroneUiContent::Refused; B.FakeMaps[1].Problem = TEXT("/ailleurs/pilote/secret.dsmap abîmé"); }, EDroneUiScreen::PreFlight },
		{ TEXT("betaflight"), nullptr, EDroneUiScreen::Betaflight },
		{ TEXT("vol"), nullptr, EDroneUiScreen::Betaflight },
		{ TEXT("ecriture"), nullptr, EDroneUiScreen::Problems },
	};
	const FDroneUiTexts French = DroneUiLoadTexts(TEXT("fr")), English = DroneUiLoadTexts(TEXT("en"));
	for (const FDroneUiTexts* One : { &French, &English })
	{
		// Le conseil nomme la ligne comme l'écran « Commandes » la nomme.
		const FString Row = One->Get(TEXT("commandes.etalonner")), Advice = One->Get(TEXT("probleme.etalonnage.detail"));
		TestTrue(Advice + TEXT(" : ") + Row, Advice.Contains(Row, ESearchCase::CaseSensitive));
		for (int32 i = 1; i <= 9; ++i)
		{
			TestTrue(TEXT("problème d'appareil expliqué"), One->Table.Contains(FString::Printf(TEXT("commandes.note.%d"), i)));
		}
	}
	const TArray<EDroneUiAction> Path = { Down, Down, Down, Down, Down, Accept };
	auto Show = [&](FPilot& P)
	{
		for (const EDroneUiAction Action : Path)
		{
			P.Play({ Action });
		}
	};
	for (const FCause& Cause : Causes)
	{
		const FString Key = FString(TEXT("probleme.")) + Cause.Key, Name = Cause.Key;
		TestTrue(Name + TEXT(" : textes"), French.Table.Contains(Key) && French.Table.Contains(Key + TEXT(".detail")) && English.Table.Contains(Key) && English.Table.Contains(Key + TEXT(".detail")));
		FPilot P(Cause.Setup);
		if (Name == TEXT("betaflight"))
		{
			P.Fake->FakeTuner.Problem = 10;
			P.Open(EDroneUiScreen::Betaflight);
			P.Play({ Back, Back, Up, Up, Up, Up });
		}
		else if (Name == TEXT("vol"))
		{
			P.Fake->bFlies = true;
			P.Play({ Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down, Accept });
			for (int32 i = 0; i < 200; ++i)
			{
				P.M().Tick(i);
			}
			P.Fake->Crash = FDroneUiMessage{ TEXT("refus.texte"), { { TEXT("texte"), TEXT("/ailleurs/pilote/secret a planté") } } };
			P.M().Tick(200);
			P.Play({ Back, Back });
		}
		else if (Name == TEXT("ecriture"))
		{
			P.M().OnPrefs = [](const FDroneUiPrefs&) { return false; };
			P.Play({ Down, Down, Down, Down, Accept, Right, Back, Up, Up, Up, Up });
		}
		Show(P);
		TestTrue(Name + TEXT(" : seul problème, et le résumé"), P.M().Screen() == EDroneUiScreen::Problems && P.M().Rows().Num() == 2 && P.M().Rows()[0].Label == French.Get(Key) && P.M().Subtitle() == French.Get(Key + TEXT(".detail")));
		P.Play({ Down, Accept });
		const FString& Copied = P.Fake->Copied;
		TestTrue(Name + TEXT(" : copié"), Copied.Contains(French.Get(Key + TEXT(".detail"))));
		TestFalse(Name + TEXT(" : rien de la machine"), Copied.Contains(TEXT("/")) || Copied.Contains(TEXT("secret")) || Copied.Contains(TEXT("pilote")) || Copied.Contains(TEXT("etherfpv.demo")));
		P.Play({ Up, Accept });
		TestTrue(Name + TEXT(" : mène au bon écran"), P.M().Screen() == Cause.Go);
	}
	FPilot P;
	Show(P);
	TestTrue(TEXT("aucun problème"), P.M().Rows().Num() == 1 && P.M().Subtitle().Contains(TEXT("Aucun problème")));
	for (int32 i = 1; i <= 16; ++i)
	{
		TestTrue(TEXT("refus de Betaflight expliqué"), French.Table.Contains(FString::Printf(TEXT("betaflight.probleme.%d"), i)));
	}
	return true;
}
#endif
