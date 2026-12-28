// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessonFlight.h"

#include "Components/PrimitiveComponent.h"
#include "DroneSimSubsystem.h"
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
	Channels[2] = 2100;
	Channels[3] = 1000;
	Places = DroneSim::StickPlaces(Channels);
	TestTrue(TEXT("jamais hors du cadre"), Places[0].Equals(FVector2D(-1, 1)));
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
		if (TestTrue(TEXT("cinq leçons"), Found && Found->Num() == 5))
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
