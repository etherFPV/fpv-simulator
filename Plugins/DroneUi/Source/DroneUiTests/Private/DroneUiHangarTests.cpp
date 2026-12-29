// Copyright 2026 etherFPV contributors. Apache-2.0.
/** « Ton drone », avec le faux jeu. */
#include "DroneUiTestTools.h"

#if WITH_DEV_AUTOMATION_TESTS
namespace
{
	using enum EDroneUiAction;

	struct FHangar
	{
		TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
		TSharedPtr<FDroneUiModel> Menu;

		explicit FHangar(void (*Setup)(FDroneUiFakeBackend&) = nullptr)
		{
			if (Setup)
			{
				Setup(*Fake);
			}
			Menu = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(TEXT("fr")));
			Play({ Accept });
		}
		void Play(std::initializer_list<EDroneUiAction> Actions)
		{
			for (const EDroneUiAction Action : Actions)
			{
				Menu->Do(Action, EDroneUiInput::Keyboard);
			}
		}
		void Press(EDroneUiHangar Row)
		{
			Menu->Hover((int32)Row);
			Play({ Accept });
		}
		FString Value(EDroneUiHangar Row) const { return Menu->Rows()[(int32)Row].Value; }
		bool In(EDroneUiScreen Screen) const { return Menu->Screen() == Screen; }
	};
}

DRONEUI_TEST(FDroneUiHangarTest, "DroneUi.TonDrone")

/** Le drone d'abord ; chaque étape s'ouvre d'ici et y revient, et « Voler maintenant » s'arrête sur celle qui empêche de voler. */
bool FDroneUiHangarTest::RunTest(const FString&)
{
	const TPair<EDroneUiHangar, EDroneUiScreen> Steps[] = { { EDroneUiHangar::Hardware, EDroneUiScreen::Workshop }, { EDroneUiHangar::Betaflight, EDroneUiScreen::Bench }, { EDroneUiHangar::Controls, EDroneUiScreen::Controls } };
	{
		FHangar H;
		TestTrue(TEXT("après l'accueil, avant la carte"), H.In(EDroneUiScreen::Hangar) && H.Menu->Rows().Num() == DroneUiHangarRows && H.Menu->Title() == TEXT("Ton drone"));
		for (const auto& [Row, Screen] : Steps)
		{
			H.Press(Row);
			TestTrue(TEXT("étape ouverte"), H.In(Screen));
			H.Play({ Back });
			TestTrue(TEXT("et retour ici, sur sa ligne"), H.In(EDroneUiScreen::Hangar) && H.Menu->Selected() == (int32)Row);
		}
		H.Press(EDroneUiHangar::Betaflight);
		H.Menu->Hover((int32)EDroneUiBenchRow::Quick);
		H.Play({ Accept, Accept, Back });
		TestTrue(TEXT("réglages rapides, depuis l'établi"), H.In(EDroneUiScreen::Betaflight));
		H.Play({ Back });
		TestTrue(TEXT("même après un écran plus profond"), H.In(EDroneUiScreen::Hangar));
		// La même étape, ouverte des réglages : elle y retourne.
		H.Play({ Back, Down, Down, Down, Down, Accept });
		for (int32 i = 0; i < DroneUiSettings; ++i)
		{
			H.Play({ Down });
		}
		H.Play({ Accept });
		TestTrue(TEXT("Commandes, des réglages"), H.In(EDroneUiScreen::Controls));
		H.Play({ Back });
		TestTrue(TEXT("retour aux réglages"), H.In(EDroneUiScreen::Settings));
	}
	{
		FHangar H;
		H.Press(EDroneUiHangar::Fly);
		TestTrue(TEXT("rien ne manque : la carte"), H.In(EDroneUiScreen::PreFlight));
		H.Play({ Back });
		TestTrue(TEXT("retour au drone"), H.In(EDroneUiScreen::Hangar));
	}
	auto Stops = [&](const TCHAR* What, void (*Setup)(FDroneUiFakeBackend&), EDroneUiScreen Where)
	{
		FHangar H(Setup);
		H.Press(EDroneUiHangar::Fly);
		TestTrue(What, H.In(Where) && H.Fake->Flights == 0);
		H.Play({ Back });
		TestTrue(FString(What) + TEXT(" : retour ici"), H.In(EDroneUiScreen::Hangar));
	};
	Stops(TEXT("aucun appareil"), [](FDroneUiFakeBackend& F) { F.FakeDevice = EDroneUiDevice::None; }, EDroneUiScreen::Controls);
	Stops(TEXT("à étalonner"), [](FDroneUiFakeBackend& F) { F.bCalibrated = false; }, EDroneUiScreen::Controls);
	Stops(TEXT("réglage qui empêche le vol"), [](FDroneUiFakeBackend& F) { F.FakeBetaflight = EDroneUiBetaflight::BadSetting; }, EDroneUiScreen::Betaflight);
	Stops(TEXT("réglages abîmés"), [](FDroneUiFakeBackend& F) { F.FakePrepared = EDroneUiPrepared::Damaged; }, EDroneUiScreen::Betaflight);
	{
		FHangar H;
		H.Fake->FakeDrones.Reset();
		H.Menu->Tick(0);
		for (const EDroneUiHangar Row : { EDroneUiHangar::Fly, EDroneUiHangar::Hardware, EDroneUiHangar::Betaflight })
		{
			H.Press(Row);
			TestTrue(TEXT("drone disparu : rien ne s'ouvre, et c'est dit"), H.In(EDroneUiScreen::Hangar) && H.Menu->Subtitle().Contains(H.Menu->Choice().Drone));
		}
	}
	return true;
}

DRONEUI_TEST(FDroneUiPreparedTest, "DroneUi.Preparation")

/** L'état des réglages suit le drone montré, sans relire le disque à chaque image ; jamais fait ou à revoir se dit, et laisse voler. */
bool FDroneUiPreparedTest::RunTest(const FString&)
{
	FHangar H([](FDroneUiFakeBackend& F) { DroneUiAddWorlds(F); });
	const FString Base = H.Fake->FakeDrones[0].Id, Martian = H.Fake->FakeDrones[1].Id;
	TestTrue(TEXT("prêt"), H.Value(EDroneUiHangar::Betaflight) == TEXT("Prêt") && H.Fake->PreparedAsked == Base + TEXT("|"));
	const int32 Reads = H.Fake->PreparedReads;
	for (int32 i = 0; i < 10; ++i)
	{
		H.Menu->Tick(i);
	}
	TestEqual(TEXT("rien ne change : rien n'est relu"), H.Fake->PreparedReads, Reads);

	H.Fake->FakePrepared = EDroneUiPrepared::Never;
	H.Play({ Right });
	TestTrue(TEXT("autre drone, avec les réglages de son monde"), H.Fake->PreparedAsked == Martian + TEXT("|etherfpv.demo/mars") && H.Value(EDroneUiHangar::Betaflight) == TEXT("Jamais réglé"));
	H.Play({ Left });
	H.Menu->Hover((int32)EDroneUiHangar::Betaflight);
	TestTrue(TEXT("et ce que ça veut dire"), H.Menu->Subtitle().Contains(TEXT("ceux d’origine")));

	// Réglé dans l'écran Betaflight : relu au retour.
	H.Fake->FakePrepared = EDroneUiPrepared::Changed;
	H.Play({ Accept, Back });
	TestTrue(TEXT("matériel changé"), H.Value(EDroneUiHangar::Betaflight) == TEXT("Matériel changé") && H.Menu->Subtitle().Contains(TEXT("autres pièces")));
	H.Press(EDroneUiHangar::Fly);
	TestTrue(TEXT("averti, jamais empêché de voler"), H.In(EDroneUiScreen::PreFlight));

	// Une leçon a son drone et ses réglages : elle ne demande rien de tout cela.
	H.Fake->PreparedAsked.Reset();
	H.Play({ Back, Back, Down, Accept });
	TestTrue(TEXT("leçons ouvertes sans passer par ici"), H.In(EDroneUiScreen::Lessons) && H.Fake->PreparedAsked == Base + TEXT("|"));
	return true;
}

DRONEUI_TEST(FDroneUiFollowTest, "DroneUi.MondeDuDrone")

/** Le monde suit le drone par tous les chemins ; un montage refusé se répare, un monde retiré se dit. */
bool FDroneUiFollowTest::RunTest(const FString&)
{
	FHangar H([](FDroneUiFakeBackend& F) { DroneUiAddWorlds(F); });
	const FString Base = H.Fake->FakeDrones[0].Id;
	// Le drone martien, puis de nouveau celui de la Terre : l'accueil et les réglages suivent, sans passer par une étape.
	H.Play({ Right });
	H.Menu->Hover((int32)EDroneUiHangar::Betaflight);
	H.Play({ Accept, Back });
	TestEqual(TEXT("sur Mars"), H.Menu->Choice().World, FString(TEXT("etherfpv.demo/mars")));
	H.Menu->Hover((int32)EDroneUiHangar::Drone);
	H.Play({ Left, Back });
	TestTrue(TEXT("revenu sur Terre"), H.In(EDroneUiScreen::Home) && H.Menu->Choice().World.IsEmpty() && H.Menu->Choice().Drone == Base);

	// Un montage gardé sur Mars vole sur Terre.
	H.Play({ Accept, Right });
	H.Press(EDroneUiHangar::Hardware);
	H.Play({ Down, Down, Down, Down, Down, Accept });
	for (int32 i = 0; i < 3; ++i)
	{
		H.Play({ Down });
	}
	H.Play({ Accept });
	TestTrue(TEXT("de l'atelier au vol, le monde suit"), H.In(EDroneUiScreen::PreFlight) && H.Menu->Choice().World.IsEmpty() && H.Menu->Choice().Drone.StartsWith(TEXT("local/")));
	H.Play({ Back });

	// Refusé, il se répare à l'atelier, et là seulement.
	FDroneUiDrone& Mine = *H.Fake->FakeDrones.FindByPredicate([&](const FDroneUiDrone& D) { return D.Id == H.Menu->Choice().Drone; });
	Mine.State = EDroneUiContent::Refused;
	Mine.Problem = TEXT("à garder de nouveau");
	H.Press(EDroneUiHangar::Betaflight);
	TestTrue(TEXT("refusé"), H.In(EDroneUiScreen::Hangar));
	H.Press(EDroneUiHangar::Hardware);
	TestTrue(TEXT("mais l'atelier s'ouvre"), H.In(EDroneUiScreen::Workshop));
	H.Play({ Back });
	Mine.State = EDroneUiContent::Available;

	// Monde retiré avec son extension : la raison, jamais des réglages illisibles.
	{
		FHangar Lost([](FDroneUiFakeBackend& F) { DroneUiAddWorlds(F); });
		Lost.Play({ Right });
		Lost.Press(EDroneUiHangar::Betaflight);
		Lost.Play({ Back });
		Lost.Fake->FakeWorlds.Reset();
		Lost.Menu->Tick(0);
		Lost.Press(EDroneUiHangar::Betaflight);
		TestTrue(TEXT("monde retiré, dit"), Lost.In(EDroneUiScreen::Hangar) && Lost.Menu->Subtitle().Contains(TEXT("mars")));
	}
	return true;
}

DRONEUI_TEST(FDroneUiOwnBuildTest, "DroneUi.TonMontage")

/** Un drone livré ne se démonte pas ; le montage gardé depuis « Ton drone » devient le drone du pilote. Depuis l'accueil, il ne le remplace pas. */
bool FDroneUiOwnBuildTest::RunTest(const FString&)
{
	FHangar H;
	TestEqual(TEXT("livré"), H.Value(EDroneUiHangar::Hardware), FString(TEXT("Fixe")));
	H.Menu->Hover((int32)EDroneUiHangar::Hardware);
	TestTrue(TEXT("l'autre drone est nommé"), H.Menu->Subtitle().Contains(TEXT("5 pouces générique")));
	H.Play({ Accept, Down, Down, Down, Down, Down, Accept, Back });
	TestTrue(TEXT("gardé : c'est lui"), H.In(EDroneUiScreen::Hangar) && H.Fake->Keeps == 1 && H.Menu->Choice().Drone.StartsWith(TEXT("local/")) && H.Value(EDroneUiHangar::Hardware) == TEXT("Ton montage"));
	const TArray<FDroneUiModel::FPair> Sheet = H.Menu->Sheet();
	TestTrue(TEXT("fiche : quatre lignes, réalisme dit"), Sheet.Num() == 4 && Sheet[3].Detail == TEXT("Non calé sur un vrai vol"));

	FHangar Q;
	const FString Before = Q.Menu->Choice().Drone;
	Q.Play({ Back, Down, Down, Accept, Down, Down, Down, Down, Down, Accept, Back });
	TestTrue(TEXT("de l'accueil : retour à l'accueil, drone gardé"), Q.In(EDroneUiScreen::Home) && Q.Fake->Keeps == 1 && Q.Menu->Choice().Drone == Before);
	return true;
}
#endif
