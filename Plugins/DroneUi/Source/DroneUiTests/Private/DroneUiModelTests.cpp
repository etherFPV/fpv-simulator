// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiKeys.h"
#include "DroneUiTestTools.h"

#if WITH_DEV_AUTOMATION_TESTS
/** Tout ce que voit le pilote, sauf la ligne d'aide, qui suit l'appareil. */
static FString Describe(const FDroneUiModel& M)
{
	FString S = FString::Printf(TEXT("%s|%d|%d|%s|%s|%s"), *M.Title(), M.Selected(), M.IsEditing(), *M.Subtitle(), *M.Effect(), *M.Verdict().Name);
	for (const FDroneUiModel::FRow& Row : M.Rows())
	{
		S += TEXT("|") + Row.Value;
	}
	return S;
}

DRONEUI_TEST(FDroneUiNavigationTest, "DroneUi.Navigation")

/** Parcourt tous les états avec quatre actions : tout est atteint, et l'accueil se retrouve de partout. */
bool FDroneUiNavigationTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TArray<TArray<EDroneUiEntry>> Menus = { FDroneUiFakeBackend().FakeEntries, { EDroneUiEntry::Fly, EDroneUiEntry::Quit } };
	for (const EDroneUiDevice Device : { EDroneUiDevice::None, EDroneUiDevice::Radio })
	{
		for (const TArray<EDroneUiEntry>& Menu : Menus)
		{
			struct FState
			{
				TArray<EDroneUiAction> Path;
				TArray<FString> Next;
				bool bHome;
			};
			TMap<FString, FState> States;
			TSet<FString> Items;
			bool bQuit = false, bFlew = false;
			TArray<TArray<EDroneUiAction>> Queue = { {} };
			auto Play = [&](const TArray<EDroneUiAction>& Path, bool bRecord)
			{
				const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
				Fake->FakeDevice = Device;
				Fake->FakeEntries = Menu;
				FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
				for (const EDroneUiAction Action : Path)
				{
					M.Do(Action, EDroneUiInput::Keyboard);
				}
				bQuit |= Fake->bQuit;
				bFlew |= Fake->Flights > 0;
				const FString Key = Describe(M);
				if (bRecord && !States.Contains(Key))
				{
					States.Add(Key, { Path, {}, M.Screen() == EDroneUiScreen::Home });
					const FDroneUiModel::FRow Row = M.Rows()[M.Selected()];
					Items.Add(FString::Printf(TEXT("%d %s %s"), (int32)M.Screen(), *Row.Label, *Row.Value));
					for (const EDroneUiAction Action : { Up, Down, Accept, Back })
					{
						Queue.Add_GetRef(Path).Add(Action);
					}
				}
				return Key;
			};
			for (int32 i = 0; i < Queue.Num() && i < 5000; ++i)
			{
				const TArray<EDroneUiAction> Path = Queue[i];
				const FString Key = Play(Path, true);
				if (Path.Num())
				{
					States[Play(TArray<EDroneUiAction>(Path.GetData(), Path.Num() - 1), false)].Next.Add(Key);
				}
			}
			// Accueil : une ligne par menu. Avant le vol : 6 lignes, dont 3 à deux valeurs, et « Voler ».
			TestEqual(TEXT("éléments atteints"), Items.Num(), Menu.Num() + 6 + 3 + 1);
			TestTrue(TEXT("quitter"), bQuit);
			TestEqual(TEXT("vol demandé seulement avec un appareil"), bFlew, Device != EDroneUiDevice::None);
			TSet<FString> Safe;
			for (int32 Before = -1; Before != Safe.Num();)
			{
				Before = Safe.Num();
				for (const auto& [Key, State] : States)
				{
					if (State.bHome || State.Next.ContainsByPredicate([&](const FString& N) { return Safe.Contains(N); }))
					{
						Safe.Add(Key);
					}
				}
			}
			TestEqual(TEXT("états sans impasse"), Safe.Num(), States.Num());
		}
	}
	return true;
}

DRONEUI_TEST(FDroneUiDevicesTest, "DroneUi.Appareils")

/** La même suite d'actions, faite au clavier, à la manette et à la radio, donne le même écran à chaque pas. */
bool FDroneUiDevicesTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const EDroneUiAction Actions[] = { Accept, Down, Accept, Down, Accept, Down, Down, Down, Accept, Up, Back, Accept, Down, Accept, Down, Up, Back, Accept, Down, Down, Accept };
	const TMap<EDroneUiAction, FKey> Keyboard = { { Up, EKeys::Up }, { Down, EKeys::Down }, { Accept, EKeys::Enter }, { Back, EKeys::Escape } };
	const TMap<EDroneUiAction, FKey> Gamepad = { { Up, EKeys::Gamepad_DPad_Up }, { Down, EKeys::Gamepad_DPad_Down }, { Accept, EKeys::Gamepad_FaceButton_Bottom }, { Back, EKeys::Gamepad_FaceButton_Right } };
	const TMap<EDroneUiAction, FVector2D> Sticks = { { Up, { 0, 1 } }, { Down, { 0, -1 } }, { Accept, { 1, 0 } }, { Back, { -1, 0 } } };

	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel Keys(MakeShared<FDroneUiFakeBackend>(), DroneUiLoadTexts(TEXT("fr"))), Pad(MakeShared<FDroneUiFakeBackend>(), DroneUiLoadTexts(TEXT("fr"))), Radio(Fake, DroneUiLoadTexts(TEXT("fr")));
	double Now = 0;
	TSet<FString> Seen;
	for (const EDroneUiAction Action : Actions)
	{
		Keys.Do(DroneUiKeyAction(Keyboard[Action]).Get(Left), EDroneUiInput::Keyboard);
		Pad.Do(DroneUiKeyAction(Gamepad[Action]).Get(Left), EDroneUiInput::Gamepad);
		// Geste d'un quart de seconde, puis retour au centre.
		for (int32 i = 0; i < 30; ++i)
		{
			Fake->FakeStick = i < 15 ? FVector2D::ZeroVector : Sticks[Action];
			Radio.Tick(Now += 1.0 / 60);
		}
		TestEqual(TEXT("manette"), Describe(Pad), Describe(Keys));
		TestEqual(TEXT("radio"), Describe(Radio), Describe(Keys));
		Seen.Add(Describe(Keys));
	}
	TestTrue(TEXT("la suite traverse plusieurs états"), Seen.Num() > 10);
	TestNotEqual(TEXT("aide de l'appareil"), Radio.Help()[0].Name, Keys.Help()[0].Name);
	return true;
}

DRONEUI_TEST(FDroneUiStickTest, "DroneUi.Manche")

bool FDroneUiStickTest::RunTest(const FString&)
{
	// Rejoue une position par image, à 100 images par seconde, et rend les actions.
	auto Run = [](FDroneUiStick& Stick, double& Now, double Seconds, TFunctionRef<FVector2D(int32)> At)
	{
		TArray<EDroneUiAction> Out;
		for (int32 i = 0; i < FMath::RoundToInt32(Seconds * 100); ++i)
		{
			if (const TOptional<EDroneUiAction> Action = Stick.Update(At(i), Now += 0.01))
			{
				Out.Add(*Action);
			}
		}
		return Out;
	};
	auto Fixed = [](double X, double Y) { return [=](int32) { return FVector2D(X, Y); }; };
	const TArray<EDroneUiAction> Nothing, Down = { EDroneUiAction::Down }, Accept = { EDroneUiAction::Accept };
	double Now = 0;

	FDroneUiStick Stick(true);
	TestTrue(TEXT("manche tenu à l'ouverture"), Run(Stick, Now, 2, Fixed(1, 0)) == Nothing);
	Run(Stick, Now, 0.1, Fixed(0, 0));
	TestTrue(TEXT("franchit 50 % puis tremble entre 25 et 50 %"), Run(Stick, Now, 3, [](int32 i) { return FVector2D(0, i ? (i % 2 ? -0.3 : -0.49) : -0.55); }) == Down);
	Run(Stick, Now, 0.1, Fixed(0, 0));
	TestTrue(TEXT("jamais 50 %"), Run(Stick, Now, 1, Fixed(0.49, -0.49)) == Nothing);
	// Première action, répétition après 400 ms, puis toutes les 120 ms : 0, 400, 520, 640, 760, 880.
	Run(Stick, Now, 0.1, Fixed(0, 0));
	TestEqual(TEXT("répétition"), Run(Stick, Now, 0.95, Fixed(0, -1)).Num(), 6);
	Run(Stick, Now, 0.1, Fixed(0, 0));
	TestTrue(TEXT("valider ne se répète pas"), Run(Stick, Now, 2, Fixed(1, 0)) == Accept);
	Run(Stick, Now, 0.1, Fixed(0, 0));
	TestTrue(TEXT("le premier geste garde son axe"), Run(Stick, Now, 0.3, [](int32 i) { return i < 10 ? FVector2D(0.2, -0.8) : FVector2D(1, -0.1); }) == Down);

	// Un geste qui change d'écran doit être relâché avant d'agir de nouveau.
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel Model(Fake, DroneUiLoadTexts(TEXT("fr")));
	Fake->FakeStick = FVector2D(0, 0);
	Model.Tick(0);
	Fake->FakeStick = FVector2D(1, 0);
	Model.Tick(0.1);
	TestTrue(TEXT("écran suivant"), Model.Screen() == EDroneUiScreen::PreFlight);
	Fake->FakeStick = FVector2D(0, -1);
	Model.Tick(0.2);
	TestEqual(TEXT("sans retour au centre"), Model.Selected(), 0);
	return true;
}

DRONEUI_TEST(FDroneUiFlightTest, "DroneUi.Vol")

/** Refus expliqué, chargement annulable, choix gardés, et aucun changement caché. */
bool FDroneUiFlightTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	Play({ Accept, Down, Down, Down, Down });
	const FString Before = M.Effect();
	Play({ Accept, Down });
	TestTrue(TEXT("les dégâts suivent le mode"), M.Choice().Damage() == EDroneUiDamage::Simplified);
	TestTrue(TEXT("et c'est écrit"), M.Effect().Contains(M.Rows()[5].Value.ToLower()) && M.Effect() != Before);
	Play({ Back });
	TestTrue(TEXT("retour annule la modification"), M.Choice().Mode() == EDroneUiMode::TimeTrial && M.Choice().Damage() == EDroneUiDamage::Off);
	Play({ Down, Right, Right, Up, Right });
	TestTrue(TEXT("dégâts choisis : le mode n'y touche plus"), M.Choice().Mode() == EDroneUiMode::Free && M.Choice().Damage() == EDroneUiDamage::Off);

	Fake->bTooHeavy = true;
	Play({ Down, Down, Accept });
	TestTrue(TEXT("refus"), !M.IsLoading() && Fake->Flights == 0 && M.Verdict().Detail.Contains(TEXT("hélices")));
	Fake->bTooHeavy = false;
	Play({ Accept });
	M.Tick(0);
	Play({ Down, Accept });
	TestTrue(TEXT("chargement"), M.IsLoading() && Fake->Flights == 1);
	Play({ Back });
	TestTrue(TEXT("annulé, choix gardés"), !M.IsLoading() && !Fake->Loading && M.Screen() == EDroneUiScreen::PreFlight && M.Choice().Mode() == EDroneUiMode::Free);
	Play({ Accept });
	for (int32 i = 0; i < 200; ++i)
	{
		M.Tick(i);
	}
	TestFalse(TEXT("chargement fini"), M.IsLoading());

	Fake->FakeMaps[0].Name = TEXT("Une carte\nau nom {beaucoup} trop long pour tenir sur la ligne");
	const FString Name = M.Rows()[1].Value;
	TestTrue(TEXT("nom de fichier coupé, sur une ligne"), Name.Len() == 28 && !Name.Contains(TEXT("\n")));
	return true;
}

DRONEUI_TEST(FDroneUiHonestyTest, "DroneUi.Etat")

/** L'accueil et le verdict disent l'état réel : appareil, étalonnage, Betaflight, données inventées. */
bool FDroneUiHonestyTest::RunTest(const FString&)
{
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	TestFalse(TEXT("mention de démonstration"), M.Banner().IsEmpty());
	const FString Ready = M.Title(), Radio = M.Status()[0].Detail, Betaflight = M.Status()[1].Detail;
	auto Refused = [&](const TCHAR* What)
	{
		M.Tick(0);
		TestNotEqual(FString(What) + TEXT(" : titre"), M.Title(), Ready);
		TestTrue(FString(What) + TEXT(" : vol refusé"), Fake->Check(M.Choice()).Kind == FDroneUiVerdict::EKind::Refused);
	};
	Fake->bCalibrated = false;
	Refused(TEXT("radio non étalonnée"));
	TestNotEqual(TEXT("radio non étalonnée : état"), M.Status()[0].Detail, Radio);
	Fake->bCalibrated = true;
	for (const EDroneUiBetaflight State : { EDroneUiBetaflight::Stopped, EDroneUiBetaflight::BadSetting })
	{
		Fake->FakeBetaflight = State;
		Refused(TEXT("Betaflight"));
		TestNotEqual(TEXT("Betaflight : état"), M.Status()[1].Detail, Betaflight);
	}
	Fake->FakeBetaflight = EDroneUiBetaflight::Ready;
	const uint32 Before = M.Revision();
	Fake->FakeDevice = EDroneUiDevice::None;
	Refused(TEXT("aucun appareil"));
	TestNotEqual(TEXT("l'écran est redessiné"), M.Revision(), Before);
	Fake->FakeDevice = EDroneUiDevice::Radio;

	M.Do(EDroneUiAction::Accept, EDroneUiInput::Keyboard);
	Fake->FakeMaps[0].Laps = 5;
	M.Hover((int32)EDroneUiRow::Mode);
	TestTrue(TEXT("le nombre de tours vient de la carte"), M.Effect().Contains(TEXT("5")));
	M.Click((int32)EDroneUiRow::Go);
	const uint32 Loading = M.Revision();
	const FString Text = M.Verdict().Detail;
	M.Tick(0);
	M.Tick(0);
	TestEqual(TEXT("l'avancement ne refait pas l'écran"), M.Revision(), Loading);
	TestNotEqual(TEXT("mais son texte change"), M.Verdict().Detail, Text);
	for (int32 i = 0; i < 200; ++i)
	{
		M.Tick(0);
	}
	const FString Failure = M.Verdict().Name;
	Fake->bTooHeavy = true;
	M.Hover(0);
	TestEqual(TEXT("un vol qui ne part pas a le titre d'un refus"), Failure, M.Verdict().Name);
	return true;
}

DRONEUI_TEST(FDroneUiListsTest, "DroneUi.Listes")

/** Cartes ou drones retirés pendant que les menus sont ouverts, puis listes vides. */
bool FDroneUiListsTest::RunTest(const FString&)
{
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	M.Do(EDroneUiAction::Accept, EDroneUiInput::Keyboard);
	M.Click((int32)EDroneUiRow::Map);
	TestEqual(TEXT("seconde carte"), M.Choice()[EDroneUiRow::Map], 1);
	Fake->FakeMaps.SetNum(1);
	M.Tick(0);
	TestEqual(TEXT("carte retirée"), M.Map().Name, Fake->FakeMaps[0].Name);
	Fake->FakeMaps.Reset();
	Fake->FakeDrones.Reset();
	for (int32 Row = 0; Row <= DroneUiChoiceRows; ++Row)
	{
		M.Hover(Row);
		M.Rows();
		M.Effect();
		M.Verdict();
		M.Click(Row);
		M.Tick(0);
	}
	TestEqual(TEXT("aucun vol sans carte ni drone"), Fake->Flights, 0);
	M.Do(EDroneUiAction::Back, EDroneUiInput::Keyboard);
	TestFalse(TEXT("accueil"), M.Subtitle().IsEmpty());
	return true;
}
#endif
