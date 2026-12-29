// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTestTools.h"

#if WITH_DEV_AUTOMATION_TESTS

DRONEUI_TEST(FDroneUiVersusTest, "DroneUi.Course")

/** Nombre et niveau se choisissent et se retrouvent ; la revanche repart avec les mêmes. */
bool FDroneUiVersusTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->bVersus = Fake->bFlies = true;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	Play({ Accept, Down, Accept, Down, Down, Down, Down });
	// Neuf courses, toutes différentes, après les deux autres modes.
	TSet<FString> Names;
	for (int32 i = 0; i < 11; ++i)
	{
		Names.Add(M.Rows()[4].Value);
		Play({ Right });
	}
	TestTrue(TEXT("onze modes, puis le premier"), Names.Num() == 11 && M.Choice().Mode == EDroneUiMode::TimeTrial);
	Play({ Left, Left, Left });
	TestTrue(TEXT("un bon adversaire"), M.Choice().Mode == EDroneUiMode::Versus && M.Choice().Level == 2 && M.Choice().Rivals == 1);
	Play({ Right });
	TestTrue(TEXT("sans record, et dit"), M.Rows()[4].Value.Contains(TEXT("2 × bon")) && M.Verdict().Name == TEXT("Course"));

	// Dit avant le vol, avec les cartes ou les drones qui conviennent ; les autres modes restent possibles.
	Fake->Untraced = { M.Choice().Map };
	TestTrue(TEXT("carte sans tracé"), M.Verdict().Detail == TEXT("L’ordinateur ne connaît pas cette carte. Choisis : Bando."));
	Fake->Untraced = { M.Choice().Drone };
	const FDroneUiDrone First = Fake->FakeDrones[0];
	FDroneUiDrone& Other = Fake->FakeDrones.Add_GetRef(First);
	Other.Id = TEXT("etherfpv.demo/autre");
	Other.Name = TEXT("Autre");
	TestTrue(TEXT("drone sans tracé"), M.Verdict().Detail == TEXT("L’ordinateur ne vole pas avec ce drone. Choisis : Autre."));
	// Construit à l'atelier : la raison est dite, en course comme en duel, et tient dans l'écran.
	FDroneUiDrone& Built = Fake->FakeDrones.Add_GetRef(First);
	Built.Id = TEXT("local/mon-drone");
	Built.Name = TEXT("Mon drone");
	Fake->Untraced = { First.Id, Built.Id };
	Fake->bDuel = true;
	Fake->FakeDuelMap = M.Choice().Map;
	for (const EDroneUiMode Mode : { EDroneUiMode::Versus, EDroneUiMode::Duel })
	{
		FDroneUiPrefs Mine = M.Prefs();
		Mine.Choice.Drone = Built.Id;
		Mine.Choice.Mode = Mode;
		FDroneUiModel Own(Fake, DroneUiLoadTexts(TEXT("fr")), Mine);
		DroneUiToPreFlight(Own);
		const FDroneUiModel::FPair Said = Own.Verdict();
		TestTrue(TEXT("drone de l'atelier : ") + Said.Detail, Own.Choice().Drone == Built.Id && Said.Name == TEXT("Vol impossible") && Said.Detail.Contains(TEXT("atelier")) && Said.Detail.EndsWith(TEXT("Autre.")));
	}
	Fake->bDuel = false;
	Fake->Untraced = { Fake->FakeMaps[0].Id, Fake->FakeMaps[1].Id };
	TestTrue(TEXT("aucun tracé"), M.Verdict().Detail.Contains(TEXT("aucune carte")));
	Fake->Untraced.Reset();

	FDroneUiPrefs Read;
	TestTrue(TEXT("retrouvé au lancement suivant"), Read.Read(M.Prefs().Write()) && Read.Choice == M.Choice());
	for (const TCHAR* Bad : { TEXT("rivals = \"4\""), TEXT("rivals = \"0\""), TEXT("level = \"expert\"") })
	{
		TestFalse(Bad, FDroneUiPrefs().Read(Bad));
	}

	while (M.Selected() != (int32)EDroneUiRow::Go)
	{
		Play({ Down });
	}
	auto Load = [&]
	{
		for (int32 i = 0; i < 200 && M.Screen() != EDroneUiScreen::Flight; ++i)
		{
			M.Tick(i);
		}
	};
	Play({ Accept });
	Load();
	Fake->bAskPause = true;
	M.Tick(300);
	TestTrue(TEXT("pause"), M.Screen() == EDroneUiScreen::Pause && M.Rows()[1].Label == TEXT("Revanche"));
	Fake->Stuck = FDroneUiMessage{ TEXT("pause.manette"), {} };
	M.Tick(301);
	TestTrue(TEXT("même mot que le bouton"), M.Subtitle().Contains(TEXT("Manette débranchée : Revanche ou Quitter")));
	Fake->Stuck.Reset();
	Play({ Down, Accept });
	TestTrue(TEXT("revanche demandée"), M.IsLoading() && Fake->Flights == 2 && Fake->Flown == M.Choice() && Fake->Flown.Rivals == 2);
	Load();
	TestTrue(TEXT("revanche en vol"), M.Screen() == EDroneUiScreen::Flight);

	// Programme des adversaires disparu : le choix redevient un mode qui existe.
	Fake->bVersus = false;
	FDroneUiModel Without(Fake, DroneUiLoadTexts(TEXT("fr")), M.Prefs());
	TestTrue(TEXT("course absente"), Without.Choice().Mode == EDroneUiMode::Free);
	return true;
}

DRONEUI_TEST(FDroneUiDuelTest, "DroneUi.Duel")

/** Niveau et visée se choisissent et se retrouvent ; un duel impossible se dit avant le vol ; la revanche garde tout. */
bool FDroneUiDuelTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->bVersus = Fake->bDuel = Fake->bFlies = true;
	Fake->FakeDuelMap = Fake->FakeMaps[1].Id;
	// Un duel n'a pas de portique.
	Fake->FakeMaps[1].Gates.Reset();
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	Play({ Accept, Down, Accept, Down, Down, Down, Down });
	TSet<FString> Names;
	for (int32 i = 0; i < 20; ++i)
	{
		Names.Add(M.Rows()[4].Value);
		Play({ Right });
	}
	TestTrue(TEXT("vingt modes différents, puis le premier"), Names.Num() == 20 && M.Choice().Mode == EDroneUiMode::TimeTrial);
	Play({ Left, Left, Left, Left });
	TestTrue(TEXT("moyen, visée fine"), M.Choice().Mode == EDroneUiMode::Duel && M.Choice().Level == 1 && M.Choice().Cone == 2 && M.Rows()[4].Value == TEXT("Duel : moyen, visée fine"));
	TestTrue(TEXT("dégâts réalistes d'office"), M.Choice().Damage == EDroneUiDamage::Realistic);

	TestTrue(TEXT("autre carte : nommée"), M.Verdict().Detail == TEXT("Le duel se joue sur une seule carte : choisis Bando."));
	Play({ Up, Up, Up, Right, Down, Down, Down });
	TestTrue(TEXT("possible, sans record"), M.Choice().Map == Fake->FakeDuelMap && M.Verdict().Name == TEXT("Duel laser") && M.Verdict().Detail.Contains(TEXT("sans record")));
	Fake->Untraced = { M.Choice().Drone };
	TestTrue(TEXT("drone que l'ordinateur ne vole pas"), M.Verdict().Name != TEXT("Duel laser"));
	Fake->Untraced.Reset();
	Play({ Up, Right });
	TestTrue(TEXT("vent"), M.Verdict().Detail.Contains(TEXT("sans vent")));
	Play({ Left, Down });

	FDroneUiPrefs Read;
	// Les dégâts d'office ne s'écrivent pas : c'est le menu suivant qui les retrouve.
	TestTrue(TEXT("lu"), Read.Read(M.Prefs().Write()));
	TestTrue(TEXT("retrouvé au lancement suivant"), FDroneUiModel(Fake, DroneUiLoadTexts(TEXT("fr")), Read).Choice() == M.Choice());
	TestFalse(TEXT("visée abîmée"), FDroneUiPrefs().Read(TEXT("aim = \"large\"")));

	while (M.Selected() != (int32)EDroneUiRow::Go)
	{
		Play({ Down });
	}
	auto Load = [&]
	{
		for (int32 i = 0; i < 200 && M.Screen() != EDroneUiScreen::Flight; ++i)
		{
			M.Tick(i);
		}
	};
	Play({ Accept });
	Load();
	Fake->bAskPause = true;
	M.Tick(300);
	TestTrue(TEXT("pause"), M.Screen() == EDroneUiScreen::Pause && M.Rows()[1].Label == TEXT("Revanche"));
	Play({ Down, Accept });
	TestTrue(TEXT("revanche, mêmes choix"), M.IsLoading() && Fake->Flights == 2 && Fake->Respawns == 0 && Fake->Flown == M.Choice() && Fake->Flown.Mode == EDroneUiMode::Duel && Fake->Flown.Cone == 2);

	Fake->bDuel = false;
	FDroneUiModel Without(Fake, DroneUiLoadTexts(TEXT("fr")), M.Prefs());
	TestTrue(TEXT("duel absent"), Without.Choice().Mode == EDroneUiMode::Free);
	return true;
}

#endif
