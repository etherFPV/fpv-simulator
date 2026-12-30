// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Atelier, avec le faux jeu. */
#include "DroneSimWorkshop.h"
#include "DroneUiTestTools.h"

#if WITH_DEV_AUTOMATION_TESTS
namespace DroneUiWorkshopTests
{
using enum EDroneUiAction;
enum ERow { Tab, Craft, Prop, Motor, Battery, Keep, Details, Check, Fly };
/** Onglet Forme : garder, détails et voler y sont aussi. */
enum EShapeRow { Layout = 1, Front, Rear, BatteryPlace, Camera, ShapeKeep, ShapeDetails, ShapeFly };
/** Dernière ligne des détails. */
constexpr int32 Origin = 8;

struct FShop
{
	TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	TSharedPtr<FDroneUiModel> Menu;

	explicit FShop(const TCHAR* Language = TEXT("fr"), void (*Setup)(FDroneUiFakeBackend&) = nullptr)
	{
		if (Setup)
		{
			Setup(*Fake);
		}
		FDroneUiPrefs Prefs;
		Prefs.Language = Language;
		Menu = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(Language), Prefs);
		Play({ Down, Down, Accept });
	}
	FDroneUiModel& M() { return *Menu; }
	void Play(std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			M().Do(Action, EDroneUiInput::Gamepad);
		}
	}
	/** Haut et bas seulement, comme à la radio. */
	void Go(int32 Row)
	{
		for (int32 i = 0; i < 9 && M().Selected() != Row; ++i)
		{
			Play({ M().Selected() < Row ? Down : Up });
		}
	}
	void Press(int32 Row)
	{
		Go(Row);
		Play({ Accept });
	}
	FString Value(int32 Row) { return M().Rows()[Row].Value; }
	bool In(EDroneUiScreen Screen) { return M().Screen() == Screen; }
	FDroneUiWorkshop& W() { return Fake->FakeWorkshop; }
};
}
using DroneUiWorkshopTests::FShop;

DRONEUI_TEST(FDroneUiWorkshopTest, "DroneUi.Atelier")

/** Haut, bas, valider et retour suffisent pour composer, garder, vérifier et voler ; le retour sort de partout. */
bool FDroneUiWorkshopTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	TestTrue(TEXT("ouvert"), P.In(EDroneUiScreen::Workshop) && P.Fake->bWorkshopKept && P.M().Rows().Num() == 9);
	P.Press(Battery);
	TestTrue(TEXT("pièce en cours de choix"), P.M().IsEditing());
	P.Play({ Down, Back });
	TestTrue(TEXT("choix annulé, pièce d'avant"), P.In(EDroneUiScreen::Workshop) && P.Value(Battery).Contains(TEXT("1300 mAh")) && P.W().Draft.Parts[2] == 0);
	P.Play({ Accept, Down, Accept });
	TestTrue(TEXT("pièce changée, décrite par ses mesures"), P.Value(Battery) == TEXT("6S 1480 mAh, 236 g") && P.W().Draft.Parts[2] == 1);
	P.Press(Fly);
	TestTrue(TEXT("à garder d'abord, et dit"), P.In(EDroneUiScreen::Workshop) && P.M().Effect().Contains(TEXT("Garde d’abord")));
	P.Press(Check);
	TestTrue(TEXT("rien à vérifier avant de garder"), !P.W().bFlying && P.Value(Check) == TEXT("Jamais vérifié"));
	P.Press(Keep);
	TestTrue(TEXT("gardé en copie, le modèle reste"), P.Fake->Keeps == 1 && P.Value(Craft) == TEXT("5 pouces générique 2") && P.W().Drones[0].Parts[2] == 0 && P.M().Effect().Contains(TEXT("copie")));
	P.Play({ Accept });
	TestEqual(TEXT("rien à garder deux fois"), P.Fake->Keeps, 1);
	P.Press(Details);
	TestTrue(TEXT("détails"), P.In(EDroneUiScreen::Details) && P.M().Rows().Num() == 9);
	P.Play({ Back });
	TestTrue(TEXT("retour sur la même ligne"), P.In(EDroneUiScreen::Workshop) && P.M().Selected() == Details);
	const FString Own = P.W().Drones[1].Id;
	P.Press(Fly);
	TestTrue(TEXT("jamais vérifié, vole quand même"), P.In(EDroneUiScreen::PreFlight) && P.M().Choice().Drone == Own && !P.Fake->bWorkshopKept);
	TestTrue(TEXT("toujours dit non calé"), P.Value((int32)EDroneUiRow::Drone).Contains(TEXT("non calé")));
	P.Play({ Down, Down, Down, Down, Down, Down, Down, Accept });
	TestTrue(TEXT("vol demandé avec ce drone"), P.Fake->Flights == 1 && P.Fake->Flown.Drone == Own);

	FShop Q;
	Q.Play({ Back });
	TestTrue(TEXT("sans changement, un seul retour"), Q.In(EDroneUiScreen::Home) && !Q.Fake->bWorkshopKept);
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopEffectTest, "DroneUi.AtelierEffet")

/** Avant et après se lisent ensemble tant que rien n'est gardé, même pendant un calcul ou avec un message. */
bool FDroneUiWorkshopEffectTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	TestTrue(TEXT("sans changement, une seule valeur"), P.M().Subtitle().Contains(TEXT("Masse 705 g")) && !P.M().Subtitle().Contains(TEXT("→")));
	P.Go(Battery);
	P.Play({ Right, Right });
	const FString Both = P.M().Subtitle();
	TestTrue(TEXT("les deux : ") + Both, Both.Contains(TEXT("705 → 835 g")) && Both.Contains(TEXT("8,1 → 6,8")) && Both.Contains(TEXT("7 à 13 → 10 à 19 min")) && Both.Contains(TEXT("supposé")));
	P.Press(Craft);
	TestTrue(TEXT("un message ne les cache pas"), P.M().Subtitle() == Both && P.M().Effect().Contains(TEXT("Garde-le")));
	TestEqual(TEXT("le brouillon garde son drone"), P.W().Draft.Drone, 0);

	// Calcul long : le menu répond, et seul le dernier montage part.
	P.W().bBusy = true;
	const int32 Tries = P.Fake->Tries;
	P.Go(Motor);
	P.Play({ Right, Right, Right });
	TestTrue(TEXT("pièce montrée aussitôt, valeur d'avant gardée"), P.Value(Motor).Contains(TEXT("1700")) && P.M().Subtitle().Contains(TEXT("705 → … g")));
	P.Press(Keep);
	TestTrue(TEXT("rien n'est gardé sans avoir été lu"), P.Fake->Keeps == 0 && P.M().Effect().Contains(TEXT("Calcul")));
	P.W().bBusy = false;
	P.M().Tick(1);
	TestTrue(TEXT("un seul calcul, le dernier"), P.Fake->Tries == Tries + 1 && P.W().Draft.Parts[1] == 1 && P.M().Subtitle().Contains(TEXT("705 → 843 g")));
	const uint32 Revision = P.M().Revision();
	P.M().Tick(2);
	TestEqual(TEXT("rien ne change, rien ne se redessine"), P.M().Revision(), Revision);
	P.Press(Keep);
	TestTrue(TEXT("gardé : la nouvelle valeur seule"), P.M().Subtitle().Contains(TEXT("Masse 843 g")));

	// Pièce du drone gardé disparue : « après » se lit quand même.
	P.W().Before.Reset();
	P.W().Drones[1].Parts[0] = INDEX_NONE;
	P.M().Tick(3);
	TestTrue(TEXT("comparaison impossible, et dite"), P.M().Subtitle().Contains(TEXT("? → 843 g")) && P.M().Effect().Contains(TEXT("Comparaison impossible")));
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopFailedTest, "DroneUi.AtelierRate")

/** Une vérification ratée n'interdit pas de voler ; « Avant le vol » le rappelle, pour ce montage seulement. */
bool FDroneUiWorkshopFailedTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	P.Press(Keep);
	P.Fake->CheckFails = 2;
	P.Press(Check);
	TestTrue(TEXT("raté, et dit lequel"), P.Value(Check) == TEXT("Ratée") && P.M().Effect().Contains(TEXT("batterie faible")) && P.M().Effect().Contains(TEXT("quand même voler")));
	P.Press(Fly);
	const FString Reminder = TEXT("Vérification ratée : ce drone peut mal voler.");
	TestTrue(TEXT("rappelé avant le vol"), P.In(EDroneUiScreen::PreFlight) && P.M().Subtitle() == Reminder);
	TestTrue(TEXT("vol permis"), P.M().Verdict().Name != TEXT("Vol impossible"));
	P.Play({ Back, Right, Down, Accept });
	TestTrue(TEXT("autre drone : aucun rappel"), P.M().Subtitle() != Reminder);
	P.Play({ Back, Up, Left, Back, Accept });
	P.M().Tick(1);
	TestTrue(TEXT("l'atelier s'ouvre sur ce drone"), P.Value(Craft) == TEXT("5 pouces générique 2") && P.Value(Check) == TEXT("Ratée"));
	P.Go(Battery);
	P.Play({ Right });
	TestEqual(TEXT("autre montage : jamais vérifié"), P.Value(Check), FString(TEXT("Jamais vérifié")));
	P.Press(Keep);
	TestTrue(TEXT("réglages du pilote inchangés, et dit"), P.M().Effect().Contains(TEXT("Betaflight")));
	P.Press(Fly);
	TestTrue(TEXT("pièce changée : le rappel disparaît"), P.In(EDroneUiScreen::PreFlight) && P.M().Subtitle() != Reminder);
	// La liste relue après l'atelier apporte la masse : l'écran se redessine.
	const uint32 Revision = P.M().Revision();
	P.Fake->FakeDrones.Last().Mass += 0.1;
	P.M().Tick(2);
	TestTrue(TEXT("nouvelle masse montrée"), P.M().Revision() != Revision);
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopRefusalTest, "DroneUi.AtelierRefus")

/** Un montage impossible dit pourquoi, de combien, et quoi essayer. Rien ne s'écrit. */
bool FDroneUiWorkshopRefusalTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	P.Go(Prop);
	P.Play({ Left });
	const FString Why = TEXT("Montage impossible : hélices qui se touchent, -12,4\u00A0mm (limite 0,0\u00A0mm). Essaie 127 × 109 mm, 3 pales.");
	TestEqual(TEXT("raison, valeur, limite et solution"), P.M().Effect(), Why);
	for (const int32 Row : { (int32)Keep, (int32)Check, (int32)Fly })
	{
		P.Press(Row);
		TestTrue(TEXT("rien n'est fait, et dit pourquoi"), P.In(EDroneUiScreen::Workshop) && P.Fake->Keeps == 0 && !P.W().bFlying && P.M().Effect().Contains(TEXT("Rien n’est gardé")) && P.M().Effect().Contains(Why));
	}
	TestEqual(TEXT("compté"), P.Value(Details), FString(TEXT("1 refus")));
	// Hélice sans aucun essai : rien n'est calculé, et « Garder » le dit quand même.
	FShop Untested;
	Untested.W().After.Reset();
	Untested.W().bKept = false;
	Untested.W().Findings = { { 17, true, 0, 0, 0, 0 } };
	Untested.M().Tick(1);
	Untested.Press(Keep);
	TestTrue(Untested.M().Effect(), Untested.Fake->Keeps == 0 && Untested.M().Effect().Contains(TEXT("Rien n’est gardé")) && Untested.M().Effect().Contains(TEXT("jamais essayée, ni aucune voisine assez proche. Essaie 127 × 109 mm")));
	P.Go(Battery);
	P.Play({ Left });
	P.Press(Details);
	P.Go(7);
	const FString First = P.M().Effect();
	P.Play({ Right });
	TestTrue(TEXT("refus d'abord, puis chaque avertissement"), First == Why && P.M().Effect().Contains(TEXT("Avertissement : équilibre décalé, 6,2\u00A0mm (limite 5,0\u00A0mm)")));
	P.Play({ Back });
	P.Go(Prop);
	P.Play({ Right });
	TestTrue(TEXT("corrigé"), !P.M().Effect().Contains(TEXT("impossible")));
	P.Press(Keep);
	TestEqual(TEXT("puis gardé"), P.Fake->Keeps, 1);
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopLabelsTest, "DroneUi.AtelierEtiquettes")

/** Rien ne passe pour réel : la mention, la provenance et les fourchettes sont toujours là. */
bool FDroneUiWorkshopLabelsTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	for (const bool bEnglish : { false, true })
	{
		const FString Mark = bEnglish ? TEXT("NOT CALIBRATED") : TEXT("NON CALÉ"), Between = bEnglish ? TEXT(" to ") : TEXT(" à ");
		FShop P(bEnglish ? TEXT("en") : TEXT("fr"));
		P.Press(Keep);
		P.Press(Check);
		TestTrue(TEXT("vérifié ne veut pas dire fidèle"), P.W().Drones[1].Check == EDroneUiCheck::Flown && P.M().Effect().Contains(bEnglish ? TEXT("does not make it true") : TEXT("ne dit pas")));
		TestTrue(TEXT("mention dans l'atelier, même vérifié"), P.M().Banner().Contains(Mark));
		P.Go(Motor);
		P.Play({ Right });
		// La moins sûre des provenances compte.
		for (const auto& [Before, After, Text] : { TTuple<EDroneUiSource, EDroneUiSource, const TCHAR*>(EDroneUiSource::Computed, EDroneUiSource::Supposed, bEnglish ? TEXT("assumed") : TEXT("supposé")), { EDroneUiSource::ToCalibrate, EDroneUiSource::Computed, bEnglish ? TEXT("to calibrate") : TEXT("à caler") } })
		{
			P.W().Before->Source = Before;
			P.W().After->Source = After;
			P.M().Tick(1);
			TestTrue(TEXT("provenance en haut"), P.M().Subtitle().EndsWith(Text));
			P.Press(Details);
			TestTrue(TEXT("mention dans les détails"), P.M().Banner().Contains(Mark));
			const TArray<FDroneUiModel::FRow> Rows = P.M().Rows();
			for (int32 i = 0; i < 7; ++i)
			{
				TestEqual(Rows[i].Label, Rows[i].Count, FString(Text));
				TestTrue(Rows[i].Label + TEXT(" : avant et après"), Rows[i].Value.Contains(TEXT("→")));
			}
			for (const int32 Row : { 2, 4, 5, 6 })
			{
				FString First, Second;
				Rows[Row].Value.Split(TEXT("→"), &First, &Second);
				TestTrue(Rows[Row].Label + TEXT(" : fourchettes"), First.Contains(Between) && Second.Contains(Between));
			}
			P.Play({ Back });
		}
		P.W().Before->Endurance[0] = P.W().After->Endurance[0] = FVector2D(180, 180);
		P.M().Tick(2);
		TestTrue(TEXT("jamais un seul nombre"), P.M().Subtitle().Contains(TEXT("3") + Between + TEXT("4")));
	}
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopTimeTest, "DroneUi.AtelierDuree")

/** La vérification montre le temps qui passe, sans le deviner, et s'arrête d'un geste. */
bool FDroneUiWorkshopTimeTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P(TEXT("fr"), [](FDroneUiFakeBackend& F) { F.bLongCheck = true; });
	P.Press(Keep);
	P.Press(Check);
	TestTrue(TEXT("en vol"), P.W().bFlying && P.M().Effect().Contains(TEXT("0 min 0 s")));
	P.W().Elapsed = 72;
	P.M().Tick(1);
	TestTrue(TEXT("le temps avance"), P.M().Effect().Contains(TEXT("1 min 12 s")));
	TestFalse(TEXT("aucun pourcentage"), P.M().Effect().Contains(TEXT("%")) || P.Value(Check).Contains(TEXT("%")));
	const FDroneUiDraft Before = P.W().Draft;
	P.Go(Battery);
	P.Play({ Right, Accept, Down });
	P.Press(Keep);
	P.Press(Fly);
	TestTrue(TEXT("le menu bouge, le montage en vol non"), P.In(EDroneUiScreen::Workshop) && P.W().bFlying && P.W().Draft == Before && P.Value(Battery).Contains(TEXT("1300")));
	P.Press(Details);
	P.Play({ Back });
	TestTrue(TEXT("lire les détails n'arrête rien"), P.In(EDroneUiScreen::Workshop) && P.W().bFlying);
	P.Play({ Back });
	TestTrue(TEXT("Retour arrête, sans sortir"), P.In(EDroneUiScreen::Workshop) && !P.W().bFlying && P.M().Effect().Contains(TEXT("arrêtée")) && P.Value(Check) == TEXT("Jamais vérifié"));
	P.Press(Check);
	P.Fake->EndCheck();
	P.M().Tick(2);
	TestTrue(TEXT("fin dite sans geste"), P.Value(Check) == TEXT("Vérifié en simulation") && P.M().Effect().Contains(TEXT("Vérifié")));
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopDraftTest, "DroneUi.AtelierBrouillon")

/** Quitter avec un brouillon avertit une fois ; rien n'est écrit. */
bool FDroneUiWorkshopDraftTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	P.Go(Battery);
	P.Play({ Right, Back });
	TestTrue(TEXT("averti"), P.In(EDroneUiScreen::Workshop) && P.M().Effect().Contains(TEXT("Encore Retour")));
	P.Play({ Down, Back });
	TestTrue(TEXT("averti de nouveau après un autre geste"), P.In(EDroneUiScreen::Workshop));
	P.Play({ Back });
	TestTrue(TEXT("parti, rien d'écrit"), P.In(EDroneUiScreen::Home) && P.Fake->Keeps == 0 && P.W().Drones.Num() == 1);
	P.Play({ Accept });
	TestTrue(TEXT("brouillon oublié"), P.Value(Battery).Contains(TEXT("1300")) && !P.M().Subtitle().Contains(TEXT("→")));
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopOriginTest, "DroneUi.AtelierOrigine")

/** Un seul geste, tenu une seconde, rend le drone livré ; les drones gardés restent. */
bool FDroneUiWorkshopOriginTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	double Now = 10;
	bool bNothing = false;
	FString Said;
	auto Hold = [&](double Seconds)
	{
		P.Press(Details);
		P.Press(Origin);
		P.M().Tick(Now);
		P.M().Tick(Now += Seconds);
		P.M().Release();
		bNothing = P.Value(Origin) == TEXT("Rien à changer");
		Said = P.M().Effect();
		P.Play({ Back });
	};
	Hold(1.1);
	TestTrue(TEXT("déjà d'origine : rien"), bNothing && P.Fake->Tries == 0);
	P.Go(Battery);
	P.Play({ Right });
	P.Press(Keep);
	P.Go(Motor);
	P.Play({ Right });
	Hold(0.9);
	TestTrue(TEXT("lâché trop tôt : rien"), P.W().Draft.Drone == 1 && P.W().Draft.Parts[1] == 1);
	Hold(1.1);
	TestTrue(TEXT("drone livré, pièces d'origine"), P.W().Draft == FDroneUiDraft{ 0, { 0, 0, 0 }, P.W().Drones[0].Shape } && P.Value(Battery).Contains(TEXT("1300")) && !P.M().Subtitle().Contains(TEXT("→")));
	TestTrue(TEXT("dit, et le drone gardé reste"), Said.Contains(TEXT("drone livré")) && P.W().Drones.Num() == 2 && P.W().Drones[1].Parts[2] == 1 && P.Fake->Keeps == 1);
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopShapeTest, "DroneUi.AtelierForme")

/** La forme se change avec quatre gestes, sur une copie ; ce qu'elle déplace se lit, et une forme impossible dit pourquoi. */
bool FDroneUiWorkshopShapeTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	P.Go(Tab);
	P.Play({ Accept, Down, Accept });
	TestTrue(TEXT("onglet Forme, neuf lignes"), P.Value(Tab) == TEXT("Forme") && P.M().Rows().Num() == 9 && P.M().Selected() == Tab);
	TestTrue(TEXT("forme du drone"), P.Value(Layout) == TEXT("X") && P.Value(Front) == TEXT("110,3\u00A0mm") && P.Value(BatteryPlace) == TEXT("18\u00A0mm en arrière") && P.Value(Camera) == TEXT("25°"));
	TestTrue(TEXT("rien de changé, rien demandé"), P.Fake->Tries == 0 && !P.M().Subtitle().Contains(TEXT("→")));
	P.Go(Front);
	TestTrue(TEXT("bras avant en couleur"), P.M().ChosenPieces() == TArray<FString>{ TEXT("arm.front") });
	P.Play({ Right });
	TestTrue(TEXT("au millimètre, depuis une longueur au dixième"), P.Value(Front) == TEXT("111\u00A0mm") && P.W().Draft.Shape.Sizes[0] == 0.111 && P.W().Draft.Shape.Sizes[1] == 0.1103);
	P.Play({ Left });
	TestTrue(TEXT("et retour : plus rien à garder"), P.Value(Front) == TEXT("110,3\u00A0mm") && P.W().Draft.Shape == P.W().Drones[0].Shape);
	P.Go(Layout);
	P.Play({ Left });
	TestTrue(TEXT("départ du DeadCat, bras et batterie"), P.Value(Layout) == TEXT("DeadCat") && P.Value(Front) == TEXT("115\u00A0mm") && P.Value(BatteryPlace) == TEXT("37\u00A0mm en arrière"));
	TestTrue(TEXT("chiffres : ") + P.M().ShopFigures(), P.M().ShopFigures().Contains(TEXT("Montage possible")) && P.M().ShopFigures().Contains(TEXT("devant")) && P.M().ShopFigures().Contains(TEXT("roulis 96, tangage 96")) && P.M().ShopFigures().Contains(TEXT("non calé")));
	P.Go(BatteryPlace);
	for (int32 i = 0; i < 19; ++i)
	{
		P.Play({ Right });
	}
	TestTrue(TEXT("déséquilibre montré, avec sa valeur"), P.Value(BatteryPlace) == TEXT("18\u00A0mm en arrière") && P.M().ShopFigures().Contains(TEXT("Déséquilibré, mais volable")) && P.M().Effect().Contains(TEXT("15,3\u00A0mm (limite 10")));
	P.Go(Layout);
	P.Play({ Right });
	TestTrue(TEXT("retour au X : la forme du drone, pas un départ"), P.W().Draft.Shape == P.W().Drones[0].Shape);
	P.Go(Rear);
	// La première longueur, 88 mm.
	P.Play({ Accept });
	for (int32 i = 0; i < 60 && P.Value(Rear) != TEXT("88\u00A0mm"); ++i)
	{
		P.Play({ Up });
	}
	P.Play({ Accept });
	TestTrue(TEXT("trop court : refusé, et dit"), P.M().ShopFigures().Contains(TEXT("Montage impossible")) && P.M().Effect().Contains(TEXT("hélices qui se touchent")));
	P.Press(ShapeKeep);
	P.Press(ShapeFly);
	TestTrue(TEXT("ni gardé, ni volé"), P.Fake->Keeps == 0 && P.In(EDroneUiScreen::Workshop));
	P.Go(Rear);
	P.Play({ Accept, Down, Back });
	TestTrue(TEXT("choix annulé"), P.Value(Rear) == TEXT("88\u00A0mm"));
	P.Go(Layout);
	P.Play({ Right });
	P.Press(ShapeKeep);
	const FDroneUiBuild& Copy = P.W().Drones.Last();
	TestTrue(TEXT("gardé en copie, le modèle reste"), P.Fake->Keeps == 1 && !Copy.bModel && Copy.Shape.Layout == EDroneUiLayout::StretchedX && P.W().Drones[0].Shape.Layout == EDroneUiLayout::X);
	P.Go(Tab);
	P.Play({ Left });
	TestTrue(TEXT("même drone dans l'autre onglet"), P.Value(Tab) == TEXT("Pièces") && P.Value(Craft) == Copy.Name);

	// La vivacité se compare au drone livré, même une fois la copie gardée.
	FShop Cat;
	Cat.Go(Tab);
	Cat.Play({ Right });
	Cat.Go(Layout);
	Cat.Play({ Left });
	Cat.Press(ShapeKeep);
	TestTrue(TEXT("gardé, toujours comparé à l'origine : ") + Cat.M().ShopFigures(), Cat.Fake->Keeps == 1 && Cat.M().ShopFigures().Contains(TEXT("roulis 96, tangage 96")));

	// Un angle fixé dans Réglages, Image cache celui de cette ligne : dit ici.
	FDroneUiPrefs Prefs;
	Prefs.Options[EDroneUiOption::Tilt] = 30;
	FShop Fixed;
	for (const bool bFixed : { false, true })
	{
		if (bFixed)
		{
			Fixed.Menu = MakeShared<FDroneUiModel>(Fixed.Fake, DroneUiLoadTexts(TEXT("fr")), Prefs);
			Fixed.Play({ Down, Down, Accept });
		}
		Fixed.Go(Tab);
		Fixed.Play({ Right });
		Fixed.Go(Camera);
		TestEqual(TEXT("angle sans effet sur la vue : ") + Fixed.M().Effect(), Fixed.M().Effect().Contains(TEXT("fixée à 30° dans Réglages, Image")), bFixed);
	}

	// Châssis sans mesures de bras, puis moteurs posés autrement.
	P.W().Drones[0].Shape.Layout = P.W().Draft.Shape.Layout = EDroneUiLayout::Fixed;
	P.W().Draft.Drone = 0;
	P.M().Tick(1);
	P.Go(Tab);
	P.Play({ Right });
	const int32 Tries = P.Fake->Tries;
	for (const int32 Row : { (int32)Layout, (int32)Front, (int32)Rear })
	{
		P.Go(Row);
		P.Play({ Right, Left, Left });
	}
	TestTrue(TEXT("ne se règle pas, et dit"), P.Value(Layout) == TEXT("Ne se règle pas") && P.Fake->Tries == Tries);
	P.W().Drones[0].Shape.Layout = P.W().Draft.Shape.Layout = EDroneUiLayout::Other;
	P.M().Tick(2);
	TestTrue(TEXT("autre forme"), P.Value(Layout) == TEXT("Autre forme"));
	P.Go(Layout);
	P.Play({ Right });
	TestTrue(TEXT("une disposition la remplace"), P.Value(Layout) == TEXT("X"));
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopHangarTest, "DroneUi.AtelierDessin")

/** Le dessin suit l'atelier et « Ton drone », et s'arrête ailleurs : l'atelier se ferme, sa liste de drones revient. */
bool FDroneUiWorkshopHangarTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	FShop P;
	P.Fake->FakeDrawings[0] = P.Fake->FakeDrawings[1] = MakeShared<FDroneSimModel>();
	P.Press(Keep);
	P.Press(Fly);
	TestTrue(TEXT("avant le vol : fermé"), !P.Fake->bWorkshopKept);
	P.Play({ Back });
	P.M().Tick(1);
	TestTrue(TEXT("ton drone, fait à l'atelier : ouvert pour le dessiner"), P.In(EDroneUiScreen::Hangar) && P.Fake->bWorkshopKept && P.W().Draft.Drone == 1 && P.M().Drawing(true));
	P.Go(0);
	P.Play({ Right });
	P.M().Tick(2);
	TestTrue(TEXT("drone livré : aucun dessin de pièces"), !P.M().Choice().Drone.StartsWith(TEXT("local/")) && !P.M().Drawing(true));
	// Son matériel : l'atelier part du 5 pouces générique, et laisse intact le drone montré avant.
	P.Play({ Down, Down, Accept });
	P.M().Tick(3);
	TestTrue(TEXT("atelier depuis un drone livré : le générique"), P.In(EDroneUiScreen::Workshop) && P.W().Draft.Drone == 0 && P.Value(Craft) == TEXT("5 pouces générique"));
	P.Go(Battery);
	P.Play({ Right });
	P.Press(Keep);
	TestTrue(TEXT("gardé en copie, l'autre drone intact"), P.Fake->Keeps == 2 && P.W().Drones.Num() == 3 && P.W().Drones[1].Parts[2] == 0 && P.W().Drones[2].Parts[2] == 1);
	P.Play({ Back, Back });
	TestTrue(TEXT("refermé en partant"), P.In(EDroneUiScreen::Home) && !P.Fake->bWorkshopKept);
	return true;
}

DRONEUI_TEST(FDroneUiWorkshopMessagesTest, "DroneUi.AtelierMessages")

/** Chaque refus de l'atelier a sa phrase ; aucun ne bloque l'écran. */
bool FDroneUiWorkshopMessagesTest::RunTest(const FString&)
{
	using namespace DroneUiWorkshopTests;
	for (const TCHAR* Language : { TEXT("fr"), TEXT("en") })
	{
		const FDroneUiTexts Texts = DroneUiLoadTexts(Language);
		FShop P(Language);
		// 1 et 4 ont leurs propres phrases, essayées plus haut.
		for (const int32 Problem : { 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13 })
		{
			P.W().Problem = Problem;
			++P.W().Done;
			P.M().Tick(Problem);
			TestEqual(TEXT("problème dit"), P.M().Effect(), Texts.Get(FString::Printf(TEXT("atelier.probleme.%d"), Problem)));
			P.Play({ Down, Up });
		}
		for (int32 Code = 1; Code <= 17; ++Code)
		{
			P.W().Findings = { { Code, Code % 2 == 1, 2.04, 2 } };
			P.M().Tick(100 + Code);
			P.Press(Details);
			P.Go(7);
			const FString Said = P.M().Effect();
			TestTrue(Said, Said.Contains(Texts.Get(FString::Printf(TEXT("atelier.raison.%d"), Code))) && !Said.Contains(TEXT("{")));
			TestEqual(TEXT("sans valeur, ou deux valeurs distinctes"), Said.Contains(TEXT("2")), Code != 14 && Code != 15 && Code != 17);
			// Arrondies au même nombre, elles se contrediraient : « 2 A (limite 2 A) ».
			TestEqual(TEXT("dépassement lisible"), Said.Contains(TEXT("2,04")) || Said.Contains(TEXT("2.04")), Code != 14 && Code != 15 && Code != 17);
			P.Play({ Back });
		}
		P.W().Findings.Reset();
	}
	// L'atelier refuse de s'ouvrir : dit, et le retour marche.
	FShop Closed(TEXT("fr"), [](FDroneUiFakeBackend& F) { F.FakeWorkshop.Problem = 12; });
	TestTrue(TEXT("fermé, et dit"), Closed.M().Effect().Contains(TEXT("illisibles")) && Closed.Value(Craft) == TEXT("indisponible"));
	for (int32 Row = Craft; Row < 9; ++Row)
	{
		if (Row != Details)
		{
			Closed.Press(Row);
			Closed.Play({ Left, Right });
		}
	}
	Closed.Play({ Back });
	TestTrue(TEXT("sorti"), Closed.In(EDroneUiScreen::Home));
	return true;
}
#endif
