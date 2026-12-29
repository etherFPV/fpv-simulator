// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessonFlight.h"

#include "Components/PrimitiveComponent.h"
#include "DroneSimSubsystem.h"
#include "DroneSimTexts.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonZoneTest, "DroneSim.Lecon.Zone",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** La bulle dessinée est celle que les règles mesurent, et rien ne peut la toucher. */
bool FDroneSimLessonZoneTest::RunTest(const FString&)
{
	DsLessonZone Zone = { { 1, 2, 3 }, { 2, 2, 2 }, DS_SHAPE_SPHERE };
	const FVector Center(100, -200, 300);
	const TArray<FVector> Ball = DroneSim::ZoneLines(Zone);
	TestTrue(TEXT("trois cercles"), Ball.Num() == 3 * 48 * 2);
	for (const FVector& P : Ball)
	{
		TestTrue(TEXT("à un rayon du centre"), FMath::IsNearlyEqual(FVector::Dist(P, Center), 200, 1e-6));
	}
	Zone = { { 1, 2, 3 }, { 1, 2, 3 }, DS_SHAPE_BOX };
	const TArray<FVector> Box = DroneSim::ZoneLines(Zone);
	TestEqual(TEXT("douze arêtes"), Box.Num(), 24);
	const FBox Bounds(Box);
	TestTrue(TEXT("aux bords de la boîte"), Bounds.GetCenter().Equals(Center) && Bounds.GetExtent().Equals(FVector(100, 200, 300)));
	Zone.shape = DS_SHAPE_NONE;
	TestTrue(TEXT("rien sans zone"), DroneSim::ZoneLines(Zone).IsEmpty());
	const UPrimitiveComponent* Lines = Cast<UPrimitiveComponent>(GetDefault<ADroneLessonZone>()->GetRootComponent());
	TestTrue(TEXT("ni choc, ni ombre"), Lines && Lines->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Lines->CastShadow);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonSticksTest, "DroneSim.Lecon.Manches",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Mode 2 : gaz et lacet à gauche, tangage et roulis à droite. */
bool FDroneSimLessonSticksTest::RunTest(const FString&)
{
	uint16 Channels[16] = { 2000, 1250, 1000, 1500 };
	TStaticArray<FVector2D, 2> Places = DroneSim::StickPlaces(Channels);
	TestTrue(TEXT("gaz en bas, lacet au centre"), Places[0].Equals(FVector2D(0, -1)));
	TestTrue(TEXT("roulis à droite, tangage vers soi"), Places[1].Equals(FVector2D(1, -0.5)));
	struct FCase
	{
		uint32 Mode;
		FVector2D Left, Right;
	};
	for (const auto& [Mode, Left, Right] : { FCase{ 1, { 0, -0.5 }, { 1, -1 } }, FCase{ 3, { 1, -0.5 }, { 0, -1 } }, FCase{ 4, { 1, -1 }, { 0, -0.5 } }, FCase{ 0, { 0, -1 }, { 1, -0.5 } } })
	{
		Places = DroneSim::StickPlaces(Channels, Mode);
		TestTrue(FString::Printf(TEXT("mode %d : comme dans les mains"), Mode), Places[0].Equals(Left) && Places[1].Equals(Right));
	}
	Channels[2] = 2100;
	Channels[3] = 1000;
	Places = DroneSim::StickPlaces(Channels);
	TestTrue(TEXT("jamais hors du cadre"), Places[0].Equals(FVector2D(-1, 1)));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonTraceTest, "DroneSim.Lecon.Trace",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Cachée pendant l'essai, montrée après, sans le retour au départ, effacée au décollage suivant. */
bool FDroneSimLessonTraceTest::RunTest(const FString&)
{
	FDroneLessonTrace Trace;
	for (int32 i = 0; i <= 100; ++i)
	{
		Trace.Add(true, FVector(i * 10, 0, 200));
	}
	TestTrue(TEXT("cachée en vol"), Trace.Shown().IsEmpty());
	Trace.Add(false, FVector(0, 5000, 0));
	const TConstArrayView<FVector> Shown = Trace.Shown();
	if (TestTrue(TEXT("montrée après"), Shown.Num() > 20 && Shown.Num() < 50))
	{
		TestEqual(TEXT("depuis le décollage"), Shown[0], FVector(0, 0, 200));
		TestTrue(TEXT("jusqu'à la fin, sans le retour au départ"), FVector::Dist(Shown.Last(), FVector(1000, 0, 200)) < 25);
	}
	Trace.Add(true, FVector(0, 0, 0));
	Trace.Add(false, FVector(0, 0, 0));
	TestEqual(TEXT("essai d'avant effacé"), Trace.Shown().Num(), 1);

	FDroneTraceView View;
	const FVector Eye(500, 0, 200);
	TestTrue(TEXT("nouvelle trace : dessinée"), View.Update(4000, Eye, 0.1));
	TestFalse(TEXT("rien n'a changé : pas redessinée"), View.Update(4000, Eye + FVector(5, 0, 0), 0.1));
	TestTrue(TEXT("vue déplacée"), View.Update(4000, Eye + FVector(500, 0, 0), 0.1));
	TestTrue(TEXT("nouvel essai : effacée"), View.Update(0, Eye, 0.1));
	TestFalse(TEXT("rien à montrer : rien à faire en vol"), View.Update(0, -Eye, 0.1));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonLanguageTest, "DroneSim.Lecon.Langues",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Chaque ligne de l'écran de vol suit la langue du jeu : aucune n'est la même dans les deux. */
bool FDroneSimLessonLanguageTest::RunTest(const FString&)
{
	FDroneLessonFlight Lesson;
	Lesson.StepFr = TEXT("Monte.");
	Lesson.StepEn = TEXT("Climb.");
	Lesson.Steps = 2;
	auto Compare = [&](const TCHAR* What, const TCHAR* English, const FString& Refused = FString())
	{
		const TArray<FDroneLessonLine> Fr = Lesson.Lines(Refused, false), En = Lesson.Lines(Refused, true);
		TestTrue(What, En.ContainsByPredicate([&](const FDroneLessonLine& L) { return L.Text.Contains(English); }));
		for (const FDroneLessonLine& Line : En)
		{
			TestFalse(FString(What) + TEXT(" : ") + Line.Text, Fr.ContainsByPredicate([&](const FDroneLessonLine& L) { return L.Text == Line.Text; }));
		}
	};
	Compare(TEXT("consigne"), TEXT("Step 1/2: Climb."));
	Compare(TEXT("refus"), TEXT("Try impossible"), TEXT("météo"));
	Lesson.bWrongFlight = true;
	Compare(TEXT("mauvais mode"), TEXT("Angle"));
	Lesson.bAngleNow = true;
	Compare(TEXT("mauvais mode, l'autre"), TEXT("Acro"));
	Lesson.bWrongFlight = false;
	// Lu dans l'état du jeu ; étape déjà lue : aucun texte à demander.
	DsGameState Game = {};
	Game.lesson_step = MAX_uint32;
	Game.lesson_steps = 2;
	Game.lesson_land = 1;
	Lesson.Read = MAX_uint32;
	Lesson.Update(nullptr, Game, {});
	Compare(TEXT("bon mode trop tard"), TEXT("Land, disarm"));
	Game.lesson_land = 0;
	Lesson.Update(nullptr, Game, {});
	FDroneLessonEnd& End = Lesson.End.Emplace();
	End.AdviceFr = TEXT("Trop bas.");
	End.AdviceEn = TEXT("Too low.");
	End.bAdvice = true;
	End.Seen = 2;
	End.Of = 3;
	End.Saved = FDroneLessonProgress{ 1, 3, 3, false };
	Compare(TEXT("échec"), TEXT("Too low."));
	End.bSuccess = End.Saved->bDone = true;
	Compare(TEXT("réussite"), TEXT("Lesson finished"));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonPersonTest, "DroneSim.Lecon.Personne",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** La distance affichée est au sol, et 30 ne s'affiche jamais à moins de 30 m ; la faute se dit à la place du reste. */
bool FDroneSimLessonPersonTest::RunTest(const FString&)
{
	FDroneLessonFlight Lesson;
	double Place[3] = { 10, 20, 50 };
	TestTrue(TEXT("sans personne, rien"), Lesson.PersonLine(Place, false).IsEmpty());
	Lesson.Person = { { 10, 50, 0 }, {}, DS_SHAPE_BOX };
	TestTrue(TEXT("au sol, sans la hauteur"), Lesson.PersonLine(Place, false).Contains(TEXT(" 30 m")));
	TestTrue(TEXT("en anglais"), Lesson.PersonLine(Place, true).Contains(TEXT("Person: 30 m")));
	Place[1] = 20.01;
	TestTrue(TEXT("juste en dessous"), Lesson.PersonLine(Place, false).Contains(TEXT(" 29 m")));

	// Touchée après un essai réussi : plus de « réussi », mais le compte gardé reste.
	auto Shows = [&](const FString& Text) { return Lesson.Lines(FString(), false).ContainsByPredicate([&](const FDroneLessonLine& L) { return L.Text.Contains(Text); }); };
	Lesson.End.Emplace().bSuccess = true;
	Lesson.End->Saved = FDroneLessonProgress{ 1, 3, 3, false };
	const FString Passed = DroneSim::Said(TEXT("lecon.reussi"), false);
	TestTrue(TEXT("réussi"), Shows(Passed));
	DsEvent Touch = {};
	Touch.kind = DS_EVENT_GAME;
	Touch.object = DS_GAME_LESSON_PERSON;
	Lesson.Handle(nullptr, Touch);
	TestTrue(TEXT("la faute d'abord"), Lesson.End->bPerson && !Shows(Passed) && Shows(TEXT("1/3")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonTextTest, "DroneSim.Lecon.Textes",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Une longue consigne ne sort pas de l'image et garde tous ses mots. */
bool FDroneSimLessonTextTest::RunTest(const FString&)
{
	const FString Long = FString::ChrN(20, TEXT('a')) + TEXT(" ") + FString::ChrN(20, TEXT('b')) + TEXT(" ") + FString::ChrN(20, TEXT('c'));
	const TArray<FString> Lines = DroneSim::WrapText(Long, 41);
	TestEqual(TEXT("deux lignes"), Lines.Num(), 2);
	TestEqual(TEXT("aucun mot perdu"), FString::Join(Lines, TEXT(" ")), Long);
	TestTrue(TEXT("aucune ligne vide"), DroneSim::WrapText(FString(), 41).IsEmpty());
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLessonListTest, "DroneSim.Lecon.Liste",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Les cinq leçons livrées, lues hors du thread du jeu, dans un profil neuf qui reste absent du disque. */
bool FDroneSimLessonListTest::RunTest(const FString&)
{
	DsCatalog* Catalog = nullptr;
	if (!TestTrue(TEXT("contenu de base"), DroneSim::Api()->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, nullptr, 0) == DS_OK))
	{
		return false;
	}
	const FString Folder = FPaths::ConvertRelativePathToFull(FPaths::ProjectSavedDir() / TEXT("EssaiLecons"));
	{
		FDroneLessonReader Reader;
		TestNull(TEXT("la première demande n'attend pas"), Reader.Get(*Catalog, Folder, TEXT("essai")));
		const TArray<FDroneLesson>* Found = nullptr;
		for (const double End = FPlatformTime::Seconds() + 5; !Found && FPlatformTime::Seconds() < End;)
		{
			FPlatformProcess::Sleep(0.01f);
			Found = Reader.Get(*Catalog, Folder, TEXT("essai"));
		}
		if (TestTrue(TEXT("huit leçons"), Found && Found->Num() == 8))
		{
			for (const FDroneLesson& One : *Found)
			{
				TestTrue(One.Id, One.Problem.IsEmpty() && One.Unread.IsEmpty() && !One.GoalFr.IsEmpty() && !One.GoalEn.IsEmpty() && One.Needed > 0 && One.Radio.Total == 0);
				TestEqual(TEXT("carte"), One.Map, FString(TEXT("etherfpv.base/terrain-ecole")));
			}
			TestEqual(TEXT("ordre conseillé"), (*Found)[1].Requires, (*Found)[0].Id);
			TestTrue(TEXT("Angle, puis Acro"), (*Found)[0].Flight == EDroneLessonFlight::Angle && (*Found)[4].Flight == EDroneLessonFlight::Acro);
		}
		Reader.Forget();
		TestNull(TEXT("relue après un vol"), Reader.Get(*Catalog, Folder, TEXT("essai")));
	}
	TestFalse(TEXT("lire ne crée rien"), FPaths::DirectoryExists(Folder));
	DroneSim::Api()->close_catalog(Catalog);
	return true;
}

#endif
