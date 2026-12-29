// Copyright 2026 etherFPV contributors. Apache-2.0.
/** « Établi », avec le faux jeu. */
#include "DroneUiTestTools.h"

#if WITH_DEV_AUTOMATION_TESTS
DRONEUI_TEST(FDroneUiBenchTest, "DroneUi.Etabli")

/** Betaflight n'a qu'un maître à la fois ; ce que le logiciel fait se dit ; rien ne se perd sans avertir. */
bool FDroneUiBenchTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	const FDroneUiTexts French = DroneUiLoadTexts(TEXT("fr"));
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	FDroneUiModel M(Fake, French);
	FDroneUiBench& Real = Fake->FakeBench;
	double Now = 0;
	auto Play = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M.Do(Action, EDroneUiInput::Keyboard);
		}
		M.Tick(Now += 0.1);
	};
	auto Press = [&](EDroneUiBenchRow Row)
	{
		M.Hover((int32)Row);
		Play({ Accept });
	};
	auto Value = [&](EDroneUiBenchRow Row) { return M.Rows()[(int32)Row].Value; };
	auto Says = [&](const TCHAR* Key) { return M.Subtitle() == French.Get(Key); };
	auto Reopen = [&]
	{
		M.Hover((int32)EDroneUiHangar::Betaflight);
		Play({ Accept });
	};
	Play({ Accept });
	Reopen();
	TestTrue(TEXT("le drone choisi est sur l'établi"), M.Screen() == EDroneUiScreen::Bench && Fake->BenchDrone == M.Choice().Drone + TEXT("|") && !Fake->bTunerKept);
	TestTrue(TEXT("mention"), M.Banner().Contains(TEXT("non réalisé ni approuvé par Betaflight")));
	TestTrue(TEXT("au départ"), Value(EDroneUiBenchRow::Usb) == TEXT("Branché, 2026.12.2") && Value(EDroneUiBenchRow::Link) == TEXT("Libre") && Value(EDroneUiBenchRow::Save) == TEXT("Aucune reçue"));

	// Les manches vont au drone, pas au menu.
	Fake->FakeStick = FVector2D(0, -1);
	M.Tick(Now += 1);
	M.PadStick(FVector2D(0, -1), Now += 1);
	TestEqual(TEXT("manches poussés : la sélection reste"), M.Selected(), 0);
	Fake->FakeStick.Reset();

	const FString Site = TEXT("https://app.betaflight.com/?connect=ws://127.0.0.1:5761");
	Press(EDroneUiBenchRow::Web);
	TestTrue(TEXT("site officiel ouvert, rien de copié"), Fake->Site == Site && Fake->Copied.IsEmpty() && Says(TEXT("etabli.site")));
	Fake->bAppOpens = false;
	Press(EDroneUiBenchRow::Web);
	TestTrue(TEXT("pas de navigateur : adresse copiée"), Fake->Copied == Site && Says(TEXT("etabli.site.refuse")));
	Fake->bAppOpens = true;
	Press(EDroneUiBenchRow::App);
	TestTrue(TEXT("logiciel ouvert"), Fake->AppOpened == 1 && Says(TEXT("etabli.ouvert")));
	Fake->bAppOpens = false;
	Press(EDroneUiBenchRow::App);
	TestTrue(TEXT("ouverture refusée, dite"), Says(TEXT("etabli.refuse")));
	Real.App = EDroneUiApp::Connected;
	Real.Motors[2] = 37;
	M.Tick(Now += 0.1);
	TestTrue(TEXT("connecté, ordres montrés"), Value(EDroneUiBenchRow::Link) == TEXT("Connecté") && Value(EDroneUiBenchRow::Motors) == TEXT("0 · 0 · 37 · 0 %"));
	Press(EDroneUiBenchRow::App);
	TestTrue(TEXT("un seul logiciel"), Fake->AppOpened == 2 && Says(TEXT("etabli.deja")));
	Fake->Site.Empty();
	Press(EDroneUiBenchRow::Web);
	TestTrue(TEXT("pas de second client"), Fake->Site.IsEmpty() && Says(TEXT("etabli.deja")));
	Press(EDroneUiBenchRow::Quick);
	TestTrue(TEXT("réglages rapides refusés tant qu'il est connecté"), M.Screen() == EDroneUiScreen::Bench && Says(TEXT("etabli.encore")));
	Play({ Back });
	TestTrue(TEXT("premier retour : averti"), M.Screen() == EDroneUiScreen::Bench && Says(TEXT("etabli.quitter")));
	Play({ Down, Back });
	TestTrue(TEXT("averti de nouveau après un autre geste"), M.Screen() == EDroneUiScreen::Bench);
	Play({ Back });
	TestTrue(TEXT("second retour : débranché"), M.Screen() == EDroneUiScreen::Hangar && Fake->BenchDrone.IsEmpty());

	// Chaque fin d'une sauvegarde a sa phrase, et son heure reste.
	Real.App = EDroneUiApp::Free;
	Reopen();
	const TPair<EDroneUiSaved, const TCHAR*> Ends[] = { { EDroneUiSaved::Kept, TEXT("etabli.gardee") }, { EDroneUiSaved::Unchanged, TEXT("etabli.identique") }, { EDroneUiSaved::Restored, TEXT("etabli.reprise") } };
	for (const auto& [Last, Key] : Ends)
	{
		++Real.News;
		Real.Last = Last;
		M.Tick(Now += 0.1);
		TestTrue(Key, Says(Key) && Value(EDroneUiBenchRow::Save) == TEXT("Aucune reçue"));
	}
	Fake->bAppOpens = true;
	Fake->Site.Empty();
	Real.bOpenNetwork = true;
	M.Tick(Now += 0.1);
	Press(EDroneUiBenchRow::Web);
	TestTrue(TEXT("sans relais : le site reste fermé, et c'est dit"), Fake->Site.IsEmpty() && Says(TEXT("etabli.site.ferme")));
	Real.bOpenNetwork = false;
	Real.bShut = true;
	M.Tick(Now += 0.1);
	Press(EDroneUiBenchRow::Web);
	TestTrue(TEXT("port pris : pareil"), Fake->Site.IsEmpty() && Says(TEXT("etabli.occupe.detail")));
	Real.bShut = false;
	Real.When = FDateTime(2026, 12, 29, 14, 5, 9);
	Real.bSwitch = true;
	M.Tick(Now += 0.1);
	TestTrue(TEXT("heure de la sauvegarde ; interrupteur levé, dit"), Value(EDroneUiBenchRow::Save) == TEXT("14:05:09") && Says(TEXT("etabli.interrupteur")));
	Real.bSwitch = false;
	Real.bRepair = true;
	M.Tick(Now += 0.1);
	TestTrue(TEXT("réparer proposé"), Says(TEXT("etabli.reparer")));
	Press(EDroneUiBenchRow::Quick);
	TestTrue(TEXT("réglages rapides : établi débranché avant"), M.Screen() == EDroneUiScreen::Betaflight && Fake->BenchDrone.IsEmpty() && Fake->bTunerKept);
	Play({ Accept, Right, Back });
	M.Hover(6);
	Play({ Accept });
	TestTrue(TEXT("brouillon : l'établi attend, et c'est dit"), M.Screen() == EDroneUiScreen::Betaflight && Says(TEXT("betaflight.brouillon")));
	Play({ Up, Up, Up, Up, Accept });
	Fake->FakeTuner.bBusy = Fake->FakeTuner.bHasTuning = true;
	M.Tick(Now += 0.1);
	M.Hover(6);
	Play({ Accept });
	TestTrue(TEXT("envoi en cours : jamais abandonné"), M.Screen() == EDroneUiScreen::Betaflight);
	Fake->FakeTuner.bBusy = false;
	M.Tick(Now += 0.1);
	Play({ Accept });
	TestTrue(TEXT("puis l'établi s'ouvre"), M.Screen() == EDroneUiScreen::Bench && !Fake->bTunerKept);
	Play({ Back });

	// Logiciel absent : l'adresse officielle, rien ne s'ouvre. Échec et port pris se disent.
	Real = { .bFailed = true, .bShut = true };
	Fake->AppOpened = 0;
	Reopen();
	TestTrue(TEXT("échec dit"), Says(TEXT("etabli.echec.detail")) && Value(EDroneUiBenchRow::Usb) == TEXT("Échec") && Value(EDroneUiBenchRow::Link) == TEXT("Port occupé"));
	Press(EDroneUiBenchRow::App);
	TestTrue(TEXT("adresse officielle copiée"), Fake->Copied == TEXT("https://github.com/betaflight/betaflight-app/releases") && !Fake->AppOpened && Says(TEXT("etabli.copie")));
	Real.bInstalled = true;
	Press(EDroneUiBenchRow::App);
	TestTrue(TEXT("installé entre-temps : ouvert"), Fake->AppOpened == 1);
	Play({ Back });
	Real = { .bFailed = true, .News = 1, .Last = EDroneUiSaved::Restored };
	Reopen();
	TestTrue(TEXT("arrêt pendant une sauvegarde : déjà réparé, et dit"), Says(TEXT("etabli.reprise.arret")));
	Play({ Back });

	// Réglages abîmés ou Betaflight absent : l'écran qui répare, pas l'établi.
	Fake->FakePrepared = EDroneUiPrepared::Damaged;
	Play({ Back, Accept });
	Reopen();
	TestTrue(TEXT("abîmés : réparer d'abord"), M.Screen() == EDroneUiScreen::Betaflight);
	return true;
}
#endif
