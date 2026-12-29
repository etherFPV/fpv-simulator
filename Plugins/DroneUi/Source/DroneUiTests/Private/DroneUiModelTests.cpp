// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Algo/Reverse.h"
#include "Async/Async.h"
#include "DroneSimFlight.h"
#include "DroneSimTuner.h"
#include "DroneUiKeys.h"
#include "DroneUiSimBackend.h"
#include "DroneUiTestTools.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include <atomic>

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
					// Les écrans des réglages ont trop de valeurs pour essayer toutes leurs combinaisons : DroneUi.Options les parcourt.
					const bool bMore = M.Screen() >= EDroneUiScreen::Controls;
					States.Add(Key, { Path, {}, M.Screen() == EDroneUiScreen::Home });
					// Une leçon qui charge n'a aucune ligne.
					if (const TArray<FDroneUiModel::FRow> Rows = M.Rows(); Rows.IsValidIndex(M.Selected()))
					{
						const FDroneUiModel::FRow& Row = Rows[M.Selected()];
						Items.Add(FString::Printf(TEXT("%d %s %s"), (int32)M.Screen(), *Row.Label, *Row.Value));
					}
					for (const EDroneUiAction Action : bMore ? TArray<EDroneUiAction>{ Back } : TArray<EDroneUiAction>{ Up, Down, Accept, Back })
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
			// Accueil : une ligne par menu. Ton drone : 5 lignes, un seul drone ; il mène aussi à la première ligne de Matériel, de l'établi et de Commandes. Avant le vol, seulement avec un appareil : 7 lignes, dont 3 à deux valeurs et les dégâts à trois, et « Voler ». Réglages : 2 lignes à deux valeurs, puis 6 écrans et leur première ligne. Atelier et Problèmes : leur première ligne. Leçons : cinq lignes.
			TestEqual(TEXT("éléments atteints"), Items.Num(), Menu.Num() + DroneUiHangarRows + (Device == EDroneUiDevice::None ? 0 : 7 + 5 + 1) + (Menu.Contains(EDroneUiEntry::Settings) ? 2 * DroneUiSettings + 2 * DroneUiMoreScreens + 2 : 2) + 1 + (Menu.Contains(EDroneUiEntry::Lessons) ? 5 : 0));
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
	const EDroneUiAction Actions[] = { Accept, Down, Accept, Down, Accept, Down, Accept, Down, Down, Down, Accept, Up, Back, Accept, Down, Accept, Down, Up, Back, Accept, Down, Down, Accept };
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
	TestTrue(TEXT("écran suivant"), Model.Screen() == EDroneUiScreen::Hangar);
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
	Play({ Accept, Down, Accept, Down, Down, Down, Down });
	const FString Before = M.Effect();
	Play({ Accept, Down });
	TestTrue(TEXT("les dégâts suivent le mode"), M.Choice().Damage == EDroneUiDamage::Realistic);
	TestTrue(TEXT("et c'est écrit"), M.Effect().Contains(M.Rows()[5].Value.ToLower()) && M.Effect() != Before);
	Play({ Back });
	TestTrue(TEXT("retour annule la modification"), M.Choice().Mode == EDroneUiMode::TimeTrial && M.Choice().Damage == EDroneUiDamage::Off);
	Play({ Down, Right, Right, Right, Up, Right });
	TestTrue(TEXT("dégâts choisis : le mode n'y touche plus"), M.Choice().Mode == EDroneUiMode::Free && M.Choice().Damage == EDroneUiDamage::Off);

	Fake->bTooHeavy = true;
	Play({ Down, Down, Down, Accept });
	TestTrue(TEXT("refus"), !M.IsLoading() && Fake->Flights == 0 && M.Verdict().Detail.Contains(TEXT("hélices")));
	Fake->bTooHeavy = false;
	Play({ Accept });
	M.Tick(0);
	Play({ Down, Accept });
	TestTrue(TEXT("chargement"), M.IsLoading() && Fake->Flights == 1);
	Play({ Back });
	TestTrue(TEXT("annulé, choix gardés"), !M.IsLoading() && !Fake->Loading && M.Screen() == EDroneUiScreen::PreFlight && M.Choice().Mode == EDroneUiMode::Free);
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

	DroneUiToPreFlight(M);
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
	DroneUiToPreFlight(M);
	M.Click((int32)EDroneUiRow::Map);
	const FString Chosen = Fake->FakeMaps[1].Id;
	TestEqual(TEXT("seconde carte"), M.Choice().Map, Chosen);
	const uint32 Before = M.Revision();
	Fake->FakeMaps.SetNum(1);
	M.Tick(0);
	TestTrue(TEXT("carte retirée : montrée, jamais remplacée"), M.Choice().Map == Chosen && M.Rows()[1].Value.Contains(TEXT("bando, manquant")) && M.Revision() != Before);
	M.Hover((int32)EDroneUiRow::Go);
	M.Do(EDroneUiAction::Accept, EDroneUiInput::Keyboard);
	TestTrue(TEXT("elle bloque le vol"), Fake->Flights == 0 && M.Verdict().Detail.Contains(Chosen));
	M.Click((int32)EDroneUiRow::Map);
	TestEqual(TEXT("le pilote en choisit une autre"), M.Choice().Map, Fake->FakeMaps[0].Id);
	Fake->FakeMaps.Reset();
	Fake->FakeDrones.Reset();
	for (int32 Row = 0; Row <= DroneUiChoiceRows; ++Row)
	{
		M.Hover(Row);
		M.Rows();
		M.Effect();
		M.Verdict();
		if (Row != (int32)EDroneUiRow::Drone)
		{
			M.Click(Row);
		}
		M.Tick(0);
	}
	TestEqual(TEXT("aucun vol sans carte ni drone"), Fake->Flights, 0);
	M.Do(EDroneUiAction::Back, EDroneUiInput::Keyboard);
	TestTrue(TEXT("sans drone, l'écran le dit"), M.Screen() == EDroneUiScreen::Hangar && !M.Subtitle().IsEmpty() && M.Rows()[0].Value.Contains(TEXT("manquant")));
	M.Do(EDroneUiAction::Back, EDroneUiInput::Keyboard);
	TestFalse(TEXT("accueil"), M.Subtitle().IsEmpty());
	return true;
}

DRONEUI_TEST(FDroneUiCatalogTest, "DroneUi.Catalogue")

/** Choix enregistré par identifiant, contenu refusé expliqué, « non calé » visible, aucune valeur inventée. */
bool FDroneUiCatalogTest::RunTest(const FString&)
{
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->bTimeTrial = false;
	FDroneUiDrone Whoop;
	Whoop.Id = TEXT("etherfpv.demo/petit");
	Whoop.Name = TEXT("Petit drone");
	Whoop.NameEn = TEXT("Micro drone");
	Whoop.Version = TEXT("1.0.0");
	Fake->FakeDrones.Add(Whoop);
	Fake->FakeMaps[1].bKnown = false;
	FDroneUiPrefs Prefs;
	Prefs.Choice.Drone = Whoop.Id;
	Prefs.Choice.Map = Fake->FakeMaps[1].Id;
	auto Open = [&]
	{
		TSharedRef<FDroneUiModel> M = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(TEXT("fr")), Prefs);
		DroneUiToPreFlight(*M);
		return M;
	};
	const FString Ready = FDroneUiModel(Fake, DroneUiLoadTexts(TEXT("fr"))).Title();
	Fake->FakeDevice = EDroneUiDevice::AtFlight;
	Fake->FakeBetaflight = EDroneUiBetaflight::Installed;
	TestEqual(TEXT("prêt sans radio reconnue d'avance"), FDroneUiModel(Fake, DroneUiLoadTexts(TEXT("fr"))).Title(), Ready);
	auto M = Open();
	TestTrue(TEXT("choix retrouvé"), M->Rows()[2].Value.StartsWith(TEXT("Petit drone")) && M->Rows()[1].Value == TEXT("Bando"));
	// Une liste rangée autrement ne change pas le choix.
	Algo::Reverse(Fake->FakeDrones);
	Algo::Reverse(Fake->FakeMaps);
	M = Open();
	TestTrue(TEXT("même choix dans une autre liste"), M->Rows()[2].Value.StartsWith(TEXT("Petit drone")) && M->Rows()[1].Value == TEXT("Bando"));
	TestTrue(TEXT("non calé"), M->Rows()[2].Value.Contains(TEXT("non calé")));
	Fake->FakeDrones[0].bCalibrated = true;
	TestFalse(TEXT("calé"), M->Rows()[2].Value.Contains(TEXT("non calé")));
	TestTrue(TEXT("seul mode livré : vol libre"), M->Choice().Mode == EDroneUiMode::Free && M->Rows()[4].Count.IsEmpty() && M->Choice().Damage == EDroneUiDamage::Realistic);
	TestEqual(TEXT("parcours contrôlé"), M->Rows()[1].Value, FString(TEXT("Bando")));
	Fake->FakeMaps[0].bValidated = FDroneUiMap().bValidated;
	TestEqual(TEXT("sans information : non contrôlée"), M->Rows()[1].Value, FString(TEXT("Bando, non contrôlée")));
	// Rien dans le catalogue ne donne ces valeurs : ni « 0 g », ni « 0 portique ».
	M->Hover((int32)EDroneUiRow::Drone);
	TestFalse(TEXT("masse inconnue"), M->Effect().Contains(TEXT("0 g")));
	M->Hover((int32)EDroneUiRow::Map);
	TestFalse(TEXT("carte pas lue"), M->Effect().Contains(TEXT("portique")));

	// Les mentions suivent les noms hors de la liste aussi.
	Fake->FakeDrones[0].bCalibrated = false;
	auto Tagged = [](const FDroneUiModel& Now) { return Now.Subtitle().Contains(TEXT("(non calé)")) && Now.Subtitle().Contains(TEXT("(non contrôlée)")); };
	TestTrue(TEXT("mentions à l'accueil"), Tagged(FDroneUiModel(Fake, DroneUiLoadTexts(TEXT("fr")), Prefs)));
	Fake->bFlies = Fake->bAskPause = true;
	Fake->FakeBetaflight = EDroneUiBetaflight::Ready;
	const TSharedPtr<FDroneUiModel> Paused = Open();
	Paused->Click((int32)EDroneUiRow::Go);
	for (int32 i = 0; i < 200 && Paused->Screen() != EDroneUiScreen::Pause; ++i)
	{
		Paused->Tick(i);
	}
	TestTrue(TEXT("mentions en pause"), Paused->Screen() == EDroneUiScreen::Pause && Tagged(*Paused));
	Fake->bFlies = Fake->bAskPause = Fake->bFlying = Fake->bPaused = false;
	Fake->Flights = 0;
	Fake->FakeBetaflight = EDroneUiBetaflight::Installed;

	Fake->FakeDrones[0].State = EDroneUiContent::Refused;
	Fake->FakeDrones[0].Problem = TEXT("fiche abîmée");
	M->Tick(0);
	TestTrue(TEXT("refusé, avec sa raison"), M->Rows()[2].Value.Contains(TEXT("refusé")) && M->Verdict().Detail == TEXT("fiche abîmée"));
	M->Click((int32)EDroneUiRow::Go);
	TestEqual(TEXT("aucun vol"), Fake->Flights, 0);
	Fake->FakeDrones[0].State = EDroneUiContent::Available;

	Prefs.Choice.Drone = TEXT("autre.extension/disparu");
	M = Open();
	TestTrue(TEXT("disparu"), M->Screen() == EDroneUiScreen::Hangar && M->Choice().Drone == Prefs.Choice.Drone && M->Rows()[0].Value == TEXT("disparu, manquant") && M->Subtitle().Contains(Prefs.Choice.Drone));
	Prefs.Choice.Drone = TEXT("etherfpv.demo/PETIT");
	TestTrue(TEXT("la casse compte"), Open()->Rows()[0].Value.Contains(TEXT("manquant")));
	return true;
}

DRONEUI_TEST(FDroneUiWeatherTest, "DroneUi.Meteo")

/** Sept météos dans l'ordre du catalogue, gardées par identifiant ; « non calée » toujours visible ; sans liste, un vol sans vent. */
bool FDroneUiWeatherTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	const FDroneUiWeather Model = Fake->FakeWeathers[1];
	for (const TCHAR* Name : { TEXT("Rafales"), TEXT("Brume"), TEXT("Hiver"), TEXT("Canicule"), TEXT("Brise") })
	{
		FDroneUiWeather& New = Fake->FakeWeathers.Add_GetRef(Model);
		New.Id = FString(TEXT("etherfpv.demo/")) + Name;
		New.Name = Name;
	}
	Fake->FakeWeathers[3].Visibility = 1500;
	Fake->FakeWeathers[4].Density = 1.314;
	Fake->FakeWeathers[5].Density = 1.128;
	FDroneUiPrefs Kept;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	M.OnPrefs = [&](const FDroneUiPrefs& Now) { Kept = Now; return true; };
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	Play({ Accept, Down, Accept, Down, Down, Down });
	TestTrue(TEXT("calme d'abord, sans mention"), M.Rows()[3].Value == TEXT("Calme") && M.Effect() == TEXT("Aucun vent") && M.Rows()[3].Count == TEXT("1 sur 7"));
	const FString Ranked = M.Verdict().Name;
	const TCHAR* Extra[] = { TEXT("rafales 9"), TEXT("rafales 9"), TEXT("visibilité 1,5 km"), TEXT("plus dense de 7 %. Batterie froide non simulée"), TEXT("moins dense de 8 %"), TEXT("rafales 9") };
	for (int32 i = 1; i < 7; ++i)
	{
		Play({ Right });
		const FString Row = M.Rows()[3].Value;
		TestTrue(*Row, M.Choice().Weather == Fake->FakeWeathers[i].Id && Row.StartsWith(Fake->FakeWeathers[i].Name) && Row.Contains(TEXT("turbulence non calée")));
		TestTrue(*M.Effect(), M.Effect().Contains(Extra[i - 1]) && M.Effect().Contains(TEXT("non calée")) && M.Effect().Contains(TEXT("supposé")));
		TestTrue(TEXT("avec du vent : non classé, et la raison"), M.Verdict().Name != Ranked && M.Verdict().Detail.Contains(TEXT("vent")));
	}
	// Pluie et neige : une image, et le menu le dit.
	TestFalse(TEXT("temps sec"), M.Effect().Contains(TEXT("ne change pas le vol")));
	Fake->FakeWeathers[6].Fall = FDroneUiWeather::EFall::Rain;
	Fake->FakeWeathers[6].FallRate = 5;
	TestTrue(*M.Effect(), M.Effect().Contains(TEXT("Pluie 5 mm/h : la pluie ne change pas le vol")));
	Fake->FakeWeathers[6].Fall = FDroneUiWeather::EFall::Snow;
	TestTrue(*M.Effect(), M.Effect().Contains(TEXT("Neige 5 mm/h : la neige ne change pas le vol")));
	Play({ Back, Back });
	TestTrue(TEXT("mention à l'accueil"), M.Subtitle().Contains(TEXT("Brise (turbulence non calée)")));
	FDroneUiPrefs Read;
	TestTrue(TEXT("gardé par identifiant"), Read.Read(Kept.Write()) && Read.Choice.Weather == TEXT("etherfpv.demo/Brise"));
	Play({ Accept, Accept, Down, Down, Down, Down, Accept });
	TestEqual(TEXT("la météo choisie vole"), Fake->Flown.Weather, FString(TEXT("etherfpv.demo/Brise")));
	Play({ Back });
	Fake->Flights = 0;

	Fake->FakeWeathers.SetNum(2);
	M.Tick(0);
	TestTrue(TEXT("disparue : montrée, jamais remplacée"), M.Rows()[3].Value == TEXT("Brise, manquant") && M.Verdict().Detail.Contains(TEXT("etherfpv.demo/Brise")));
	Play({ Accept });
	TestEqual(TEXT("et bloque le vol"), Fake->Flights, 0);
	Fake->FakeWeathers.Reset();
	FDroneUiModel Without(Fake, DroneUiLoadTexts(TEXT("fr")));
	DroneUiToPreFlight(Without);
	Without.Hover((int32)EDroneUiRow::Weather);
	TestEqual(TEXT("sans liste : aucun vent"), Without.Effect(), FString(TEXT("Aucun vent")));
	Without.Click((int32)EDroneUiRow::Go);
	TestTrue(TEXT("sans liste : le vol part"), Fake->Flights == 1 && Fake->Flown.Weather.IsEmpty());
	return true;
}

DRONEUI_TEST(FDroneUiFlyingTest, "DroneUi.EnVol")

/** Vol, pause, reprise, réapparition, retour, second vol, et arrêt expliqué. */
bool FDroneUiFlyingTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->bFlies = true;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	auto Wait = [&]
	{
		for (int32 i = 0; i < 200; ++i)
		{
			M.Tick(i);
		}
	};
	auto AskPause = [&]
	{
		Fake->bAskPause = true;
		M.Tick(0);
	};
	Play({ Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down, Accept });
	Wait();
	TestTrue(TEXT("en vol"), M.Screen() == EDroneUiScreen::Flight && !M.IsLoading());
	{
		const uint32 Quiet = M.Revision();
		Fake->FakeDevice = EDroneUiDevice::None;
		M.Tick(0);
		TestEqual(TEXT("en vol, les menus ne relisent rien"), M.Revision(), Quiet);
		Fake->FakeDevice = EDroneUiDevice::Radio;
	}
	Play({ Down, Accept, Back });
	TestTrue(TEXT("les menus n'écoutent rien en vol"), M.Screen() == EDroneUiScreen::Flight && Fake->bFlying && !Fake->bPaused);
	AskPause();
	TestTrue(TEXT("pause"), M.Screen() == EDroneUiScreen::Pause && Fake->bPaused && M.Rows().Num() == 4);
	TestTrue(TEXT("Betaflight : ligne grisée, seule"), M.Rows()[3].bOff && !M.Rows()[2].bOff && M.Rows()[3].Label.Contains(TEXT("Betaflight")));
	Play({ Down, Down, Down, Accept });
	TestTrue(TEXT("dit où régler, sans rien faire"), M.Screen() == EDroneUiScreen::Pause && Fake->bPaused && M.Subtitle().Contains(TEXT("sur l’établi")));
	Play({ Back });
	TestTrue(TEXT("retour reprend"), M.Screen() == EDroneUiScreen::Flight && !Fake->bPaused);
	AskPause();
	Play({ Down, Accept });
	TestTrue(TEXT("réapparaître reprend aussi"), M.Screen() == EDroneUiScreen::Flight && Fake->Respawns == 1 && !Fake->bPaused);
	Fake->Stuck = FDroneUiMessage{ TEXT("pause.manette"), {} };
	M.Tick(0);
	Play({ Accept, Back });
	TestTrue(TEXT("sans manette, le vol ne reprend pas et dit pourquoi"), M.Screen() == EDroneUiScreen::Pause && Fake->bPaused && M.Subtitle().Contains(TEXT("Manette débranchée")));
	Play({ Down, Accept });
	TestTrue(TEXT("réapparaître en sort"), M.Screen() == EDroneUiScreen::Flight && Fake->Respawns == 2 && !Fake->bPaused);
	AskPause();
	Play({ Down, Down, Accept });
	TestTrue(TEXT("quitter"), M.Screen() == EDroneUiScreen::PreFlight && !Fake->bFlying);
	Play({ Accept });
	Wait();
	TestTrue(TEXT("second vol"), M.Screen() == EDroneUiScreen::Flight && Fake->Flights == 2);
	Fake->bSettingsKept = true;
	AskPause();
	TestTrue(TEXT("préréglage d'un monde proposé"), M.Rows().Num() == 5 && M.Rows()[4].Label == TEXT("Reprendre le préréglage"));
	Play({ Down, Down, Down, Down, Accept });
	M.Tick(300);
	M.Release();
	M.Tick(302);
	TestTrue(TEXT("geste trop court"), M.Screen() == EDroneUiScreen::Pause && Fake->bFlying && Fake->SettingsResets == 0);
	Play({ Accept });
	M.Tick(303);
	M.Tick(305);
	TestTrue(TEXT("préréglage repris au vol suivant"), M.Screen() == EDroneUiScreen::PreFlight && !Fake->bFlying && Fake->SettingsResets == 1);
	Fake->bSettingsKept = false;
	// Après une chute en vol libre : retourner et réparer, à la manette, depuis la pause.
	Play({ Accept });
	Wait();
	AskPause();
	TestTrue(TEXT("drone intact : rien de plus en pause"), M.Rows().Num() == 4);
	Play({ Back });
	Fake->bOverturned = Fake->bWorn = true;
	AskPause();
	TestTrue(TEXT("drone tombé : retourner et réparer proposés"), M.Rows().Num() == 6 && M.Rows()[4].Label == TEXT("Retourner le drone") && M.Rows()[5].Label == TEXT("Réparer sur place"));
	Play({ Down, Down, Down, Down });
	TestTrue(TEXT("retourner : dit comme une aide du jeu"), M.Subtitle().Contains(TEXT("pas le mode tortue")));
	Play({ Accept });
	TestTrue(TEXT("retourner reprend le vol"), M.Screen() == EDroneUiScreen::Flight && !Fake->bPaused && Fake->TurnOvers == 1 && Fake->Mends == 0 && Fake->Respawns == 2);
	Fake->bOverturned = false;
	AskPause();
	TestTrue(TEXT("à l'endroit : il reste à réparer"), M.Rows().Num() == 5 && M.Rows()[4].Label == TEXT("Réparer sur place"));
	Play({ Down, Down, Down, Down, Accept });
	TestTrue(TEXT("réparer reprend le vol"), M.Screen() == EDroneUiScreen::Flight && !Fake->bPaused && Fake->Mends == 1 && Fake->TurnOvers == 1);
	Fake->bWorn = false;
	TestTrue(TEXT("troisième vol"), M.Screen() == EDroneUiScreen::Flight && Fake->Flights == 3);
	Fake->Crash = FDroneUiMessage{ TEXT("refus.texte"), { { TEXT("texte"), TEXT("Betaflight a planté\nligne 2") } } };
	M.Tick(0);
	TestTrue(TEXT("arrêt expliqué"), M.Screen() == EDroneUiScreen::PreFlight && M.Verdict().Detail == TEXT("Betaflight a planté ligne 2"));
	const FString Stopped = M.Verdict().Name;
	Fake->bTooHeavy = true;
	Play({ Up });
	TestNotEqual(TEXT("un vol arrêté n'est pas un vol refusé"), M.Verdict().Name, Stopped);
	return true;
}

DRONEUI_TEST(FDroneUiPrefsTest, "DroneUi.Reglages")

/** Thème, langue et choix gardés ; un fichier abîmé est mis de côté, jamais effacé. */
bool FDroneUiPrefsTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const FString Folder = FPaths::CreateTempFilename(*FPaths::ConvertRelativePathToFull(FPaths::ProjectIntermediateDir()), TEXT("reglages"));
	const FString File = Folder / TEXT("interface.toml");
	FDroneUiPrefs Read;
	TestTrue(TEXT("fichier absent : défauts"), Read.Load(File) == FDroneUiPrefs::EFile::Good && Read == FDroneUiPrefs() && Read.bNight && Read.Language == TEXT("fr"));

	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	int32 Saves = 0;
	{
		FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
		M.LoadTexts = [](const FString& Language) { return DroneUiLoadTexts(*Language); };
		M.OnPrefs = [&](const FDroneUiPrefs& Now) { ++Saves; return DroneSim::SaveFile(File, Now.Write()); };
		auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
		{
			for (const EDroneUiAction Action : Actions)
			{
				M.Do(Action, EDroneUiInput::Keyboard);
			}
		};
		Play({ Down, Down, Down, Down, Accept });
		const FString Before = M.Title();
		const int32 Quiet = Saves;
		Play({ Accept, Down });
		TestFalse(TEXT("jour montré tout de suite"), M.Prefs().bNight);
		TestEqual(TEXT("pas enregistré avant d'être gardé"), Saves, Quiet);
		Play({ Back });
		TestTrue(TEXT("annulé"), M.Prefs().bNight);
		Play({ Right, Down, Accept, Down });
		TestNotEqual(TEXT("langue changée"), M.Title(), Before);
		Play({ Back });
		TestEqual(TEXT("langue annulée"), M.Title(), Before);
		Play({ Right, Down, Down, Down, Down, Down, Accept, Right, Back, Back, Up, Up, Up, Up, Accept, Down, Accept, Down, Right, Down, Down, Down, Right, Down, Right, Right });
	}
	TestEqual(TEXT("relu"), (int32)Read.Load(File), (int32)FDroneUiPrefs::EFile::Good);
	TestTrue(TEXT("thème, langue, carte et dégâts"), !Read.bNight && Read.Language == TEXT("en") && Read.Choice.Map == Fake->FakeMaps[1].Id && Read.bDamageChosen && Read.Choice.Damage == EDroneUiDamage::Simplified);
	TestTrue(TEXT("fantôme masqué, montré par défaut"), !Read.bGhost && FDroneUiPrefs().bGhost);
	TestTrue(TEXT("mode"), Read.Choice.Mode == EDroneUiMode::Free && FDroneUiPrefs().Choice.Mode == EDroneUiMode::TimeTrial);
	{
		// Enregistrement raté : dit au pilote, puis réessayé à l'action suivante.
		FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
		const FString Usual = M.Banner();
		bool bDisk = false;
		int32 Tries = 0;
		M.OnPrefs = [&](const FDroneUiPrefs&) { ++Tries; return bDisk; };
		DroneUiToPreFlight(M);
		M.Do(Down, EDroneUiInput::Keyboard);
		M.Do(Right, EDroneUiInput::Keyboard);
		TestTrue(TEXT("échec dit"), Tries > 0 && M.Banner() != Usual && M.Banner().Contains(TEXT("non enregistrés")));
		bDisk = true;
		Tries = 0;
		M.Do(Down, EDroneUiInput::Keyboard);
		TestTrue(TEXT("réessayé, puis plus rien à dire"), Tries == 1 && M.Banner() == Usual);
		M.Do(Up, EDroneUiInput::Keyboard);
		TestEqual(TEXT("enregistré une fois"), Tries, 1);
	}
	const FString Part = File + TEXT(".part");
	TestFalse(TEXT("aucun fichier de travail laissé"), IFileManager::Get().FileExists(*Part));
	{
		// Le jeu tué n'importe quand : le fichier est toujours là, entier.
		std::atomic<bool> bStop = false;
		TFuture<int32> Holes = Async(EAsyncExecution::Thread, [&]
			{
				int32 Out = 0;
				FString Seen;
				while (!bStop)
				{
					Out += !FFileHelper::LoadFileToString(Seen, *File, FFileHelper::EHashOptions::None, FILEREAD_Silent) || !Seen.EndsWith(TEXT("# fin\n"));
				}
				return Out;
			});
		bool bSaved = true;
		for (int32 i = 0; i < 300; ++i)
		{
			bSaved &= DroneSim::SaveFile(File, Read.Write());
		}
		bStop = true;
		TestTrue(TEXT("enregistré 300 fois"), bSaved);
		TestEqual(TEXT("moments sans fichier entier"), Holes.Get(), 0);
	}
	{
		// Coupé avant de prendre son nom : repris s'il est entier, et lui seul.
		const FString Whole = Read.Write();
		TestTrue(TEXT("préparé"), IFileManager::Get().Delete(*File) && FFileHelper::SaveStringToFile(Whole, *Part));
		TestTrue(TEXT("travail entier repris"), Read.Load(File) == FDroneUiPrefs::EFile::Good && Read.Language == TEXT("en") && Read.Write() == Whole);
		FFileHelper::SaveStringToFile(Whole.Left(Whole.Find(TEXT("map = "))), *Part);
		// Coupé entre deux lignes : ce qui reste se lit, seule la fin manque.
		TestTrue(TEXT("travail coupé laissé"), Read.Load(File) == FDroneUiPrefs::EFile::Good && Read == FDroneUiPrefs());
		IFileManager::Get().Delete(*Part);
	}

	for (const TCHAR* Bad : { TEXT("theme = \"rose\""), TEXT("mode = \"voltige\""), TEXT("ghost = \"peut-être\""), TEXT("map = bando"), TEXT("fov = \"large\""), TEXT("n'importe quoi"), TEXT("map = \"a\"b\"") })
	{
		FFileHelper::SaveStringToFile(Bad, *File);
		TestTrue(Bad, Read.Load(File) == FDroneUiPrefs::EFile::SetAside && Read == FDroneUiPrefs() && !IFileManager::Get().FileExists(*File));
	}
	for (const TCHAR* Empty : { TEXT(""), TEXT("\n \n") })
	{
		FFileHelper::SaveStringToFile(FString(Empty), *File);
		TestTrue(TEXT("vide : abîmé, dit"), Read.Load(File) == FDroneUiPrefs::EFile::SetAside);
	}
	FString Kept;
	TestTrue(TEXT("original gardé"), FFileHelper::LoadFileToString(Kept, *(File + TEXT(".abime-1"))) && Kept == TEXT("theme = \"rose\""));
	FFileHelper::SaveStringToFile(FString(TEXT("# plus tard\nvolume = \"3\"\ntheme = \"day\"\n")), *File);
	TestTrue(TEXT("clé inconnue gardée"), Read.Load(File) == FDroneUiPrefs::EFile::Good && !Read.bNight && Read.Write().Contains(TEXT("\nvolume = \"3\"\n")));
	TestTrue(TEXT("ancien fichier : commandes, image et son par défaut"), Read.Options == FDroneUiOptions() && !Read.Window.IsChosen() && Read.Device.IsEmpty());
	for (const TCHAR* Bad : { TEXT("plein"), TEXT("plein 0x0"), TEXT("fenetre 1280x"), TEXT("ailleurs 1280x720") })
	{
		FFileHelper::SaveStringToFile(FString::Printf(TEXT("window = \"%s\"\ntheme = \"day\"\n"), Bad), *File);
		TestTrue(FString(TEXT("fenêtre abîmée, elle seule : ")) + Bad, Read.Load(File) == FDroneUiPrefs::EFile::Good && Read.Window == FDroneUiWindow() && !Read.bNight);
	}
	FFileHelper::SaveStringToFile(FString(TEXT("fov = \"104\"\ntilt = \"900\"\nmotors = \"-5\"\n")), *File);
	TestTrue(TEXT("valeur inconnue : la plus proche"), Read.Load(File) == FDroneUiPrefs::EFile::Good && Read.Options[EDroneUiOption::Fov] == 105 && Read.Options[EDroneUiOption::Tilt] == 60 && Read.Options[EDroneUiOption::Motors] == 0);
	IFileManager::Get().DeleteDirectory(*Folder, false, true);
	return true;
}

namespace
{
/** Simulateur réduit à ce que les menus lisent, pour essayer la vraie liaison sans vol. */
struct FFakeFlight : IDroneSimFlight
{
	TArray<FDroneContent> Contents;
	FString None, FlownMode;
	FDroneFlightChoice FlownChoice;
	FDroneFlightView Flown;
	TArray<FDroneLesson> Lessons;
	virtual const TArray<FDroneLesson>* ReadLessons() override { return &Lessons; }
	virtual const FDroneLessonEnd* GetLessonEnd() const override { return nullptr; }
	/** Ce qui a été demandé en dernier, et la réponse ; vide : encore en lecture. */
	FDroneFlightChoice Asked;
	int32 Asks = 0;
	TOptional<FDroneRecords> Found = FDroneRecords();
	FFakeFlight()
	{
		for (const auto& [Kind, Id] : { TPair<const TCHAR*, const TCHAR*>(TEXT("map"), TEXT("anneau-10")), { TEXT("drone"), TEXT("5inch-6s") }, { TEXT("weather"), TEXT("calme") }, { TEXT("weather"), TEXT("venteux") }, { TEXT("mode"), TEXT("contre-la-montre") }, { TEXT("mode"), TEXT("vol-libre") } })
		{
			FDroneContent& One = Contents.AddDefaulted_GetRef();
			One.Id = FString(TEXT("etherfpv.base/")) + Id;
			One.Kind = Kind;
			One.TitleFr = Id;
		}
		Contents[3].Wind = 6;
		Contents[3].Gust = 9;
	}
	virtual bool IsMenu() const override { return true; }
	virtual TConstArrayView<FDroneContent> GetContents() const override { return Contents; }
	virtual FString GetCatalogError() const override { return None; }
	virtual bool HasBetaflight() const override { return true; }
	virtual FString GetSettingsFolder() const override { return {}; }
	virtual FString GetPlayerFolder() const override { return {}; }
	virtual const FString& GetLeftover() const override { return None; }
	virtual bool ReopenContents() override { return true; }
	virtual const FDroneRecords* ReadRecords(const FDroneFlightChoice& Choice) override
	{
		Asked = Choice;
		++Asks;
		return Found.GetPtrOrNull();
	}
	virtual void Fly(const FDroneFlightChoice& Choice, const FDroneFlightView& View) override
	{
		FlownMode = Choice.Mode;
		FlownChoice = Choice;
		Flown = View;
	}
	FDronePilotOptions Options;
	virtual void SetOptions(const FDronePilotOptions& In) override { Options = In; }
	virtual TUniquePtr<FDroneSimTuner> OpenTuner(const FString&, const FString&, FString& OutError) override
	{
		OutError = TEXT("aucun");
		return nullptr;
	}
	/** Le vrai atelier s'essaie dans DroneSim.Atelier : ici, seulement ce qui l'entoure. */
	int32 ShopAsks = 0;
	bool bShopClosing = false;
	virtual TUniquePtr<FDroneSimWorkshop> OpenWorkshop(FString& OutError) override
	{
		++ShopAsks;
		OutError = bShopClosing ? TEXT("") : TEXT("aucun");
		return nullptr;
	}
	virtual void CloseWorkshop(TUniquePtr<FDroneSimWorkshop>) override {}
	int32 Preparation = INDEX_NONE;
	virtual TUniquePtr<FDroneSimBench> OpenBench(const FString&, const FString&, const FString&, FString&) override { return nullptr; }
	virtual int32 ReadPrepared(const FString& Drone, const FString& World) const override { return Preparation; }
	int32 Taken = 0;
	virtual int32 TakeContents() override { return Taken; }
	virtual void Leave() override {}
	EDroneFlightStep Step = EDroneFlightStep::Reading;
	virtual EDroneFlightStep Advance() override { return Step; }
	bool bWind = false;
	virtual bool IsWindPending() const override { return bWind; }
	virtual const FString& GetFailure() const override { return None; }
	virtual void SetPaused(bool) override {}
	virtual bool IsStickLost() const override { return false; }
	bool bPauseAsked = false;
	virtual bool TakePauseAsked() override { const bool bAsked = bPauseAsked; bPauseAsked = false; return bAsked; }
	virtual void Respawn() override {}
	bool bSettingsKept = false, bSettingsReset = false;
	virtual bool AreWorldSettingsKept() const override { return bSettingsKept; }
	virtual void ResetWorldSettings() override { bSettingsReset = true; }
};
}

DRONEUI_TEST(FDroneUiLessonLinkTest, "DroneUi.LeconsLiaison")

/** La vraie liaison : sur la carte et avec le drone de la leçon, sans dégâts, dans la langue du jeu. */
bool FDroneUiLessonLinkTest::RunTest(const FString&)
{
	FFakeFlight Flight;
	FDroneLesson& One = Flight.Lessons.AddDefaulted_GetRef();
	One.Id = TEXT("etherfpv.base/lecon-1");
	One.Map = TEXT("etherfpv.base/terrain-ecole");
	One.Drone = TEXT("etherfpv.base/5inch-6s");
	One.Weather = TEXT("etherfpv.base/calme");
	One.Note = TEXT("abîmée");
	FDroneUiSimBackend Real(Flight);
	const TArray<FDroneUiLesson>* Found = Real.Lessons();
	if (!TestTrue(TEXT("lue, note comprise"), Found && Found->Num() == 1 && (*Found)[0].Note == One.Note))
	{
		return false;
	}
	for (const bool bEnglish : { true, false })
	{
		FDroneUiPrefs Prefs;
		Prefs.Language = bEnglish ? TEXT("en") : TEXT("fr");
		// Une leçon reste sur Terre, quel que soit le monde choisi pour voler.
		Prefs.Choice.World = TEXT("etherfpv.base/titan");
		Real.StartLesson((*Found)[0], Prefs);
		TestEqual(TEXT("langue du jeu"), Flight.Flown.bEnglish, bEnglish);
		Real.StartFlight(Prefs, FString());
		TestEqual(TEXT("langue d'un vol sans leçon"), Flight.Flown.bEnglish, bEnglish);
		Real.StartLesson((*Found)[0], Prefs);
	}
	TestTrue(TEXT("choix de la leçon"), Flight.FlownChoice == FDroneFlightChoice{ One.Drone, One.Map, One.Weather, One.Id, 0 });
	TestFalse(TEXT("sans fantôme"), Flight.Flown.Ghost.IsSet());
	return true;
}

DRONEUI_TEST(FDroneUiModesTest, "DroneUi.Modes")

/** Classé, non classé avec sa raison, ou libre : même réponse du faux simulateur et de la vraie liaison. */
bool FDroneUiModesTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	FFakeFlight Flight;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	const TSharedRef<FDroneUiSimBackend> Real = MakeShared<FDroneUiSimBackend>(Flight);
	// Atelier : l'ancien se ferme encore, on redemande sans rien figer ; refusé, on ne redemande plus.
	Flight.bShopClosing = true;
	Real->KeepWorkshop(true);
	TestTrue(TEXT("atelier attendu"), Real->Workshop().bBusy && Real->Workshop().bBusy && Flight.ShopAsks == 2);
	Flight.bShopClosing = false;
	TestTrue(TEXT("atelier refusé, et dit"), Real->Workshop().Problem == 12 && !Real->Workshop().bBusy && Flight.ShopAsks == 3);
	Real->KeepWorkshop(false);
	for (const auto& [Read, Told] : { TPair<int32, EDroneUiPrepared>(INDEX_NONE, EDroneUiPrepared::Unknown), TPair<int32, EDroneUiPrepared>(0, EDroneUiPrepared::Never), TPair<int32, EDroneUiPrepared>(1, EDroneUiPrepared::Ready), TPair<int32, EDroneUiPrepared>(2, EDroneUiPrepared::Changed), TPair<int32, EDroneUiPrepared>(3, EDroneUiPrepared::Damaged), TPair<int32, EDroneUiPrepared>(4, EDroneUiPrepared::ToCheck) })
	{
		Flight.Preparation = Read;
		TestTrue(TEXT("liaison : réglages du drone"), Real->Prepared(TEXT("un"), {}) == Told);
	}
	for (const TSharedRef<IDroneUiBackend>& Backend : { TSharedRef<IDroneUiBackend>(Fake), TSharedRef<IDroneUiBackend>(Real) })
	{
		const FString Who = Backend->IsDemo() ? TEXT("faux : ") : TEXT("liaison : ");
		FDroneUiModel M(Backend, DroneUiLoadTexts(TEXT("fr")));
		auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
		{
			for (const EDroneUiAction Action : Actions)
			{
				M.Do(Action, EDroneUiInput::Keyboard);
			}
		};
		Play({ Accept, Down, Accept, Down, Down, Down });
		TestEqual(Who + TEXT("calme, sans dégâts"), M.Verdict().Name, FString(TEXT("Peut être classé")));
		Play({ Right });
		TestTrue(Who + TEXT("raison du vent"), M.Verdict().Name == TEXT("Non classé") && M.Verdict().Detail.Contains(TEXT("vent")));
		Play({ Left, Down });
		TestTrue(Who + TEXT("deux modes"), M.Rows()[4].Value == TEXT("Contre-la-montre") && M.Rows()[4].Count == TEXT("1 sur 2"));
		TestFalse(Who + TEXT("carte pas encore lue : ses portiques ne sont pas niés"), M.Effect().Contains(TEXT("pas de portique")));
		Play({ Down, Right, Right });
		TestTrue(Who + TEXT("raison des dégâts"), M.Verdict().Name == TEXT("Non classé") && M.Verdict().Detail.Contains(TEXT("dégâts")));
		Play({ Up, Right });
		TestTrue(Who + TEXT("vol libre"), M.Verdict().Name == TEXT("Vol libre") && M.Verdict().Detail == TEXT("Ni note, ni chronomètre."));
		Play({ Down, Down, Down, Accept });
		TestTrue(Who + TEXT("le vol part"), M.IsLoading());
	}
	Flight.bSettingsKept = true;
	Real->ResetWorldSettings();
	TestTrue(TEXT("liaison : préréglage d'un monde"), Real->AreWorldSettingsKept() && Flight.bSettingsReset);
	FDroneUiModel Menu(Real, DroneUiLoadTexts(TEXT("fr")));
	DroneUiToPreFlight(Menu);
	TestTrue(TEXT("liaison : l'appareil reste à voir, et le menu le dit"), Menu.Verdict().Name == TEXT("Peut être classé") && Menu.Verdict().Detail.Contains(TEXT("radio ou une manette")));
	TestTrue(TEXT("faux : mode demandé"), Fake->Flown.Mode == EDroneUiMode::Free);
	TestEqual(TEXT("liaison : mode demandé"), Flight.FlownMode, FString(TEXT("etherfpv.base/vol-libre")));
	FDroneUiPrefs Race;
	Real->StartFlight(Race, TEXT("evening"));
	TestEqual(TEXT("liaison : contre-la-montre"), Flight.FlownMode, FString(TEXT("etherfpv.base/contre-la-montre")));
	const TOptional<FColor> Night = Flight.Flown.Ghost;
	Race.bNight = false;
	Real->StartFlight(Race, TEXT("evening"));
	TestTrue(TEXT("liaison : par défaut, caméra du drone et plein volume"), !Flight.Options.FieldOfView && !Flight.Options.CameraTilt && Flight.Options.MotorVolume == 1 && Flight.Options.WindVolume == 1 && Flight.Options.Rain == 3);
	Race.Device = TEXT("1234:5678:Radio");
	Race.Options[EDroneUiOption::Fov] = 100;
	Race.Options[EDroneUiOption::Tilt] = 0;
	Race.Options[EDroneUiOption::General] = 50;
	Race.Options[EDroneUiOption::Motors] = 40;
	Race.Options[EDroneUiOption::Rain] = 1;
	Real->StartFlight(Race, TEXT("evening"));
	TestTrue(TEXT("liaison : appareil, caméra et volumes du pilote"), Flight.Options.Device == Race.Device && Flight.Options.FieldOfView == 100.0 && Flight.Options.CameraTilt == 0.0
		&& FMath::IsNearlyEqual(Flight.Options.MotorVolume, 0.2f) && FMath::IsNearlyEqual(Flight.Options.WindVolume, 0.5f));
	TestEqual(TEXT("liaison : pluie dans l'air seulement"), Flight.Options.Rain, 1);
	TestTrue(TEXT("liaison : fantôme de la couleur du thème"), Night && Flight.Flown.Ghost && *Night != *Flight.Flown.Ghost);
	Race.bGhost = false;
	Real->StartFlight(Race, TEXT("evening"));
	TestFalse(TEXT("liaison : fantôme masqué"), Flight.Flown.Ghost.IsSet());
	TestTrue(TEXT("liaison : ambiance, style réaliste par défaut"), Flight.Flown.Look == TEXT("evening") && !Flight.Flown.bManga && !Flight.Flown.bEnglish);
	Race.bManga = true;
	Real->StartFlight(Race, TEXT("clear"));
	TestTrue(TEXT("liaison : manga"), Flight.Flown.Look == TEXT("clear") && Flight.Flown.bManga);
	// Le monde d'un inconnu n'est jamais classé en vol : le menu ne promet pas le contraire.
	FDroneContent World;
	World.Kind = TEXT("world");
	World.Id = TEXT("ami.monde/ailleurs");
	World.bCommunity = true;
	Flight.Contents.Add(World);
	FDroneUiChoice Away = FDroneUiPrefs().Choice;
	Away.Mode = EDroneUiMode::TimeTrial;
	Away.World = World.Id;
	const FDroneUiVerdict Verdict = FDroneUiSimBackend(Flight).Check(Away);
	TestTrue(TEXT("monde d'un inconnu : non classé, avec sa raison"), Verdict.Kind == FDroneUiVerdict::EKind::Unranked && Verdict.Reason.Key == TEXT("verdict.non_classe.monde"));
	// Interrupteur de la radio : il ouvre la pause, une seule fois.
	Flight.Step = EDroneFlightStep::Flying;
	FDroneUiSimBackend Flying(Flight);
	Flying.Poll();
	auto Asked = [&] { return Flying.Poll()->Kind == FDroneUiFlightEvent::EKind::PauseAsked; };
	TestFalse(TEXT("pas de pause demandée"), Asked());
	Flight.bPauseAsked = true;
	TestTrue(TEXT("pause par la radio"), Asked());
	TestFalse(TEXT("une seule fois"), Asked());
	// Jeu sans ce mode : le vol libre reste seul.
	Flight.Contents.RemoveAt(4);
	TestFalse(TEXT("mode absent du catalogue"), FDroneUiSimBackend(Flight).HasTimeTrial());
	return true;
}

DRONEUI_TEST(FDroneUiWorldsTest, "DroneUi.Mondes")

/** Terre par défaut ; un drone, un mode ou une météo inadaptés sont annoncés avant le vol, avec quoi prendre ; « non calé » reste visible ; choix gardé. */
bool FDroneUiWorldsTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	constexpr int32 World = (int32)EDroneUiRow::World;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	const FString Mars = TEXT("etherfpv.demo/mars"), Martian = TEXT("etherfpv.demo/martien");
	{
		FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
		DroneUiToPreFlight(M);
		TestTrue(TEXT("aucun autre monde : la Terre, sans choix"), M.Rows()[World].Value == TEXT("Terre") && M.Rows()[World].Count.IsEmpty());
	}
	DroneUiAddWorlds(*Fake);
	FDroneUiPrefs Kept;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	M.OnPrefs = [&](const FDroneUiPrefs& Now) { Kept = Now; return true; };
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
	};
	auto Says = [&](const TCHAR* What) { return M.Verdict().Detail.Contains(What); };
	DroneUiToPreFlight(M);
	TestTrue(TEXT("Terre par défaut"), M.Choice().World.IsEmpty() && M.Rows()[World].Value == TEXT("Terre") && M.Rows()[World].Count == TEXT("1 sur 3"));
	Play({ Back, Up, Right, Down, Accept });
	TestTrue(TEXT("drone choisi d'abord : son monde le suit"), M.Screen() == EDroneUiScreen::PreFlight && M.Choice().Drone == Martian && M.Choice().World == Mars && M.Verdict().Name != TEXT("Vol impossible"));
	M.Hover(World);
	Play({ Left });
	TestTrue(TEXT("drone martien sur Terre : dit, avec un autre drone"), M.Choice().Drone == Martian && Says(TEXT("fait pour un autre air")) && Says(TEXT("5 pouces 6S")));
	Play({ Back, Up, Left, Down, Accept });
	TestTrue(TEXT("Terre gardée"), M.Choice().World.IsEmpty());
	TestNotEqual(TEXT("drone de la Terre : rien à dire"), M.Verdict().Name, FString(TEXT("Vol impossible")));

	M.Hover(World);
	Play({ Right });
	TestTrue(TEXT("Mars, non calé"), M.Choice().World == Mars && M.Rows()[World].Value == TEXT("Mars, non calé"));
	TestTrue(*M.Effect(), M.Effect().Contains(TEXT("3,73")) && M.Effect().Contains(TEXT("7 m/s au plus")) && M.Effect().Contains(TEXT("Calculé, non calé")) && M.Effect().Contains(TEXT("Phrase de Mars")));
	TestTrue(TEXT("drone inadapté : dit, avec le drone conseillé"), M.Choice().Drone == Fake->FakeDrones[0].Id && Says(TEXT("Mars")) && Says(TEXT("Drone martien")));
	M.Click((int32)EDroneUiRow::Go);
	TestEqual(TEXT("et le vol ne part pas"), Fake->Flights, 0);
	M.Hover((int32)EDroneUiRow::Map);
	TestTrue(TEXT("parcours contrôlé sur Terre"), M.Effect().Contains(TEXT("pour la Terre seulement")));
	M.Hover((int32)EDroneUiRow::Look);
	TestEqual(TEXT("ciel du monde"), M.Effect(), FString(TEXT("Ciel imposé par le monde")));
	Play({ Back, Up, Right, Down, Accept });
	M.Hover((int32)EDroneUiRow::Weather);
	Fake->FakeWeathers[0].Fall = FDroneUiWeather::EFall::Rain;
	TestFalse(TEXT("aucune pluie annoncée hors de la Terre"), M.Effect().Contains(TEXT("Pluie")));
	Fake->FakeWeathers[0].Fall = FDroneUiWeather::EFall::None;
	Play({ Right });
	TestTrue(TEXT("rafales trop fortes : dites, avec la limite"), Says(TEXT("Trop de vent")) && Says(TEXT("7 m/s au plus")));
	Play({ Left });
	M.Click((int32)EDroneUiRow::Go);
	TestTrue(TEXT("monde et drone partent ensemble, en course aussi"), Fake->Flights == 1 && Fake->Flown.Mode == EDroneUiMode::TimeTrial && Fake->Flown.World == Mars && Fake->Flown.Drone == Martian);
	Play({ Back, Back, Back });
	TestTrue(TEXT("mention à l'accueil"), M.Subtitle().StartsWith(TEXT("Mars (non calé) : ")));
	FDroneUiPrefs Read;
	TestTrue(TEXT("gardé, sans perdre une clé inconnue"), Read.Read(Kept.Write() + TEXT("volume = \"3\"\n")) && Read.Choice.World == Mars && Read.Write().Contains(TEXT("volume = \"3\"")));
	TestFalse(TEXT("Terre : rien d'écrit"), FDroneUiPrefs().Write().Contains(TEXT("world")));

	for (const EDroneUiMode Against : { EDroneUiMode::Versus, EDroneUiMode::Duel })
	{
		Fake->bVersus = Fake->bDuel = true;
		FDroneUiPrefs Race;
		Race.Choice.World = Mars;
		Race.Choice.Drone = Martian;
		Race.Choice.Mode = Against;
		FDroneUiModel Far(Fake, DroneUiLoadTexts(TEXT("fr")), Race);
		DroneUiToPreFlight(Far);
		TestTrue(TEXT("adversaires sur Mars : refusés, et dit"), Far.Verdict().Detail.Contains(TEXT("que sur Terre")));
		Fake->bVersus = Fake->bDuel = false;
	}

	// Avec le drone de la Terre encore choisi : ce sont les réglages de Mars, pour son drone.
	for (const FString& Where : { Mars, FString() })
	{
		FDroneUiPrefs Trip;
		Trip.Choice.World = Where;
		Trip.Choice.Drone = Fake->FakeDrones[0].Id;
		FDroneUiModel Tuned(Fake, DroneUiLoadTexts(TEXT("fr")), Trip);
		for (const EDroneUiAction Action : { Down, Down, Down, Down, Accept, Down, Down, Down, Down, Down, Accept })
		{
			Tuned.Do(Action, EDroneUiInput::Keyboard);
		}
		TestTrue(TEXT("écran Betaflight : réglages du monde choisi"), Tuned.Screen() == EDroneUiScreen::Betaflight && Fake->TunedWorld == Where && Fake->TunedDrone == (Where.IsEmpty() ? Fake->FakeDrones[0].Id : Martian));
		TestEqual(TEXT("et l'écran le dit"), Tuned.Subtitle().Contains(TEXT("ce monde seulement (Mars)")), !Where.IsEmpty());
	}

	Play({ Accept, Up, Left, Down, Accept });
	M.Hover(World);
	Play({ Right, Right });
	TestTrue(TEXT("Lune : pas d'air, donc vol libre"), M.Effect().Contains(TEXT("aucun air")) && Says(TEXT("vol libre")));
	M.Hover((int32)EDroneUiRow::Mode);
	Play({ Right });
	TestEqual(TEXT("vol libre accepté"), M.Verdict().Name, FString(TEXT("Vol libre")));
	Fake->FakeWorlds.Reset();
	M.Tick(0);
	TestTrue(TEXT("monde disparu : montré, jamais remplacé par la Terre"), M.Rows()[World].Value == TEXT("lune, manquant") && Says(TEXT("etherfpv.demo/lune")));
	M.Hover(World);
	Play({ Right });
	TestTrue(TEXT("retour sur Terre"), M.Choice().World.IsEmpty() && M.Rows()[World].Value == TEXT("Terre"));

	// La vraie liaison.
	FFakeFlight Flight;
	FDroneContent One;
	One.Id = TEXT("etherfpv.base/lune");
	One.Kind = TEXT("world");
	One.TitleFr = TEXT("Lune");
	One.World.Drone = Flight.Contents[1].Id;
	One.World.Gravity = 1.62;
	Flight.Contents.Add(One);
	One.Id = TEXT("etherfpv.base/titan");
	One.World.Density = 5.4;
	One.World.WindMax = 3;
	Flight.Contents.Add(One);
	Flight.Contents[1].EarthProblem = TEXT("autre air");
	FDroneUiSimBackend Real(Flight);
	TestTrue(TEXT("liaison : mondes lus"), Real.Worlds().Num() == 2 && !Real.Worlds()[0].bAir && Real.Worlds()[1].bAir && Real.Worlds()[1].WindMax == 3 && Real.Worlds()[1].Drone == Flight.Contents[1].Id && Real.Drones()[0].EarthProblem == TEXT("autre air"));
	FDroneUiPrefs Trip;
	Trip.Choice.World = One.Id;
	Real.Check(Trip.Choice);
	TestEqual(TEXT("liaison : records de ce monde"), Flight.Asked.World, One.Id);
	Real.StartFlight(Trip, TEXT("clear"));
	TestEqual(TEXT("liaison : vol sur ce monde"), Flight.FlownChoice.World, One.Id);
	FDroneFlightChoice Earth = Flight.Asked;
	Earth.World.Reset();
	TestFalse(TEXT("deux mondes : deux choix"), Earth == Flight.Asked);
	return true;
}

DRONEUI_TEST(FDroneUiLookTest, "DroneUi.Ambiance")

/** Ambiance gardée par carte ; une météo qui a son ciel l'impose, sans effacer le choix. */
bool FDroneUiLookTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	constexpr int32 Look = (int32)EDroneUiRow::Look;
	FFakeFlight Flight;
	FDroneContent Second = Flight.Contents[0];
	Second.Id = TEXT("etherfpv.base/bando");
	Second.Looks = { TEXT("overcast"), TEXT("evening"), TEXT("aurore"), TEXT("night") };
	Flight.Contents.Insert(Second, 1);
	FDroneUiPrefs Kept;
	auto Open = [&](FDroneUiPrefs Prefs)
	{
		TSharedRef<FDroneUiModel> M = MakeShared<FDroneUiModel>(MakeShared<FDroneUiSimBackend>(Flight), DroneUiLoadTexts(TEXT("fr")), Prefs);
		M->OnPrefs = [&](const FDroneUiPrefs& Now) { Kept = Now; return true; };
		DroneUiToPreFlight(*M);
		return M;
	};
	TSharedRef<FDroneUiModel> M = Open({});
	TestTrue(TEXT("carte sans ambiance : clair, sans choix"), M->Rows()[Look].Value == TEXT("Clair") && M->Rows()[Look].Count.IsEmpty() && M->Look() == TEXT("clear"));
	FDroneUiPrefs Bando;
	Bando.Choice.Map = Second.Id;
	M = Open(Bando);
	TestTrue(TEXT("la première par défaut, l'inconnue pas proposée"), M->Rows()[Look].Value == TEXT("Couvert") && M->Rows()[Look].Count == TEXT("1 sur 3"));
	M->Hover(Look);
	M->Do(Right, EDroneUiInput::Keyboard);
	TestEqual(TEXT("soir choisi"), M->Look(), FString(TEXT("evening")));
	FDroneUiPrefs Read;
	TestTrue(TEXT("gardé dans le fichier"), Read.Read(Kept.Write()) && Read == Kept && Open(Read)->Look() == TEXT("evening"));
	M->Do(Right, EDroneUiInput::Keyboard);
	TestTrue(TEXT("nuit : une image, pas une autorisation"), M->Look() == TEXT("night") && M->Rows()[Look].Value == TEXT("Nuit") && M->Effect().Contains(TEXT("pas une autorisation de voler de nuit")));
	for (FDroneContent& One : Flight.Contents)
	{
		One.bOwnSky = One.Kind == TEXT("weather");
	}
	M = Open(Read);
	M->Hover(Look);
	TestTrue(TEXT("ciel de la météo : clair, dit"), M->Look() == TEXT("clear") && M->Rows()[Look].Count.IsEmpty() && M->Effect() == TEXT("Ciel imposé par la météo"));
	M->Do(Right, EDroneUiInput::Keyboard);
	TestEqual(TEXT("le choix du pilote reste"), M->Prefs().Looks.FindRef(Second.Id), FString(TEXT("evening")));
	TestTrue(TEXT("style inconnu : réaliste, sans erreur"), Read.Read(TEXT("style = \"aquarelle\"")) && !Read.bManga && Read.Read(TEXT("style = \"manga\"")) && Read.bManga);
	return true;
}

DRONEUI_TEST(FDroneUiAdviceTest, "DroneUi.DroneConseille")

/** Une carte d'intérieur conseille son petit drone, sans jamais remplacer celui du pilote. */
bool FDroneUiAdviceTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiDrone Small;
	Small.Id = TEXT("etherfpv.demo/petit");
	Small.Name = TEXT("Petit drone");
	Fake->FakeDrones.Add(Small);
	// 0 : dehors, 1 : dedans, 2 : dedans, pour un drone qui n'est pas installé.
	Fake->FakeMaps[1].Drone = Small.Id;
	FDroneUiMap Third = Fake->FakeMaps[1];
	Third.Id = TEXT("etherfpv.demo/autre");
	Third.Drone = TEXT("ailleurs.dlc/absent");
	Fake->FakeMaps.Add(Third);
	const FString Big = Fake->FakeDrones[0].Id;
	FDroneUiPrefs Kept;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	M.OnPrefs = [&](const FDroneUiPrefs& Now) { Kept = Now; return true; };
	DroneUiToPreFlight(M);
	auto Press = [&](EDroneUiRow Row, EDroneUiAction Action) { M.Hover((int32)Row); M.Do(Action, EDroneUiInput::Keyboard); };
	auto Says = [&](EDroneUiRow Row, const TCHAR* What) { M.Hover((int32)Row); return M.Effect().Contains(What); };
	const TCHAR* Advice = TEXT("Carte faite pour");
	TestFalse(TEXT("dehors : rien à conseiller"), Says(EDroneUiRow::Map, Advice) || Says(EDroneUiRow::Drone, Advice));
	Press(EDroneUiRow::Map, Right);
	TestEqual(TEXT("dedans : le sien reste"), M.Choice().Drone, Big);
	TestTrue(TEXT("averti sur la carte et sur le drone"), Says(EDroneUiRow::Map, TEXT("Petit drone")) && Says(EDroneUiRow::Drone, TEXT("Petit drone")));
	Press(EDroneUiRow::Drone, Right);
	TestTrue(TEXT("ici, le drone se lit seulement"), M.Choice().Drone == Big && M.Rows()[(int32)EDroneUiRow::Drone].Count.IsEmpty());
	Press(EDroneUiRow::Drone, Accept);
	TestTrue(TEXT("valider ramène à son choix"), M.Screen() == EDroneUiScreen::Hangar);
	for (const EDroneUiAction Action : { Up, Right, Down, Accept })
	{
		M.Do(Action, EDroneUiInput::Keyboard);
	}
	TestTrue(TEXT("le bon drone : plus rien à conseiller"), M.Choice().Drone == Small.Id && !Says(EDroneUiRow::Map, Advice) && !Says(EDroneUiRow::Drone, Advice));
	Press(EDroneUiRow::Map, Right);
	TestTrue(TEXT("drone conseillé absent : le sien, et le nom de l'autre"), M.Choice().Drone == Small.Id && Says(EDroneUiRow::Map, TEXT("absent")));
	Press(EDroneUiRow::Map, Right);
	TestEqual(TEXT("dehors : toujours le sien"), M.Choice().Drone, Small.Id);
	FDroneUiPrefs Old;
	TestTrue(TEXT("fichier d'une version où la carte changeait le drone"), Old.Read(Kept.Write() + TEXT("own_drone = \"etherfpv.demo/ancien\"\n")) && Old == Kept && !Old.Write().Contains(TEXT("own_drone")));

	// Drone d'un autre monde, dedans : le menu conseille celui de la carte, pas le premier de la liste.
	FDroneUiDrone Martian = Small;
	Martian.Id = TEXT("etherfpv.demo/martien");
	Martian.EarthProblem = TEXT("autre air");
	Fake->FakeDrones.Add(Martian);
	FDroneUiPrefs Lost;
	Lost.Choice.Map = Fake->FakeMaps[1].Id;
	Lost.Choice.Drone = Martian.Id;
	FDroneUiModel Inside(Fake, DroneUiLoadTexts(TEXT("fr")), Lost);
	DroneUiToPreFlight(Inside);
	const FString Refusal = Inside.Verdict().Detail;
	TestTrue(Refusal, Refusal.Contains(TEXT("autre air")) && Refusal.Contains(TEXT("Petit drone")));
	return true;
}

DRONEUI_TEST(FDroneUiRecordsTest, "DroneUi.Records")

/** Record à battre avant le vol : lu sans geste du pilote, un par pilotage, jamais celui d'autres choix. */
bool FDroneUiRecordsTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	FFakeFlight Flight;
	Flight.Found.Reset();
	FDroneUiModel M(MakeShared<FDroneUiSimBackend>(Flight), DroneUiLoadTexts(TEXT("fr")));
	auto Says = [&](const TCHAR* What) { return M.Verdict().Detail.Contains(What); };
	DroneUiToPreFlight(M);
	TestTrue(TEXT("lecture en cours : dite, sans bloquer le vol"), M.Verdict().Name == TEXT("Peut être classé") && Says(TEXT("Lecture")));
	M.Tick(0);
	const uint32 Quiet = M.Revision();
	M.Tick(0);
	TestEqual(TEXT("rien de neuf : l'écran n'est pas refait"), M.Revision(), Quiet);
	Flight.Found = FDroneRecords();
	M.Tick(0);
	TestTrue(TEXT("réponse montrée sans geste"), M.Revision() != Quiet && Says(TEXT("Aucun record")));
	const int32 Asks = Flight.Asks;
	for (int32 i = 0; i < 10; ++i)
	{
		M.Tick(0);
	}
	TestEqual(TEXT("réponse reçue : plus rien n'est recalculé"), Flight.Asks, Asks);
	TestTrue(TEXT("question : les choix du vol"), Flight.Asked.Mode == TEXT("etherfpv.base/contre-la-montre") && Flight.Asked.Weather == TEXT("etherfpv.base/calme") && Flight.Asked.Damage == 0);
	Flight.Found->bOtherMap = true;
	TestTrue(TEXT("ancien record d'une autre version de la carte : dit"), Says(TEXT("autre version de cette carte")) && !Says(TEXT("Aucun record")));
	Flight.Found->Best = { { 24318999999, false, false }, { 65004000000, true, true } };
	TestTrue(TEXT("coupé au millième, comme en vol"), Says(TEXT("24,318 s en acro, radio")));
	TestFalse(TEXT("un record ici : l'ancien ne compte plus"), Says(TEXT("autre version")));
	TestTrue(TEXT("assisté à part, minutes"), Says(TEXT("1:05,004 assisté, manette")));
	Flight.Found->Error = TEXT("cassé");
	TestTrue(TEXT("illisibles : dit, le vol reste possible"), Says(TEXT("illisibles : cassé")) && M.Verdict().Name == TEXT("Peut être classé"));
	Flight.Found = FDroneRecords();
	Flight.Found->bHasCourse = false;
	TestTrue(TEXT("carte sans parcours : ne peut pas être classée"), M.Verdict().Name == TEXT("Vol impossible") && Says(TEXT("vol libre")));
	Flight.Found->bHasCourse = true;
	Flight.Found->bTooBig = true;
	TestTrue(TEXT("drone trop grand : pas de course"), M.Verdict().Name == TEXT("Vol impossible") && Says(TEXT("trop grand")));
	Flight.Found->bTooBig = false;
	Flight.Found->Best = { { 30000000000, false, false } };
	for (int32 i = 0; i < 3; ++i)
	{
		M.Do(Down, EDroneUiInput::Keyboard);
	}
	M.Do(Right, EDroneUiInput::Keyboard);
	TestTrue(TEXT("dans le vent aussi, le record de ces choix"), M.Verdict().Name == TEXT("Non classé") && Says(TEXT("vent")) && Says(TEXT("30,000 s")));
	M.Do(Left, EDroneUiInput::Keyboard);
	M.Do(Down, EDroneUiInput::Keyboard);
	M.Do(Down, EDroneUiInput::Keyboard);
	M.Do(Right, EDroneUiInput::Keyboard);
	TestTrue(TEXT("dégâts : non classé"), M.Verdict().Name == TEXT("Non classé") && Flight.Asked.Damage == 1);
	Flight.Found->bCanBeDamaged = false;
	TestTrue(TEXT("drone qui ne peut pas s'abîmer : classé"), M.Verdict().Name == TEXT("Peut être classé"));
	return true;
}

DRONEUI_TEST(FDroneUiWallsTest, "DroneUi.VentMurs")

/** Le vent suivra-t-il les murs de la carte : dit avant le vol, dans les deux modes, et pendant son calcul. */
bool FDroneUiWallsTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	for (const EDroneUiMode Mode : { EDroneUiMode::Free, EDroneUiMode::TimeTrial })
	{
		FFakeFlight Flight;
		Flight.Found.Reset();
		FDroneUiPrefs Prefs;
		Prefs.Choice.Mode = Mode;
		const TSharedRef<FDroneUiSimBackend> Real = MakeShared<FDroneUiSimBackend>(Flight);
		FDroneUiModel M(Real, DroneUiLoadTexts(TEXT("fr")), Prefs);
		auto Says = [&](const TCHAR* What) { return M.Effect().Contains(What); };
		for (const EDroneUiAction Action : { Accept, Down, Accept, Down, Down, Down })
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
		TestFalse(TEXT("calme : rien à dire"), Says(TEXT("murs")));
		M.Do(Right, EDroneUiInput::Keyboard);
		TestTrue(TEXT("calcul en cours"), Says(TEXT("calcul en cours")));
		M.Tick(0);
		const uint32 Quiet = M.Revision();
		Flight.Found = FDroneRecords();
		Flight.Found->bWallWind = true;
		M.Tick(0);
		TestTrue(TEXT("réponse montrée sans geste"), M.Revision() != Quiet && Says(TEXT("suit les murs et les arbres")) && Says(TEXT("trop fort ou faible")));
		Flight.Found->bWallWind = false;
		TestTrue(TEXT("carte sans abri"), Says(TEXT("n’abritent pas ici")));
		Flight.Found->Error = TEXT("cassé");
		TestFalse(TEXT("carte illisible : rien d'affirmé"), Says(TEXT("murs")) || Says(TEXT("Murs")));
		Flight.Step = EDroneFlightStep::Starting;
		Flight.bWind = true;
		TestEqual(TEXT("vent en calcul au chargement"), Real->Poll()->Message.Key, FString(TEXT("chargement.vent")));
		Flight.bWind = false;
		TestEqual(TEXT("puis Betaflight"), Real->Poll()->Message.Key, FString(TEXT("chargement.betaflight")));
	}
	return true;
}
#endif
