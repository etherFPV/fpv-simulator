// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneFall.h"
#include "DroneGeneratedMap.h"
#include "DroneGhost.h"
#include "DroneLamps.h"
#include "DroneLook.h"
#include "DroneMap.h"
#include "DroneNight.h"
#include "DronePawn.h"
#include "DroneRaceOsd.h"
#include "DroneSimBench.h"
#include "DroneSimConvert.h"
#include "DroneSimLibrary.h"
#include "DroneSimMesh.h"
#include "DroneSimStage.h"
#include "DroneSimSubsystem.h"
#include "DroneSimTexts.h"
#include "DroneSimTuner.h"
#include "DroneSimWorkshop.h"
#include "DroneSound.h"
#include "DroneWeather.h"
#include "Async/Async.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Misc/FileHelper.h"
#include "Misc/AutomationTest.h"
#include "Misc/Paths.h"

#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/ScopeExit.h"

#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/Font.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/GameInstance.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "StaticMeshResources.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Math/RandomStream.h"
#include "Misc/PackageName.h"

double DroneSimSignedVolume(const UStaticMesh& Mesh, const FVector& Scale);

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimConvertTest, "DroneSim.Conversions",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FDroneSimConvertTest::RunTest(const FString&)
{
	const double Point[3] = { 1, 2, 3 };
	TestEqual(TEXT("position"), DroneSim::ToUnreal(Point), FVector(100, -200, 300));
	// Chaque quart de tour, comparé à la rotation calculée côté simulateur sur l'avant, la gauche et le haut.
	const double H = UE_DOUBLE_INV_SQRT_2;
	struct FCase
	{
		double Wxyz[4];
		double Forward[3], Left[3], Up[3];
	};
	const FCase Cases[] = {
		{ { H, 0, 0, H }, { 0, 1, 0 }, { -1, 0, 0 }, { 0, 0, 1 } }, // lacet : nez vers le nord
		{ { H, 0, H, 0 }, { 0, 0, -1 }, { 0, 1, 0 }, { 1, 0, 0 } }, // nez vers le bas
		{ { H, H, 0, 0 }, { 1, 0, 0 }, { 0, 0, 1 }, { 0, -1, 0 } }, // côté droit vers le bas
	};
	for (const FCase& C : Cases)
	{
		const FQuat Q = DroneSim::ToUnreal(C.Wxyz);
		TestEqual(TEXT("avant"), 100 * Q.GetForwardVector(), DroneSim::ToUnreal(C.Forward), 1e-6);
		TestEqual(TEXT("droite"), -100 * Q.GetRightVector(), DroneSim::ToUnreal(C.Left), 1e-6);
		TestEqual(TEXT("haut"), 100 * Q.GetUpVector(), DroneSim::ToUnreal(C.Up), 1e-6);
	}
	double Back[3], Wxyz[4];
	DroneSim::ToMetres(FVector(100, -200, 300), Back);
	TestEqual(TEXT("retour position"), FVector(Back[0], Back[1], Back[2]), FVector(1, 2, 3));
	DroneSim::ToWxyz(DroneSim::ToUnreal(Cases[1].Wxyz), Wxyz);
	TestEqual(TEXT("retour rotation"), Wxyz[2], H, 1e-9);
	TestEqual(TEXT("azimut"), DroneSim::ToAzimuth(-90), 90.0);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimExportTest, "DroneSim.Triangles",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Volume exact, et positif : triangles antihoraires vus du dehors, même sur un objet retourné. */
bool FDroneSimExportTest::RunTest(const FString&)
{
	const UStaticMesh* Cube = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube"));
	if (TestNotNull(TEXT("cube"), Cube))
	{
		TestEqual(TEXT("pavé 2 x 3 x 0,5"), DroneSimSignedVolume(*Cube, FVector(2, 3, 0.5)), 3.0, 1e-4);
		TestEqual(TEXT("pavé retourné"), DroneSimSignedVolume(*Cube, FVector(-2, 3, 0.5)), 3.0, 1e-4);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimSurfaceTest, "DroneSim.Surfaces",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le haut de l'image reste en haut du mur, sur ses deux faces ; une image fait la même taille partout. */
bool FDroneSimSurfaceTest::RunTest(const FString&)
{
	for (const FVector& Normal : { FVector(1, 0, 0), FVector(-1, 0, 0), FVector(0, 1, 0), FVector(0, -1, 0) })
	{
		const DroneSim::FSurfaceAxes Axes(Normal);
		const FVector Along = Normal ^ FVector::UpVector;
		TestEqual(TEXT("haut du mur"), Axes.At(FVector(0, 0, 300)).Y, -3.f, 1e-6f);
		TestEqual(TEXT("longueur du mur"), FMath::Abs(Axes.At(200 * Along).X), 2.f, 1e-6f);
	}
	const FVector2f Floor = DroneSim::FSurfaceAxes(FVector(0.1, 0, 0.99)).At(FVector(100, 200, 50));
	TestEqual(TEXT("sol"), Floor, FVector2f(1, 2));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimPiecesTest, "DroneSim.Pieces",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le drone dessiné est celui de la fiche : même place, même taille, avant et gauche non inversés, aucune face retournée. */
bool FDroneSimPiecesTest::RunTest(const FString&)
{
	const FString Folder = FPaths::CreateTempFilename(FPlatformProcess::UserTempDir(), TEXT("drone-pieces-"), TEXT(""));
	IFileManager::Get().MakeDirectory(*Folder, true);
	ON_SCOPE_EXIT { IFileManager::Get().DeleteDirectory(*Folder, false, true); };
	FString Error;
	const TUniquePtr<FDroneSimWorkshop> Shop = FDroneSimWorkshop::Open(Folder, TEXT("absent"), TEXT("absent"), TEXT("absent"), Error);
	if (!TestTrue(Error, Shop.IsValid()))
	{
		return false;
	}
	auto Idle = [&]
	{
		for (int32 i = 0; i < 5000 && Shop->Read().bBusy; ++i)
		{
			FPlatformProcess::Sleep(0.002f);
		}
		return !Shop->Read().bBusy;
	};
	const int32 Same[] = { INDEX_NONE, INDEX_NONE, INDEX_NONE };
	TestTrue(TEXT("lu"), Idle());
	FDroneSimWorkshop::FShape Shape = Shop->Drones()[0].Shape;
	Shape.Sizes[0] = 0.12;
	Shop->Try(0, Same, Shape);
	TestTrue(TEXT("calculé"), Idle());
	const FDroneSimWorkshop::FView View = Shop->Read();
	const TSharedPtr<const FDroneSimModel> Kept = Shop->Model(true), Draft = Shop->Model(false);
	if (!TestTrue(TEXT("les deux dessins"), Kept && Draft && View.After && View.After->FrontShare > 0 && View.After->Agility.X > 0))
	{
		return false;
	}
	auto Find = [](const FDroneSimModel& Model, const TCHAR* Slot) { return Model.Pieces.FindByPredicate([&](const FDroneSimPiece& One) { return One.Slot == Slot; }); };
	// 110,3 puis 120 mm du centre, à 45° : devant est x, la gauche est -y dans Unreal.
	for (const auto& [Model, Side] : { TPair<const FDroneSimModel*, double>(Kept.Get(), 7.8), { Draft.Get(), 8.485 } })
	{
		const FDroneSimPiece* Prop = Find(*Model, TEXT("prop.front_left"));
		if (!TestNotNull(TEXT("hélice avant gauche"), Prop))
		{
			return false;
		}
		TestTrue(TEXT("à sa place : ") + Prop->Center.ToString(), FMath::IsNearlyEqual(Prop->Center.X, Side, 0.02) && FMath::IsNearlyEqual(Prop->Center.Y, -Side, 0.02));
		// Betaflight : le moteur avant gauche tourne dans le sens horaire, vu de dessus. Devant part donc à droite.
		const FVector After = FQuat(Prop->Axis, 0.1 * Prop->Spin).RotateVector(FVector::ForwardVector);
		TestTrue(TEXT("sens de l'hélice"), Prop->Spin != 0 && After.Y > 0.05);
		FBox Box(ForceInit);
		for (int32 i = 0; i < Prop->Num(); ++i)
		{
			Box += Prop->At(i) - Prop->Center;
		}
		TestTrue(TEXT("taille d'une hélice de 5 pouces ") + Box.ToString(), Box.GetSize().GetMax() > 10.5 && Box.GetSize().GetMax() < 12.8);
	}
	// Volume compté sur les triangles affichés, même signe que le cube du moteur : les faces regardent dehors.
	auto Volume = [](const UStaticMesh& Mesh)
	{
		const FStaticMeshLODResources& Drawn = Mesh.GetRenderData()->LODResources[0];
		const FIndexArrayView Order = Drawn.IndexBuffer.GetArrayView();
		double Out = 0;
		for (int32 i = 0; i + 2 < Order.Num(); i += 3)
		{
			const FVector A(Drawn.VertexBuffers.PositionVertexBuffer.VertexPosition(Order[i])), B(Drawn.VertexBuffers.PositionVertexBuffer.VertexPosition(Order[i + 1])), C(Drawn.VertexBuffers.PositionVertexBuffer.VertexPosition(Order[i + 2]));
			Out += A.Dot(B ^ C) / 6;
		}
		return Out;
	};
	const double Cube = Volume(*LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube")));
	TestEqual(TEXT("cube du moteur, 1 m"), FMath::Abs(Cube), 1e6, 1.0);
	for (const FDroneSimPiece& Piece : Draft->Pieces)
	{
		const UStaticMesh* Asset = DroneSim::AssetOf(Piece);
		const double Own = Volume(*Asset);
		TestTrue(FString::Printf(TEXT("%s : faces vers le dehors, %.3f cm3"), *Piece.Slot, Own), Own * Cube > 0);
		TSet<uint32> Roles(Piece.Roles);
		TestEqual(Piece.Slot + TEXT(" : une section par matière"), Asset->GetStaticMaterials().Num(), Roles.Num());
	}
	// Vu de derrière, la gauche du drone est à gauche de l'image, et le haut en haut.
	const FVector2D Size(800, 600);
	const TArray<FVector2D> Seen = FDroneSimStage::Project({ 180 }, { FVector::ZeroVector, FVector(0, -5, 0), FVector(0, 0, 5) }, Size);
	TestTrue(TEXT("centre"), Seen[0].Equals(Size / 2, 1e-6));
	TestTrue(TEXT("gauche"), Seen[1].X < Seen[0].X - 20);
	TestTrue(TEXT("haut"), Seen[2].Y < Seen[0].Y - 20);

	// Bras avant allongés : leurs deux hélices et leurs deux axes se tracent, rien d'autre.
	int32 Axes = 0, Rings = 0;
	const TArray<TArray<FVector>> Traced = FDroneSimStage::Moved(*Kept, *Draft);
	for (const TArray<FVector>& Line : Traced)
	{
		(Line.Num() == 2 ? Axes : Rings) += 1;
	}
	TestTrue(FString::Printf(TEXT("forme d'origine : %d axes, %d cercles"), Axes, Rings), Axes == 2 && Rings == 2);
	TestEqual(TEXT("rien de changé, rien de tracé"), FDroneSimStage::Moved(*Kept, *Kept).Num(), 0);

	// Assemblé ou éclaté, le drone entier tient dans l'image, à tout angle et dans un panneau large ou étroit ; il la remplit.
	for (const FVector2D& Panel : { FVector2D(980, 560), FVector2D(400, 600) })
	{
		for (int32 Apart = 0; Apart < 2; ++Apart)
		{
			FDroneSimStage::FView Eye;
			Eye.Apart = Apart;
			Eye.Rooms[Apart].Reset();
			FDroneSimStage::Fit(Eye.Rooms[Apart], *Draft, Apart);
			double Most = 0;
			for (Eye.Yaw = 0; Eye.Yaw < 360; Eye.Yaw += 15)
			{
				for (const FDroneSimPiece& Piece : Draft->Pieces)
				{
					TArray<FVector> Points;
					for (int32 i = 0; i < Piece.Num(); ++i)
					{
						Points.Add(Piece.At(i) + Apart * Piece.Apart);
					}
					for (const FVector2D& At : FDroneSimStage::Project(Eye, Points, Panel))
					{
						Most = FMath::Max(Most, (2 * At / Panel - FVector2D(1, 1)).GetAbsMax());
					}
				}
			}
			TestTrue(FString::Printf(TEXT("cadré, éclaté %d, panneau %.0f : %.2f"), Apart, Panel.X, Most), Most < 1 && Most > 0.8);
		}
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimCameraTest, "DroneSim.Vue",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Collé à un mur, dans n'importe quelle direction, on ne voit jamais derrière. */
bool FDroneSimCameraTest::RunTest(const FString&)
{
	const DsApi* Api = DroneSim::Api();
	if (!TestNotNull(TEXT("bibliothèque"), Api))
	{
		return false;
	}
	DsCatalog* Catalog = nullptr;
	if (!TestEqual(TEXT("catalogue"), Api->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, nullptr, 0), int32(DS_OK)))
	{
		return false;
	}
	int32 Drones = 0;
	const TArray<FDroneContent> Contents = DroneSim::ReadContents(*Catalog);
	for (const FDroneContent& One : Contents)
	{
		if (One.Kind != TEXT("drone"))
		{
			continue;
		}
		++Drones;
		DsSession* Session = nullptr;
		DsVehicle V = {};
		TestEqual(TEXT("session"), Api->create(nullptr, &Session), int32(DS_OK));
		// Un drone fait pour un autre air ne se choisit que sur son monde.
		const FDroneContent* World = One.EarthProblem.IsEmpty() ? nullptr : Contents.FindByPredicate([&](const FDroneContent& C) { return C.World.Drone == One.Id; });
		if (World)
		{
			TestEqual(*World->Id, Api->load_world(Session, Catalog, TCHAR_TO_UTF8(*World->Id)), int32(DS_OK));
		}
		TestEqual(*One.Id, Api->choose_vehicle(Session, 0, Catalog, TCHAR_TO_UTF8(*One.Id)), int32(DS_OK));
		TestEqual(TEXT("caméra"), Api->get_vehicle(Session, 0, &V), int32(DS_OK));
		Api->destroy(Session);
		// Coin du plan proche, en 4:3, le format le plus haut. Les essais de drone-core tiennent la
		// caméra à 1,2 cm au moins sous la surface du drone.
		const double Side = FMath::Tan(V.camera_fov_rad / 2);
		const double Corner = ADronePawn::NearPlaneCm * FVector(1, Side, Side * 3 / 4).Size();
		TestTrue(FString::Printf(TEXT("%s : coin à %.3f cm"), *One.Id, Corner), V.camera_fov_rad > 0 && Corner < 1.2);
	}
	Api->close_catalog(Catalog);
	TestEqual(TEXT("drones"), Drones, 4);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimOsdChoiceTest, "DroneSim.OsdChoix",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Chaque élément se masque seul ; ce qui est imposé reste, même tout masqué. */
bool FDroneSimOsdChoiceTest::RunTest(const FString&)
{
	using enum EDroneOsdItem;
	const EDroneOsdItem All[] = { Imposed, Battery, Current, Speed, Clock, Laps, Gate };
	auto Hidden = [&](TFunctionRef<void(FDroneOsdOptions&)> Change)
	{
		FDroneOsdOptions Options;
		Change(Options);
		TArray<EDroneOsdItem> Out;
		for (const EDroneOsdItem Item : All)
		{
			if (!DroneSim::OsdShows(Item, Options))
			{
				Out.Add(Item);
			}
		}
		return Out;
	};
	TestTrue(TEXT("par défaut, tout"), Hidden([](FDroneOsdOptions&) {}).IsEmpty());
	TestTrue(TEXT("tout masqué : l'imposé reste"), Hidden([](FDroneOsdOptions& O) { O.bShown = false; }) == TArray<EDroneOsdItem>{ Battery, Current, Speed, Clock, Laps, Gate });
	TestTrue(TEXT("courant seul"), Hidden([](FDroneOsdOptions& O) { O.bCurrent = false; }) == TArray<EDroneOsdItem>{ Current });
	TestTrue(TEXT("vitesse seule"), Hidden([](FDroneOsdOptions& O) { O.Speed = 0; }) == TArray<EDroneOsdItem>{ Speed });
	TestTrue(TEXT("tours seuls"), Hidden([](FDroneOsdOptions& O) { O.bLaps = false; }) == TArray<EDroneOsdItem>{ Laps });
	TestTrue(TEXT("portique seul"), Hidden([](FDroneOsdOptions& O) { O.bGate = false; }) == TArray<EDroneOsdItem>{ Gate });
	TSet<FColor> Seen;
	for (const FColor& Color : { FColor::Green, FColor::Orange, FColor::Red, FColor::Yellow, FColor::White, FColor::Cyan })
	{
		TestEqual(TEXT("couleurs normales gardées"), DroneSim::OsdColor(Color, false), Color);
		Seen.Add(DroneSim::OsdColor(Color, true));
	}
	TestEqual(TEXT("couleurs distinctes, toutes différentes"), Seen.Num(), 6);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimOsdAlertTest, "DroneSim.OsdAlerte",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Plusieurs alertes ensemble : la plus grave seule. */
bool FDroneSimOsdAlertTest::RunTest(const FString&)
{
	auto Is = [&](const TCHAR* What, bool bFrozen, uint32 Battery, uint32 Place, EDroneAlert Wanted)
	{
		TestEqual(What, (int32)DroneSim::WorstAlert(bFrozen, Battery, Place), (int32)Wanted);
	};
	Is(TEXT("rien"), false, 0, DS_PLACE_INSIDE, EDroneAlert::None);
	Is(TEXT("les trois"), true, 3, DS_PLACE_OUTSIDE, EDroneAlert::Frozen);
	Is(TEXT("hors de la carte avant la batterie vide"), false, 3, DS_PLACE_OUTSIDE, EDroneAlert::Outside);
	Is(TEXT("hors de la carte avant de se poser"), false, 2, DS_PLACE_OUTSIDE, EDroneAlert::Outside);
	Is(TEXT("batterie faible avant le bord"), false, 1, DS_PLACE_NEAR_EDGE, EDroneAlert::Low);
	Is(TEXT("bord seul"), false, 0, DS_PLACE_NEAR_EDGE, EDroneAlert::Edge);
	Is(TEXT("valeur inconnue : la plus grave"), false, 9, DS_PLACE_INSIDE, EDroneAlert::Empty);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimOsdSizeTest, "DroneSim.OsdTaille",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** À 150 %, les lignes les plus longues d'un vol restent dans l'écran et ne se touchent pas. */
bool FDroneSimOsdSizeTest::RunTest(const FString&)
{
	struct FLine
	{
		const TCHAR* Text;
		float X, Y, Size = 1;
	};
	// Ce que DrawHUD, DrawRace et DrawLesson peuvent montrer ensemble, à ses places.
	const FLine Lines[] = {
		{ TEXT("12:34.567"), 0.05f, 0.05f, 1.5f }, { TEXT("+12.345"), 0.05f, 0.13f }, { TEXT("Dernier  12:34.567"), 0.05f, 0.19f, 0.8f },
		{ TEXT("Meilleur  12:34.567"), 0.05f, 0.235f, 0.8f }, { TEXT("3 tours  12:34.567"), 0.05f, 0.28f, 0.8f }, { TEXT("Record  12:34.567"), 0.05f, 0.325f, 0.8f },
		{ TEXT("Tour 12   12:34.567"), 0.5f, 0.19f, 1.5f }, { TEXT("Meilleur tour"), 0.5f, 0.27f, 0.8f }, { TEXT("Le plus de temps perdu : passage 12"), 0.5f, 0.315f, 0.7f },
		{ TEXT("12:34"), 0.95f, 0.05f }, { TEXT("Tours non enregistrés"), 0.95f, 0.13f, 0.7f },
		{ TEXT("BETAFLIGHT NE RÉPOND PLUS"), 0.5f, 0.42f }, { TEXT("Baisse l'interrupteur d'armement : retour au départ"), 0.5f, 0.48f },
		{ TEXT("PAS PRÊT"), 0.5f, 0.75f }, { TEXT("gaz non bas, drone trop incliné"), 0.5f, 0.81f },
		{ TEXT("16.8 V   120 A   1300 mAh"), 0.05f, 0.90f }, { TEXT("DÉSARMÉ   ANGLE   ASSISTÉ"), 0.5f, 0.90f }, { TEXT("188 km/h   123.4 m"), 0.95f, 0.90f },
		{ TEXT("Non classé : dégâts, météo"), 0.5f, 0.955f, 0.7f }, { TEXT("Person: 123 m along the ground"), 0.95f, 0.955f, 0.7f },
	};
	const UFont* Font = GEngine->GetMediumFont();
	for (const FVector2D& Clip : { FVector2D(1280, 720), FVector2D(1920, 1080), FVector2D(2560, 1440) })
	{
		TArray<FBox2D> Seen;
		for (const FLine& Line : Lines)
		{
			// Comme ADroneOsd::Write.
			const double Usual = Line.Size * FMath::Max(1.5, Clip.Y / 480), Width = Usual * Font->GetStringSize(Line.Text);
			const double Growth = DroneSim::OsdGrowth(1.5f, Line.X, Line.Y, Width / Clip.X), Scale = Growth * Usual;
			TestTrue(FString(TEXT("jamais plus petit que d'habitude : ")) + Line.Text, Growth >= 1);
			const FVector2D At(Line.X * (Clip.X - Growth * Width), Line.Y * Clip.Y);
			const FBox2D Box(At - FVector2D(4 * Scale, Scale), At + FVector2D(Growth * Width + 4 * Scale, Font->GetMaxCharHeight() * Scale + Scale));
			TestTrue(FString::Printf(TEXT("dans l'écran, %.0f : %s"), Clip.Y, Line.Text), Box.Min.X >= 0 && Box.Min.Y >= 0 && Box.Max.X <= Clip.X && Box.Max.Y <= Clip.Y);
			for (int32 i = 0; i < Seen.Num(); ++i)
			{
				TestFalse(FString::Printf(TEXT("%.0f : « %s » touche « %s »"), Clip.Y, Line.Text, Lines[i].Text), Box.Intersect(Seen[i]));
			}
			Seen.Add(Box);
		}
	}
	TestEqual(TEXT("ligne courte : taille demandée"), DroneSim::OsdGrowth(1.5f, 0.5f, 0.42f, 0.2f), 1.5f);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimContentsTest, "DroneSim.Contenus",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le contenu livré arrive entier jusqu'à Unreal ; un identifiant inconnu n'est jamais remplacé. */
bool FDroneSimContentsTest::RunTest(const FString&)
{
	const DsApi* Api = DroneSim::Api();
	DsCatalog* Catalog = nullptr;
	if (!TestNotNull(TEXT("bibliothèque"), Api) || !TestEqual(TEXT("catalogue"), Api->open_catalog(TCHAR_TO_UTF8(*DroneSim::BaseFolder()), &Catalog, nullptr, 0), int32(DS_OK)))
	{
		return false;
	}
	const TArray<FDroneContent> Contents = DroneSim::ReadContents(*Catalog);
	TArray<FString> Lines;
	FFileHelper::LoadFileToStringArray(Lines, *(DroneSim::BaseFolder() / TEXT("extension.toml")));
	const int32 Written = Lines.FilterByPredicate([](const FString& L) { return L.StartsWith(TEXT("[[content]]")); }).Num();
	TestTrue(TEXT("contenus écrits"), Written > 0);
	TestEqual(TEXT("contenus"), Contents.Num(), Written);
	TestTrue(TEXT("vent d'une météo"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/venteux") && C.Kind == TEXT("weather") && C.Wind == 6 && C.Gust == 9 && C.Visibility == 20000; }));
	TestTrue(TEXT("ambiances d'une carte, dans l'ordre"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/bando") && C.Looks == TArray<FString>{ TEXT("overcast"), TEXT("evening"), TEXT("night") }; }));
	TestTrue(TEXT("pluie d'une météo"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/averse") && C.Precipitation == DS_PRECIPITATION_RAIN && C.PrecipitationRate == 20; }));
	TestTrue(TEXT("temps sec"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/brume") && C.Precipitation == DS_PRECIPITATION_NONE; }));
	TestTrue(TEXT("drone conseillé pour la maison"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/maison") && C.Drone == TEXT("etherfpv.base/whoop-65-1s"); }));
	TestTrue(TEXT("mode que les menus proposent"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == TEXT("etherfpv.base/contre-la-montre") && C.Kind == TEXT("mode"); }));
	TestTrue(TEXT("drone par défaut"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.Id == DroneSim::DefaultDrone && C.Kind == TEXT("drone"); }));
	TestTrue(TEXT("accents"), Contents.ContainsByPredicate([](const FDroneContent& C) { return C.TitleFr == TEXT("Première pièce"); }));
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	for (const FDroneContent& One : Contents)
	{
		TestTrue(*One.Id, One.State == EDroneContentState::Available && One.Problem.IsEmpty() && One.Version == TEXT("1.14.0") && !One.bCalibrated);
		if (One.Kind == TEXT("map"))
		{
			auto* Map = World->SpawnActor<ADroneGeneratedMap>();
			Map->Load(One.Id, Catalog);
			TestTrue(*(One.Id + Map->GetError()), Map->GetView() && One.Id == UTF8_TO_TCHAR(Map->GetView()->content_id));
			// Le bout arrondi d'un poteau, touché par le simulateur, se voit aussi.
			for (uint32 i = 0; Map->GetView() && i < Map->GetView()->map.capsule_count; ++i)
			{
				const DsCapsule& Rod = Map->GetView()->map.capsules[i];
				const double Gap = Map->DistanceToSurface(DroneSim::ToUnreal(Rod.ends_m[0]) + FVector(0, 0, 100 * Rod.radius_m));
				TestTrue(FString::Printf(TEXT("%s, bout %u invisible à %.1f cm"), *One.Id, i, Gap), Gap <= 5);
			}
			Map->Destroy();
		}
	}
	auto* Unknown = World->SpawnActor<ADroneGeneratedMap>();
	Unknown->Load(TEXT("absente"), Catalog);
	TestTrue(TEXT("carte inconnue"), !Unknown->GetView() && Unknown->GetError().Contains(TEXT("etherfpv.base/absente")));
	World->DestroyWorld(false);
	Api->close_catalog(Catalog);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimPathsTest, "DroneSim.Chemins",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Dans l'éditeur, les fichiers viennent du dépôt. Le jeu empaqueté est essayé par scripts/empaqueter.sh. */
bool FDroneSimPathsTest::RunTest(const FString&)
{
	const FString Project = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
	const FString Library = DroneSim::GameFile(DroneSim::EGameFile::Library), Betaflight = DroneSim::GameFile(DroneSim::EGameFile::Betaflight), Base = DroneSim::GameFile(DroneSim::EGameFile::Base);
	TestEqual(TEXT("simulateur"), Library, Project / TEXT("rust/target/release/libdrone_cabi.so"));
	TestEqual(TEXT("Betaflight"), Betaflight, Project / TEXT("external/betaflight/obj/main/betaflight_SITL.elf"));
	TestEqual(TEXT("contenus"), Base, Project / TEXT("extensions/etherfpv.base"));
	TestTrue(TEXT("simulateur présent"), FPaths::FileExists(Library));
	TestTrue(TEXT("Betaflight présent"), FPaths::FileExists(Betaflight));
	TestTrue(TEXT("contenus présents"), FPaths::FileExists(Base / TEXT("extension.toml")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimPressesTest, "DroneSim.Interrupteurs",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un appui de la radio compte une fois ; ni le premier regard, ni un rebranchement n'en font un. */
bool FDroneSimPressesTest::RunTest(const FString&)
{
	FDronePresses One;
	TestFalse(TEXT("appuis d'avant le vol"), One.Update(true, 3));
	TestFalse(TEXT("rien de neuf"), One.Update(true, 3));
	TestTrue(TEXT("appui"), One.Update(true, 4));
	TestFalse(TEXT("une seule fois"), One.Update(true, 4));
	TestFalse(TEXT("débranchée"), One.Update(false, 0));
	TestFalse(TEXT("rebranchée"), One.Update(true, 9));
	TestFalse(TEXT("rebranchée entre deux images"), One.Update(true, 0));
	TestTrue(TEXT("nouvel appui"), One.Update(true, 1));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimStopTest, "DroneSim.Arret",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un refus garde sa raison et n'empêche pas le vol suivant ; un arrêt rend tout à zéro. */
bool FDroneSimStopTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	auto* Sim = Game->GetSubsystem<UDroneSimSubsystem>();
	auto IsAvailable = [&](const TCHAR* Id)
	{
		return Sim->GetContents().ContainsByPredicate([&](const FDroneContent& C) { return C.Id == Id && C.State == EDroneContentState::Available; });
	};
	auto* Map = Game->GetWorld()->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("piece"), Sim->GetCatalog());
	Sim->StartFlight(TEXT("absent"));
	TestTrue(TEXT("refus nommé"), Sim->HasFailed() && Sim->GetFailure().Contains(TEXT("etherfpv.base/absent")));
	TestEqual(TEXT("raison toujours montrée"), Sim->GetMessage(), Sim->GetFailure());
	Sim->StartFlight(TEXT("5INCH-6S"));
	TestTrue(TEXT("autre casse : refusé"), Sim->GetFailure().Contains(TEXT("5INCH-6S")));
	TestTrue(TEXT("le bon drone reste disponible"), IsAvailable(DroneSim::DefaultDrone));
	Sim->StartFlight(TEXT("whoop-65-1s"));
	TestTrue(TEXT("vol possible après deux refus"), !Sim->HasFailed() && Sim->GetVehicle().diameter_m > 0);
	const double Small = Sim->GetVehicle().diameter_m;
	// Un tour avant et un après une réapparition : le noyau dit deux fois « 1 ».
	DsEvent Lap = {};
	Lap.object = DS_GAME_LAP;
	Lap.data[0] = 1;
	Sim->HandleGame(Lap);
	Sim->HandleGame(Lap);
	TestEqual(TEXT("deuxième tour du vol"), Sim->GetLap().Number, 2u);
	// L'avertissement est aussitôt remplacé par un autre message : la note reste.
	DsEvent Open = {}, Next = {};
	Open.kind = DS_EVENT_NETWORK;
	Open.object = DS_NETWORK_OPEN;
	Next.kind = DS_EVENT_FC_SILENT;
	const FString Ports = DroneSim::Said(TEXT("note.ports"), Sim->GetFlightView().bEnglish);
	TestFalse(TEXT("ports fermés"), Sim->GetNotice().Contains(Ports));
	Sim->HandleEvent(Open);
	Sim->HandleEvent(Next);
	TestTrue(TEXT("ports ouverts, dit tout le vol"), Sim->GetNotice().Contains(Ports));
	Sim->StopFlight();
	TestFalse(TEXT("vol suivant : rien de l'ancien"), Sim->GetNotice().Contains(Ports));
	TestEqual(TEXT("plus de tour"), Sim->GetLap().Number, 0u);
	// Un vol met une seconde à se fermer : ouvrir puis quitter les réglages n'attend pas. Drone absent : aucun Betaflight, aucun fichier.
	Sim->Closing = Async(EAsyncExecution::Thread, [Before = Sim->Closing]
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			FPlatformProcess::Sleep(1);
		}).Share();
	FString Error;
	const double Asked = FPlatformTime::Seconds();
	TUniquePtr<FDroneSimTuner> Tuner = Sim->OpenTuner(TEXT("absent"), {}, Error);
	const bool bBusy = Tuner && Tuner->Read().bBusy;
	Tuner.Reset();
	const double Took = FPlatformTime::Seconds() - Asked;
	TestTrue(FString::Printf(TEXT("réglages ouverts et quittés sans attendre : %.2f s"), Took), bBusy && Took < 0.3);
	// L'établi, de même : quitté pendant son ouverture, puis essayé jusqu'à son refus. Drone absent : dit, sans plantage.
	TUniquePtr<FDroneSimBench> Bench = Sim->OpenBench(TEXT("absent"), {}, {}, Error);
	TestTrue(TEXT("établi en cours"), Bench && !Bench->Read().bReady && !Bench->Read().bFailed);
	Bench.Reset();
	Bench = Sim->OpenBench(TEXT("absent"), {}, {}, Error);
	Bench->GetOpening().Wait();
	TestTrue(TEXT("drone absent : établi refusé"), Bench->Read().bFailed && !Bench->Read().bReady);
	Bench.Reset();
	// Le logiciel officiel : celui qu'on désigne, ou rien.
	const FString Kept = FPlatformMisc::GetEnvironmentVariable(TEXT("DRONE_BETAFLIGHT_APP"));
	const FString Here = FPaths::ConvertRelativePathToFull(FPaths::GetProjectFilePath());
	FPlatformMisc::SetEnvironmentVar(TEXT("DRONE_BETAFLIGHT_APP"), *Here);
	TestEqual(TEXT("logiciel désigné"), FDroneSimBench::FindApp(), Here);
	FPlatformMisc::SetEnvironmentVar(TEXT("DRONE_BETAFLIGHT_APP"), *(Here + TEXT(".absent")));
	TestTrue(TEXT("logiciel désigné mais absent"), FDroneSimBench::FindApp().IsEmpty());
	FPlatformMisc::SetEnvironmentVar(TEXT("DRONE_BETAFLIGHT_APP"), *Kept);
	TestEqual(TEXT("plus de drone"), Sim->GetVehicle().diameter_m, 0.0);
	Sim->StartFlight(DroneSim::DefaultDrone);
	TestTrue(TEXT("autre drone"), Sim->GetVehicle().diameter_m > 2 * Small);
	Map->Destroy();
	Sim->StopFlight();
	Map = Game->GetWorld()->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("absente"), Sim->GetCatalog());
	Sim->StartFlight(DroneSim::DefaultDrone);
	TestTrue(TEXT("carte refusée : aucun vol"), Sim->HasFailed() && Sim->GetVehicle().diameter_m == 0 && IsAvailable(DroneSim::DefaultDrone));
	UWorld* World = Game->GetWorld();
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimMapTest, "DroneSim.Carte",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un obstacle ajouté à la main est trouvé ; un paquet absent est refusé avec une explication. */
bool FDroneSimMapTest::RunTest(const FString&)
{
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("/absent"), nullptr);
	TestTrue(TEXT("paquet absent"), !Map->GetView() && !Map->GetError().IsEmpty());
	World->SpawnActor<AActor>();
	TestNull(TEXT("rien d'ajouté"), DroneSim::FindAddedSolid(*World));
	AActor* Wall = World->SpawnActor<AActor>();
	Wall->Tags.Add(DroneSim::CollisionTag);
	TestTrue(TEXT("mur ajouté"), DroneSim::FindAddedSolid(*World) == Wall);
	World->DestroyWorld(false);
	return true;
}

/** Nombre d'arbres posés à moins de 1 mm de ce point. */
static int32 CountAt(const TArray<FTransform>& Trees, const FVector& At)
{
	return Trees.FilterByPredicate([&](const FTransform& Tree) { return Tree.GetLocation().Equals(At, 0.1); }).Num();
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimTreesTest, "DroneSim.Arbres",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Un arbre par tronc, à sa place, le même à chaque vol ; rien ne se touche, seule la forme cachée fait de l'ombre. */
bool FDroneSimTreesTest::RunTest(const FString&)
{
	if (!FPackageName::DoesPackageExist(TEXT("/Game/Decor/SM_Arbre_Pin")))
	{
		AddError(TEXT("décors absents : lancer scripts/decors.sh"));
		return false;
	}
	TArray<FTransform> Trunks;
	for (int32 i = 0; i < 40; ++i)
	{
		Trunks.Add(FTransform(FQuat::Identity, FVector(300 * i, 170 * (i % 7), 700), FVector(1.1)));
	}
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	TArray<FTransform> Seen[2], Shades[2];
	for (int32 Flight = 0; Flight < 2; ++Flight)
	{
		auto* Map = World->SpawnActor<ADroneGeneratedMap>();
		Map->AddTrees(Trunks);
		TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
		for (const UInstancedStaticMeshComponent* Part : Parts)
		{
			const bool bShade = Part->bHiddenInGame;
			TestTrue(TEXT("sans choc"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
			TestTrue(TEXT("ombre de la forme cachée seulement"), Part->CastShadow == bShade && Part->bCastHiddenShadow == bShade);
			for (int32 i = 0; i < Part->GetInstanceCount(); ++i)
			{
				Part->GetInstanceTransform(i, (bShade ? Shades : Seen)[Flight].AddDefaulted_GetRef(), true);
			}
		}
	}
	TestEqual(TEXT("une ombre par arbre"), Shades[0].Num(), Trunks.Num());
	if (TestEqual(TEXT("un arbre par tronc"), Seen[0].Num(), Trunks.Num()) && TestEqual(TEXT("autant au second vol"), Seen[1].Num(), Trunks.Num()))
	{
		for (int32 i = 0; i < Trunks.Num(); ++i)
		{
			TestTrue(TEXT("même arbre à chaque vol"), Seen[0][i].Equals(Seen[1][i], 0.01));
			TestEqual(TEXT("un seul arbre au sommet du tronc"), CountAt(Seen[0], Trunks[i].GetLocation()), 1);
			TestEqual(TEXT("une seule ombre au sommet du tronc"), CountAt(Shades[0], Trunks[i].GetLocation()), 1);
		}
	}
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimEdgeTest, "DroneSim.Lisiere",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** La lisière reste hors de la carte, la même à chaque vol, et rien ne s'y cogne. */
bool FDroneSimEdgeTest::RunTest(const FString&)
{
	const FBox2D Map(FVector2D(-300, -8000), FVector2D(11700, 0));
	const TArray<TArray<FTransform>> Places = DroneSim::EdgeTrees(Map, 470, 200, 4500), Again = DroneSim::EdgeTrees(Map, 470, 200, 4500);
	int32 Count = 0;
	for (int32 k = 0; k < Places.Num(); ++k)
	{
		if (!TestEqual(TEXT("autant au second vol"), Again[k].Num(), Places[k].Num()))
		{
			return false;
		}
		for (int32 i = 0; i < Places[k].Num(); ++i)
		{
			const double Away = FMath::Sqrt(Map.ComputeSquaredDistanceToPoint(FVector2D(Places[k][i].GetLocation())));
			TestTrue(TEXT("hors de la carte, pas trop loin"), Away >= 200 && Away < 4500);
			TestTrue(TEXT("même arbre à chaque vol"), Places[k][i].Equals(Again[k][i], 0));
		}
		Count += Places[k].Num();
	}
	// Surface de la ceinture divisée par celle d'un carré, à 10 % près.
	const double Expected = (Map.ExpandBy(4500).GetArea() - Map.ExpandBy(200).GetArea()) / (470 * 470);
	TestTrue(TEXT("aussi serrée que demandé"), FMath::Abs(Count / Expected - 1) < 0.1);
	if (!FPackageName::DoesPackageExist(TEXT("/Game/Decor/SM_Lisiere_Pin")))
	{
		AddError(TEXT("décors absents : lancer scripts/decors.sh"));
		return false;
	}
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Planted = World->SpawnActor<ADroneGeneratedMap>();
	Planted->PlantEdge(TEXT("Lisiere"), Places);
	TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Planted);
	TestEqual(TEXT("un lot par modèle"), Parts.Num(), Places.Num());
	for (const UInstancedStaticMeshComponent* Part : Parts)
	{
		TestTrue(TEXT("sans choc"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
	}
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimWoodTest, "DroneSim.Bois",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Une vraie petite carte, lue comme en vol : 28 troncs debout sur un sol en pente, un couché, puis sa lisière.
 * Les places attendues viennent de `drone-map objects` : est, nord et hauteur du pied, en mètres. */
bool FDroneSimWoodTest::RunTest(const FString&)
{
	if (!FPackageName::DoesPackageExist(TEXT("/Game/Decor/SM_Arbre_Pin")) || !FPackageName::DoesPackageExist(TEXT("/Game/Decor/SM_Lisiere_Pin")))
	{
		AddError(TEXT("décors absents : lancer scripts/decors.sh"));
		return false;
	}
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("maps/tests/petit-bois.dsmap")), nullptr);
	if (TestTrue(TEXT("carte lue ") + Map->GetError(), Map->GetView() != nullptr))
	{
		TestTrue(TEXT("forêt"), Map->IsForest());
		TestFalse(TEXT("sans horizon prolongé"), Map->WantsHorizon());
		TArray<FTransform> Trees, Edge;
		TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
		for (const UInstancedStaticMeshComponent* Part : Parts)
		{
			TArray<FTransform>* Into = Part->GetName().StartsWith(TEXT("Arbre")) ? &Trees : Part->GetName().StartsWith(TEXT("Lisiere")) ? &Edge : nullptr;
			for (int32 i = 0; Into && i < Part->GetInstanceCount(); ++i)
			{
				Part->GetInstanceTransform(i, Into->AddDefaulted_GetRef(), true);
			}
		}
		TestEqual(TEXT("aucun arbre sur le tronc couché"), Trees.Num(), 28);
		// Le nord d'une carte est vers les Y négatifs d'Unreal. Les troncs font 7 m.
		for (const FVector& Foot : { FVector(20.887, 9.087, -0.519), FVector(2.453, 21.451, -0.172), FVector(32.25, 7, -0.536), FVector(12.25, 18, -0.337) })
		{
			TestEqual(FString::Printf(TEXT("arbre à %.1f m est, %.1f m nord"), Foot.X, Foot.Y), CountAt(Trees, FVector(100 * Foot.X, -100 * Foot.Y, 100 * Foot.Z + 700)), 1);
		}
		const FBox2D Ground(FVector2D(0, -2400), FVector2D(4000, 0));
		TestTrue(TEXT("lisière posée"), Edge.Num() > 100);
		for (const FTransform& Tree : Edge)
		{
			const FVector At = Tree.GetLocation();
			TestTrue(TEXT("lisière hors de la carte"), Ground.ComputeSquaredDistanceToPoint(FVector2D(At)) >= FMath::Square(199.0));
			TestTrue(TEXT("lisière au sol"), FMath::Abs(At.Z) < 250);
		}
	}
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimTopsTest, "DroneSim.Cimes",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Troncs solides au-dessus de 7 m : l'écorce affichée est à 5 cm au plus de la forme touchée. Sans arbres, la forme se voit. */
bool FDroneSimTopsTest::RunTest(const FString&)
{
	static const TCHAR* Names[] = { TEXT("Frene1"), TEXT("Frene2"), TEXT("Chene1"), TEXT("Chene2"), TEXT("Tremble"), TEXT("Pin") };
	IConsoleVariable* Detail = IConsoleManager::Get().FindConsoleVariable(TEXT("DroneSim.Arbres"));
	const int32 Usual = Detail->GetInt();
	for (const bool bTrees : { true, false })
	{
		Detail->Set(bTrees ? Usual : 0, ECVF_SetByConsole);
		UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
		auto* Map = World->SpawnActor<ADroneGeneratedMap>();
		Map->Load(FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("maps/tests/bois-solide.dsmap")), nullptr);
		int32 Kinds = 0, Tops = 0, Trees = 0;
		TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
		auto Find = [&](const FString& Name)
		{
			UInstancedStaticMeshComponent** Part = Parts.FindByPredicate([&](const UInstancedStaticMeshComponent* One) { return One->GetName() == Name; });
			return Part ? *Part : nullptr;
		};
		if (!TestTrue(TEXT("carte lue ") + Map->GetError(), Map->GetView() != nullptr))
		{
			World->DestroyWorld(false);
			break;
		}
		for (const UInstancedStaticMeshComponent* Part : Parts)
		{
			Trees += Part->GetName().StartsWith(TEXT("Arbre")) ? Part->GetInstanceCount() : 0;
		}
		const DsMap& Read = Map->GetView()->map;
		for (uint32 m = 0; m < Read.mesh_count; ++m)
		{
			const DsMesh& Mesh = Read.meshes[m];
			const uint32 Kind = Mesh.material - 21;
			if (Kind >= UE_ARRAY_COUNT(Names))
			{
				continue;
			}
			++Kinds;
			const UInstancedStaticMeshComponent* Shape = Find(FString::Printf(TEXT("Forme%u"), m));
			const UInstancedStaticMeshComponent* Tree = Find(FString::Printf(TEXT("Arbre%u"), Kind));
			Tops += Shape->GetInstanceCount();
			TestEqual(FString(Names[Kind]) + TEXT(" : la forme se voit seulement sans arbre"), Shape->IsVisible(), !bTrees);
			if (!TestEqual(FString(Names[Kind]) + TEXT(" : arbre affiché"), Tree != nullptr, bTrees) || !Tree)
			{
				continue;
			}
			for (int32 i = 0; i < Shape->GetInstanceCount(); ++i)
			{
				FTransform Solid, Seen;
				Shape->GetInstanceTransform(i, Solid, true);
				bool bSame = false;
				for (int32 k = 0; k < Tree->GetInstanceCount() && !bSame; ++k)
				{
					Tree->GetInstanceTransform(k, Seen, true);
					bSame = Seen.Equals(Solid, 0.001);
				}
				TestTrue(FString(Names[Kind]) + TEXT(" : même place, même tour, même échelle"), bSame);
			}
			const UStaticMesh* Model = Tree->GetStaticMesh();
			TestTrue(TEXT("bon modèle ") + Model->GetName(), Model->GetName() == FString(TEXT("SM_Arbre_")) + Names[Kind]);
			const FStaticMeshLODResources& Lod = Model->GetRenderData()->LODResources[0];
			const FIndexArrayView Index = Lod.IndexBuffer.GetArrayView();
			// Sous le raccord, la forme est à l'intérieur du tronc de la carte : ni vue ni touchée.
			double Worst = 0, Inside = 0, WorstHeight = 0;
			for (uint32 v = 0; v < Mesh.vertex_count; ++v)
			{
				const float* At = Mesh.vertices + 3 * v;
				const FVector Point = DroneSim::ToUnreal({ At[0], At[1], At[2] });
				double Near = UE_DOUBLE_BIG_NUMBER;
				for (const FStaticMeshSection& Part : Lod.Sections)
				{
					if (Model->GetStaticMaterials()[Part.MaterialIndex].MaterialSlotName != TEXT("Bois"))
					{
						continue;
					}
					auto Corner = [&](uint32 k) { return FVector(Lod.VertexBuffers.PositionVertexBuffer.VertexPosition(Index[Part.FirstIndex + k])); };
					for (uint32 t = 0; t < Part.NumTriangles; ++t)
					{
						Near = FMath::Min(Near, FVector::DistSquared(Point, FMath::ClosestPointOnTriangleToPoint(Point, Corner(3 * t), Corner(3 * t + 1), Corner(3 * t + 2))));
					}
				}
				if (Point.Z < 0)
				{
					Inside = FMath::Max(Inside, FMath::Sqrt(Near));
				}
				else if (FMath::Sqrt(Near) > Worst)
				{
					Worst = FMath::Sqrt(Near);
					WorstHeight = Point.Z;
				}
			}
			AddInfo(FString::Printf(TEXT("DRONESIM_CIME %s ecart_cm=%.1f a_cm=%.0f dans_le_tronc_cm=%.1f"), Names[Kind], Worst, WorstHeight, Inside));
			TestTrue(FString::Printf(TEXT("%s : écorce à %.1f cm de la forme, 5 permis"), Names[Kind], Worst), Worst <= 5);
		}
		TestEqual(TEXT("les six modèles"), Kinds, 6);
		TestTrue(TEXT("des troncs solides"), Tops > 20);
		TestEqual(TEXT("autant d'arbres que de troncs solides"), Trees, bTrees ? Tops : 0);
		World->DestroyWorld(false);
	}
	Detail->Set(Usual, ECVF_SetByConsole);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimNetTest, "DroneSim.Filet",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** L'arène du duel : le jour traverse son filet, à 15 m, et lui seul. */
bool FDroneSimNetTest::RunTest(const FString&)
{
	if (!FPackageName::DoesPackageExist(TEXT("/Game/Decor/MI_Filet")))
	{
		AddError(TEXT("décors absents : lancer scripts/decors.sh"));
		return false;
	}
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("maps/tests/arene-duel.dsmap")), nullptr);
	if (TestTrue(TEXT("carte lue ") + Map->GetError(), Map->GetView() != nullptr))
	{
		int32 Nets = 0;
		TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
		for (const UInstancedStaticMeshComponent* Part : Parts)
		{
			if (!Part->GetName().StartsWith(TEXT("Forme")))
			{
				continue;
			}
			const bool bClear = Part->GetMaterial(0)->GetBlendMode() == BLEND_Translucent;
			TestEqual(Part->GetName() + TEXT(" : une ombre, sauf sous le filet"), Part->CastShadow != 0, !bClear);
			Nets += bClear;
			FTransform Place;
			if (bClear && TestTrue(TEXT("filet posé"), Part->GetInstanceTransform(0, Place, true)))
			{
				TestEqual(TEXT("hauteur du filet"), Place.GetLocation().Z, 1500.0, 1.0);
			}
		}
		TestEqual(TEXT("un seul filet"), Nets, 1);
	}
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimSoundTest, "DroneSim.Son",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Force d'une fréquence dans une seconde de son, pour une oreille. */
static double Loudness(const TArray<float>& Samples, int32 Ear, double Hertz, double Rate)
{
	double Real = 0, Imaginary = 0;
	const int32 Count = Samples.Num() / 2;
	for (int32 i = 0; i < Count; ++i)
	{
		// Fenêtre de Hann : une note forte ne déborde pas sur ses voisines.
		const double Window = 0.5 - 0.5 * FMath::Cos(UE_DOUBLE_TWO_PI * i / Count);
		const double Angle = UE_DOUBLE_TWO_PI * Hertz * i / Rate;
		Real += Window * Samples[2 * i + Ear] * FMath::Cos(Angle);
		Imaginary += Window * Samples[2 * i + Ear] * FMath::Sin(Angle);
	}
	return FMath::Sqrt(Real * Real + Imaginary * Imaginary) / Count;
}

/** Chaque moteur s'entend à la fréquence de passage de ses pales, à 1 % près, et de son côté. */
bool FDroneSimSoundTest::RunTest(const FString&)
{
	constexpr float Rate = 48000;
	auto Render = [](FRotorSound& Sound, double Seconds)
	{
		TArray<float> Out;
		Out.SetNumZeroed(2 * int32(Seconds * Rate));
		for (int32 i = 0; i < Out.Num(); i += 1024)
		{
			Sound.OnGenerateAudio(&Out[i], FMath::Min(1024, Out.Num() - i));
		}
		return Out;
	};
	for (int32 Rotor = 0; Rotor < 4; ++Rotor)
	{
		for (const double Speed : { 230.0, 1055.0, 2700.0 })
		{
			FRotorSound Sound(Rate);
			double Speeds[4] = {};
			Speeds[Rotor] = Speed;
			Sound.SetSpeeds(Speeds);
			Render(Sound, 0.2);
			const TArray<float> Heard = Render(Sound, 1);
			const double Expected = 3 * Speed / UE_DOUBLE_TWO_PI;
			const int32 Ear = Rotor < 2 ? 1 : 0;
			double Best = 0, Strongest = 0;
			for (double Ratio = 0.8; Ratio < 1.2; Ratio += 0.0025)
			{
				const double Force = Loudness(Heard, Ear, Ratio * Expected, Rate);
				if (Force > Strongest)
				{
					Strongest = Force;
					Best = Ratio;
				}
			}
			TestEqual(FString::Printf(TEXT("moteur %d à %.0f rad/s"), Rotor, Speed), Best, 1.0, 0.01);
			TestTrue(TEXT("plus fort de son côté"), Strongest > 1.2 * Loudness(Heard, 1 - Ear, Best * Expected, Rate));
		}
	}
	FRotorSound Sound(Rate);
	Sound.SetSpeeds({ 5000, 5000, 5000, 5000 });
	Render(Sound, 1);
	TestTrue(TEXT("à fond, sans saturer"), Sound.GetPeak() > 0.3f && Sound.GetPeak() < 1);
	// Un petit drone tourne trois fois plus vite : même niveau en stationnaire.
	float Hovers[2] = {};
	for (int32 i = 0; i < 2; ++i)
	{
		const double Hover = i ? 3385 : 1063;
		FRotorSound Drone(Rate);
		Drone.SetSpeeds({ Hover, Hover, Hover, Hover }, Hover);
		Render(Drone, 1);
		Hovers[i] = Drone.GetPeak();
	}
	TestTrue(FString::Printf(TEXT("niveaux %.3f et %.3f"), Hovers[0], Hovers[1]), Hovers[1] > 0.7f * Hovers[0] && Hovers[1] < 1.3f * Hovers[0]);
	Sound.SetSpeeds({ NAN, 0, -0.0, 0 });
	Render(Sound, 0.5);
	float Rest = 0;
	for (const float Value : Render(Sound, 0.1))
	{
		Rest = FMath::Max(Rest, FMath::Abs(Value));
	}
	TestTrue(TEXT("silence à l'arrêt"), Rest < 1e-4f);
	// Le vent seul : rien à 3 m/s, puis de plus en plus fort, et jamais saturé avec les moteurs à fond.
	float Winds[3] = {};
	for (int32 i = 0; i < 3; ++i)
	{
		FRotorSound Air(Rate);
		Air.SetAir(i == 0 ? 3 : i == 1 ? 9 : 18);
		Render(Air, 1);
		Winds[i] = Air.GetPeak();
	}
	TestTrue(FString::Printf(TEXT("souffle %.4f, %.4f, %.4f"), Winds[0], Winds[1], Winds[2]), Winds[0] == 0 && Winds[1] > 0.001f && Winds[2] > 3 * Winds[1]);
	FRotorSound Storm(Rate);
	Storm.SetSpeeds({ 5000, 5000, 5000, 5000 });
	Storm.SetAir(100);
	Render(Storm, 1);
	TestTrue(FString::Printf(TEXT("moteurs et vent : %.2f"), Storm.GetPeak()), Storm.GetPeak() < 1);
	// Chaque volume ne règle que son bruit.
	auto Peak = [&](double Speed, double AirSpeed, float Motors, float Wind)
	{
		FRotorSound One(Rate);
		One.SetVolumes(Motors, Wind);
		One.SetSpeeds({ Speed, Speed, Speed, Speed });
		One.SetAir(AirSpeed);
		Render(One, 1);
		return One.GetPeak();
	};
	TestEqual(TEXT("moteurs à moitié"), Peak(1063, 0, 0.5f, 1), 0.5f * Peak(1063, 0, 1, 1), 0.001f);
	TestEqual(TEXT("vent à moitié"), Peak(0, 18, 1, 0.5f), 0.5f * Peak(0, 18, 1, 1), 0.001f);
	TestEqual(TEXT("moteurs coupés, vent intact"), Peak(1063, 18, 0, 1), Peak(0, 18, 1, 1), 0.001f);
	TestEqual(TEXT("vent coupé"), Peak(0, 18, 1, 0), 0.0f);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimWeatherTest, "DroneSim.Meteo",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Du vent de la physique jusqu'aux objets montrés : manche à air, drapeaux et soleil, dans un vrai vol, au sol. */
bool FDroneSimWeatherTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Sim = Game->GetSubsystem<UDroneSimSubsystem>();
	World->SpawnActor<ADroneGeneratedMap>()->Load(TEXT("anneau-10"), Sim->GetCatalog());
	Sim->StartFlight(DroneSim::DefaultDrone);
	auto Run = [&](double Seconds, TFunctionRef<bool()> Done)
	{
		for (const double End = FPlatformTime::Seconds() + Seconds; !Done() && FPlatformTime::Seconds() < End;)
		{
			FPlatformProcess::Sleep(0.01f);
			Sim->Update();
		}
		return Done();
	};
	if (TestTrue(TEXT("vol lancé"), Run(15, [&] { return Sim->IsFlying() && Sim->GetState().phase == DS_PHASE_FLYING; })))
	{
		// Vent venu de cet azimut, et direction d'Unreal où il va : X est l'est, -Y le nord.
		struct FCase
		{
			double From;
			FVector Goes;
		};
		for (const FCase& C : { FCase{ 0, { 0, 1, 0 } }, FCase{ 90, { -1, 0, 0 } }, FCase{ 180, { 0, -1, 0 } }, FCase{ 270, { 1, 0, 0 } }, FCase{ 240, { 0.8660254, -0.5, 0 } } })
		{
			// Sans turbulence : la direction est exacte.
			const FTCHARToUTF8 Toml(*FString::Printf(TEXT("schema = 1\nid = \"essai\"\nseed = 1\nmode = \"fixed\"\nturbulence_height_m = 3.0\nsun = { elevation_deg = 30.0, azimuth_deg = %.1f }\n[[step]]\nt_s = 0.0\nwind_mps = 6.0\nwind_from_deg = %.1f\ngust_mps = 9.0\ngust_interval_s = 20.0\ngust_length_m = 40.0\nturbulence = 0.0\nroughness_m = 0.03\nvisibility_m = 20000.0\ncloud_cover = 0.2\n"), C.From, C.From));
			DsWeather W = {};
			TestEqual(TEXT("météo"), DroneSim::Api()->set_weather(Sim->Session, reinterpret_cast<const uint8*>(Toml.Get()), Toml.Length(), nullptr, 0), int32(DS_OK));
			// La boucle prend la nouvelle météo, puis la pose affichée la suit.
			const double Until = FPlatformTime::Seconds() + 0.3;
			Run(1, [&] { return FPlatformTime::Seconds() > Until; });
			TestEqual(TEXT("lecture"), DroneSim::Api()->get_weather(Sim->Session, &W), int32(DS_OK));
			auto* Sun = World->SpawnActor<ADirectionalLight>();
			Sun->SetMobility(EComponentMobility::Movable);
			auto* Shown = World->SpawnActor<ADroneWeather>();
			Shown->Show(W, *Sun, false);
			// Assez long pour que la toile ait suivi le vent.
			Shown->Tick(10);
			const double Close = FMath::Cos(FMath::DegreesToRadians(1.0));
			int32 Socks = 0, Flags = 0;
			TArray<UStaticMeshComponent*> Parts;
			Shown->GetComponents(Parts);
			for (const UStaticMeshComponent* Part : Parts)
			{
				// Première bande de chaque toile : la seule qui ne bat pas. Le mât est vertical et plus long qu'une bande.
				const bool bFlag = Part->GetStaticMesh()->GetName() == TEXT("Cube");
				const FVector Way = bFlag ? Part->GetForwardVector() : Part->GetUpVector();
				if (Part->GetComponentScale().Z > 1 || (bFlag ? Flags++ % 4 : Socks++ % 5) != 0)
				{
					continue;
				}
				TestTrue(FString::Printf(TEXT("%s, vent de %.0f° : va vers %s"), bFlag ? TEXT("drapeau") : TEXT("manche à air"), C.From, *Way.ToString()), Way.GetSafeNormal2D().Dot(C.Goes) > Close);
			}
			TestTrue(TEXT("une manche à air, deux drapeaux"), Socks == 5 && Flags == 8);
			// Soleil dans la même direction : sa lumière va au même endroit, vers le bas.
			const FVector Light = Sun->GetActorForwardVector();
			TestTrue(TEXT("soleil"), Light.GetSafeNormal2D().Dot(C.Goes) > Close && FMath::IsNearlyEqual(Light.Z, -0.5, 1e-4));
			if (C.From == 240)
			{
				TestEqual(TEXT("texte"), DroneSim::WindText(W, false), FString(TEXT("Vent supposé : 6 m/s de l'ouest-sud-ouest, rafales vers 9, à 10 m")));
				TestEqual(TEXT("texte anglais"), DroneSim::WindText(W, true), FString(TEXT("Assumed wind: 6 m/s from the west-southwest, gusts to 9, at 10 m")));
			}
			Shown->Destroy();
			Sun->Destroy();
		}
	}
	// Une météo du jeu n'écrit pas de soleil : celui de la carte ne bouge pas.
	DsWeather Shipped = {};
	TestTrue(TEXT("venteux lu, sans soleil ni nuages"), Sim->ReadWeather(TEXT("venteux"), Shipped) && !Shipped.has_sun && !Shipped.has_cloud_cover);
	auto* MapSun = World->SpawnActor<ADirectionalLight>();
	MapSun->SetMobility(EComponentMobility::Movable);
	MapSun->SetActorRotation(FRotator(-38, 30, 0));
	World->SpawnActor<ADroneWeather>()->Show(Shipped, *MapSun, false);
	TestTrue(TEXT("soleil de la carte gardé"), MapSun->GetActorRotation().Equals(FRotator(-38, 30, 0), 1e-3));
	Sim->StopFlight();
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	TestTrue(TEXT("sans vent, elle pend"), DroneSim::WindTurn(FVector(6, 0, 0), 82).Vector().Z < -0.98);
	TestEqual(TEXT("5 % de contraste à la distance de visibilité"), FMath::Pow(2.0, -DroneSim::FogDensity(1500) / 1000 * 150000), 0.05, 1e-9);
	DsWeather Calm = {};
	TestEqual(TEXT("calme"), DroneSim::WindText(Calm, false), FString(TEXT("Aucun vent")));
	for (const double Gust : { 0.0, 9.0 })
	{
		DsWeather Indoors = {};
		Indoors.gust_mps = Gust;
		Indoors.closed = 1;
		TestTrue(TEXT("maison fermée : ni vent, ni dehors"), DroneSim::WindText(Indoors, false).IsEmpty());
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimGameTextTest, "DroneSim.PhrasesDuVol",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le moteur donne la raison, l'écran la dit dans la langue du joueur. */
bool FDroneSimGameTextTest::RunTest(const FString&)
{
	DsEvent Event = {};
	Event.kind = DS_EVENT_GAME;
	for (const uint64 Reason : { DS_GAME_UPRIGHT, DS_GAME_NO_ROOM, DS_GAME_ON_BACK })
	{
		Event.object = Reason;
		const FString Fr = DroneSim::GameText(Event, false), En = DroneSim::GameText(Event, true);
		TestTrue(TEXT("deux langues"), Fr.Contains(TEXT("endroit")) && En.Contains(TEXT("upright")));
	}
	// Pas la place : revenu au départ en épreuve, resté où il est en vol libre.
	Event.object = DS_GAME_NO_ROOM;
	const FString Stays = DroneSim::GameText(Event, false);
	Event.data[0] = 1;
	const FString Home = DroneSim::GameText(Event, false);
	TestTrue(TEXT("deux cas, deux phrases"), Home.EndsWith(TEXT("retour au départ")) && Stays != Home && Stays.Contains(TEXT("Réapparaître")));
	Event.object = DS_GAME_UPRIGHT;
	Event.data[0] = 2;
	TestTrue(TEXT("secondes ajoutées"), DroneSim::GameText(Event, true).EndsWith(TEXT("+2 s")));
	Event.object = DS_GAME_LAP;
	TestTrue(TEXT("un tour ne dit rien ici"), DroneSim::GameText(Event, true).IsEmpty());
	return true;
}

/** Vrai s'il y a une dalle ou un toit juste au-dessus. Calcul à part, triangle par triangle, pour ne pas se fier à la carte des toits. */
static bool IsUnderSlab(const DsMap& Map, const FVector& Point, bool bSoil = false)
{
	constexpr uint32 Ground = 0, Wood = 16;
	for (uint32 i = 0; i < Map.instance_count; ++i)
	{
		const DsInstance& One = Map.instances[i];
		const DsMesh& Mesh = Map.meshes[One.mesh];
		const FTransform Place(DroneSim::ToUnreal(One.rotation_wxyz), DroneSim::ToUnreal(One.position_m), FVector(One.scale));
		for (uint32 t = 0; t < Mesh.triangle_count && (Mesh.material == Ground) == bSoil && Mesh.material != Wood; ++t)
		{
			FVector P[3], Hit, Normal;
			for (int32 k = 0; k < 3; ++k)
			{
				const float* V = Mesh.vertices + 3 * Mesh.triangles[3 * t + k];
				P[k] = Place.TransformPosition(DroneSim::ToUnreal({ V[0], V[1], V[2] }));
			}
			// Plus de 2 m², à plat : une barre ou un tuyau n'abrite pas.
			const FVector Twice = (P[1] - P[0]) ^ (P[2] - P[0]);
			if (FMath::Abs(Twice.Z) > 40000 && FMath::Abs(Twice.Z) > 0.9 * Twice.Size() && FMath::SegmentTriangleIntersection(Point, Point + FVector(0, 0, 10000), P[0], P[1], P[2], Hit, Normal))
			{
				return true;
			}
		}
	}
	return false;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimFallTest, "DroneSim.Pluie",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** La pluie tombe du bon côté, jamais sous une dalle, et rien ne peut toucher le drone. */
bool FDroneSimFallTest::RunTest(const FString&)
{
	DsWeather Rain = {}, Snow = {}, Dry = {};
	Rain.precipitation = DS_PRECIPITATION_RAIN;
	Rain.precipitation_mm_h = 20;
	Snow.precipitation = DS_PRECIPITATION_SNOW;
	Snow.precipitation_mm_h = 1;
	TestEqual(TEXT("dit au pilote"), DroneSim::FallText(Rain, false), FString(TEXT("Pluie supposée : 20 mm/h. La pluie ne change pas le vol")));
	TestEqual(TEXT("et en anglais"), DroneSim::FallText(Snow, true), FString(TEXT("Snow (assumed): 1 mm/h. Snow does not change the flight")));
	TestTrue(TEXT("rien par temps sec"), DroneSim::FallText(Dry, false).IsEmpty());
	FDroneFallField Drops, Flakes;
	Drops.Start(Rain);
	Flakes.Start(Snow);
	TestTrue(TEXT("budget"), Drops.Num() == 1000 && Flakes.Num() <= 1000);
	TestEqual(TEXT("goutte de 2 mm, en m/s"), -Drops.GetFall().Z, 6.55, 0.05);
	TArray<FTransform> Drawn;
	// Drone à 20 m/s vers l'est, sans vent : la pluie vient de face, 18° au-dessus de l'horizon.
	const FVector Eye(300, 200, 5000), Seen(-2000, 0, -655);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Drawn);
	int32 Shown = 0, Wrong = 0;
	for (const FTransform& One : Drawn)
	{
		if (One.GetScale3D().X > 0)
		{
			++Shown;
			Wrong += One.GetUnitAxis(EAxis::X).Dot(Seen.GetSafeNormal()) < FMath::Cos(FMath::DegreesToRadians(5.0));
		}
	}
	TestTrue(FString::Printf(TEXT("%d traits, %d de travers"), Shown, Wrong), Shown > 750 && Wrong == 0);
	// Le vent de la physique emporte les gouttes : 3 m/s vers le nord, donc vers -Y, pendant 0,1 s.
	TArray<FTransform> Later;
	Drops.Move(FVector(0, 3, 0), 0.1);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Later);
	int32 Followed = 0;
	for (int32 i = 0; i < Drawn.Num(); ++i)
	{
		Followed += (Later[i].GetLocation() - Drawn[i].GetLocation()).Equals(FVector(0, -30, -65.5), 1);
	}
	TestTrue(FString::Printf(TEXT("%d gouttes suivies"), Followed), Followed > 750);
	// Pause : le temps du vol ne passe plus, l'image non plus.
	Drops.Move(FVector(0, 3, 0), 0);
	Drops.Draw(Eye, FVector::ForwardVector, Seen, 0.0018, FDroneRoofs(), Drawn);
	TestTrue(TEXT("arrêtée en pause"), Drawn[7].Equals(Later[7]));

	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("bando"), Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog());
	FDroneRoofs Roofs;
	if (TestTrue(TEXT("bando et ses toits"), Map->GetView() && Roofs.Read(*Map)))
	{
		const FBox& Box = Map->GetSceneryBox();
		FRandomStream Random(7);
		int32 Under = 0, Missed = 0, Open = 0, Rained = 0;
		for (int32 i = 0; i < 20000 && Under < 100; ++i)
		{
			const FVector Point(Random.FRandRange(Box.Min.X, Box.Max.X), Random.FRandRange(Box.Min.Y, Box.Max.Y), Random.FRandRange(Box.Min.Z, Box.Max.Z));
			if (!IsUnderSlab(Map->GetView()->map, Point))
			{
				// Le sol du bando est vers 9 m d'altitude : un point sous terre ne dit rien.
				Open += !IsUnderSlab(Map->GetView()->map, Point, true) && !Roofs.Covers(Point);
				continue;
			}
			++Under;
			Missed += !Roofs.Covers(Point);
			if (Under % 20 == 0)
			{
				// Ce qui est vraiment dessiné autour d'une caméra à l'abri.
				Drops.Draw(Point, FVector::ForwardVector, FVector(0, 0, -655), 0.0018, Roofs, Drawn);
				for (int32 k = 0; k < Drawn.Num(); k += 10)
				{
					Rained += Drawn[k].GetScale3D().X > 0 && IsUnderSlab(Map->GetView()->map, Drawn[k].GetLocation());
				}
			}
		}
		TestTrue(FString::Printf(TEXT("sous une dalle : %d points, %d mouillés, %d gouttes dessinées"), Under, Missed, Rained), Under == 100 && Missed == 0 && Rained == 0);
		TestTrue(FString::Printf(TEXT("à découvert : %d points"), Open), Open > 100);
		const FVector Outside = Box.Max + FVector(1000, 1000, -Box.Max.Z);
		TestFalse(TEXT("il pleut hors du décor"), Roofs.Covers(Outside));
	}
	auto CountWet = [Map]
	{
		TArray<UMeshComponent*> All;
		Map->GetComponents(All);
		return All.FilterByPredicate([](const UMeshComponent* One)
		{
			float Now = 0;
			const UMaterialInterface* Skin = One->GetMaterial(0);
			return Skin && Skin->GetScalarParameterValue(FMaterialParameterInfo(TEXT("Mouille")), Now) && Now == 1;
		}).Num();
	};
	TestEqual(TEXT("sec avant la pluie"), CountWet(), 0);
	auto* Actor = World->SpawnActor<ADroneFall>();
	Actor->Show(Rain, 1);
	TArray<UPrimitiveComponent*> Parts;
	Actor->GetComponents(Parts);
	for (const UPrimitiveComponent* Part : Parts)
	{
		TestTrue(TEXT("ni choc, ni ombre"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Part->CastShadow);
	}
	const int32 Wetted = Map->WetGround(Roofs);
	FLinearColor Place;
	const UTexture2D* Heights = Roofs.Draw(Place);
	TestTrue(TEXT("toits donnés au sol"), Heights && Heights->GetSizeX() == Place.B && Heights->GetSizeY() == Place.A && Place.B > 10);
	TestEqual(TEXT("le sol seul est mouillé"), CountWet(), Wetted);
	const TCHAR* Soil = TEXT("/Game/Decor/MI_Sol");
	float Unused = 0;
	const UMaterialInterface* Skin = FPackageName::DoesPackageExist(Soil) ? LoadObject<UMaterialInterface>(nullptr, Soil) : nullptr;
	TestEqual(TEXT("mouillé, sauf avec un ancien décor"), Wetted > 0, Skin && Skin->GetScalarParameterValue(FMaterialParameterInfo(TEXT("Mouille")), Unused));
	auto* Hidden = World->SpawnActor<ADroneFall>();
	Hidden->Show(Rain, 1, 0);
	TArray<UPrimitiveComponent*> None;
	Hidden->GetComponents(None);
	TestEqual(TEXT("masquée par le pilote"), None.Num(), 0);
	TestEqual(TEXT("traits, si le décor est installé"), Parts.Num(), FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Pluie")) ? 1 : 0);
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimNightTest, "DroneSim.Nuit",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Les portiques s'allument sans changer de forme ni de place, avec huit lampes au plus, sans ombre ni choc. */
bool FDroneSimNightTest::RunTest(const FString&)
{
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	auto* Map = World->SpawnActor<ADroneGeneratedMap>();
	Map->Load(TEXT("anneau-10"), Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog());
	const FBox Before = Map->GetSceneryBox();
	auto* Night = World->SpawnActor<ADroneNight>();
	Night->Show();
	TArray<UPointLightComponent*> Lamps;
	Night->GetComponents(Lamps);
	TestEqual(TEXT("dix portiques, huit lampes"), Lamps.Num(), ADroneNight::MaxLamps);
	for (const UPointLightComponent* Lamp : Lamps)
	{
		TestFalse(TEXT("sans ombre"), Lamp->CastShadows != 0);
	}
	TArray<UInstancedStaticMeshComponent*> Shapes;
	Map->GetComponents(Shapes);
	int32 Lit = 0, Dark = 0;
	for (const UInstancedStaticMeshComponent* Shape : Shapes)
	{
		TestTrue(TEXT("sans collision"), Shape->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
		const UMaterialInterface* Now = Shape->GetMaterial(0);
		(Now && Now->GetName() == TEXT("M_Portique") ? Lit : Dark) += 1;
	}
	TestTrue(FString::Printf(TEXT("%d formes allumées, %d non"), Lit, Dark), (Lit > 0) == FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Portique")) && Dark > 0);
	TestTrue(TEXT("même décor"), Map->GetSceneryBox() == Before);
	TestTrue(TEXT("rien de solide"), !Night->ActorHasTag(DroneSim::CollisionTag) && !Night->ActorHasTag(DroneSim::CableTag));
	// En manga, une matière lumineuse sort noire : les bandes du départ sont peintes.
	for (const bool bManga : { false, true })
	{
		Map->bManga = bManga;
		auto* Other = World->SpawnActor<ADroneNight>();
		Other->Show();
		Other->LightStart(FVector::ZeroVector, 0);
		TArray<UStaticMeshComponent*> Strips;
		Other->GetComponents(Strips);
		TestEqual(TEXT("deux bandes au départ"), Strips.Num(), 2);
		for (const UStaticMeshComponent* Strip : Strips)
		{
			const bool bGlows = Strip->GetMaterial(0)->GetName() == TEXT("M_Portique");
			TestEqual(bManga ? TEXT("bande en manga") : TEXT("bande lumineuse"), bGlows, !bManga && FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Portique")));
		}
	}
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLampsTest, "DroneSim.Lampes",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Beaucoup de lampes, huit lumières : elles suivent le drone sans saut, et une carte de jour ou une petite maison ne change pas. */
bool FDroneSimLampsTest::RunTest(const FString&)
{
	// Deux rangées, une lampe tous les 5 m, suivies à 40 m/s ; images régulières, puis lentes.
	TArray<FVector> Spots;
	for (int32 i = 0; i < 64; ++i)
	{
		Spots.Add(FVector(500 * (i / 2), i % 2 ? 400 : -400, 300));
	}
	for (const float Seconds : { 1 / 60.f, 1 / 15.f })
	{
		FDroneLampShare Share;
		Share.Slots.SetNum(FDroneLampShare::MaxLit);
		TArray<float> Before, Now;
		FVector Here(0, 0, 200);
		float Jump = 0;
		int32 Twice = 0, Reached = 0;
		auto Show = [&]
		{
			Share.Move(Spots, Here, Seconds);
			Now.Init(0, Spots.Num());
			for (const FDroneLampShare::FSlot& Slot : Share.Slots)
			{
				if (Slot.Spot != INDEX_NONE)
				{
					Twice += Now[Slot.Spot] > 0;
					Now[Slot.Spot] = Slot.Strength;
				}
			}
		};
		Show();
		TestEqual(TEXT("allumées dès la première image"), Now.FilterByPredicate([](float S) { return S == 1; }).Num(), 8);
		while (Here.X < Spots.Last().X)
		{
			Before = Now;
			Here.X += 4000 * Seconds;
			Show();
			for (int32 i = 0; i < Spots.Num(); ++i)
			{
				Jump = FMath::Max(Jump, FMath::Abs(Now[i] - Before[i]));
			}
			Reached = FMath::Max(Reached, Now.FindLastByPredicate([](float S) { return S == 1; }));
		}
		TestTrue(FString::Printf(TEXT("aucun saut : %.3f par image de %.0f ms"), Jump, 1000 * Seconds), Jump <= Seconds / FDroneLampShare::FadeSeconds + 1e-4);
		TestEqual(TEXT("jamais deux lumières au même endroit"), Twice, 0);
		TestTrue(TEXT("les lampes suivent"), Reached > 50);
		for (int32 i = 0; i < 60; ++i)
		{
			Show();
		}
		for (int32 i = 0; i < Spots.Num(); ++i)
		{
			TestEqual(FString::Printf(TEXT("à l'arrêt, lampe %d"), i), Now[i], i >= 56 ? 1.f : 0.f);
		}
	}

	// À égale distance de deux lampes, un drone qui tremble ne les fait pas clignoter.
	FDroneLampShare Alone;
	Alone.Slots.SetNum(1);
	for (int32 i = 0; i < 100; ++i)
	{
		Alone.Move({ FVector(-300, 0, 0), FVector(300, 0, 0) }, FVector(i % 2 ? 10 : -10, 0, 0), 1 / 60.f);
		TestTrue(TEXT("sans clignoter"), Alone.Slots[0].Spot == 0 && Alone.Slots[0].Strength == 1);
	}

	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	struct FCase
	{
		const TCHAR* Map;
		int32 Lamps, Lights;
		bool bIndoors, bMoves;
	};
	// Dans une maison, deux lumières par lampe : franche et douce.
	const FCase Cases[] = { { TEXT("piece"), 2, 4, true, false }, { TEXT("maps/tests/grande-maison.dsmap"), 31, 16, true, true }, { TEXT("maps/tests/lampes.dsmap"), 64, 0, false, false } };
	for (const FCase& One : Cases)
	{
		const FString Name = One.Map;
		auto* Map = World->SpawnActor<ADroneGeneratedMap>();
		Map->Load(Name.Contains(TEXT("/")) ? FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / Name) : Name, Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog());
		TArray<UPointLightComponent*> Lights;
		Map->GetComponents(Lights);
		TestEqual(Name + TEXT(" : lampes"), Map->GetLamps().Num(), One.Lamps);
		TestEqual(Name + TEXT(" : lumières de jour"), Lights.Num(), One.Lights);
		TestEqual(Name + TEXT(" : maison"), Map->IsIndoors(), One.bIndoors);
		TestEqual(Name + TEXT(" : lumières qui suivent"), Map->IsActorTickEnabled(), One.bMoves);
		for (const UPointLightComponent* Light : Lights)
		{
			TestEqual(Name + TEXT(" : ombre, pour deux lampes au plus"), Light->CastShadows != 0, One.Lamps <= 2 && Light->bUseInverseSquaredFalloff);
		}
		TInlineComponentArray<UInstancedStaticMeshComponent*> Shapes(Map);
		for (const UInstancedStaticMeshComponent* Shape : Shapes)
		{
			if (Shape->GetName() != TEXT("Chassis"))
			{
				continue;
			}
			TestEqual(Name + TEXT(" : cinq barres par fenêtre"), Shape->GetInstanceCount(), Name.Contains(TEXT("grande")) ? 30 : 0);
			for (int32 i = 0; i < Shape->GetInstanceCount(); ++i)
			{
				FTransform Bar;
				Shape->GetInstanceTransform(i, Bar, true);
				const FBox Box = FBox(FVector(-50), FVector(50)).TransformBy(Bar);
				// Le milieu de chaque face : les coins, eux, touchent toujours le mur.
				for (int32 k = 0; k < 6; ++k)
				{
					FVector Way = FVector::ZeroVector;
					Way[k / 2] = k % 2 ? 1 : -1;
					const double Out = Map->DistanceToSurface(Box.GetCenter() + Way * Box.GetExtent());
					TestTrue(FString::Printf(TEXT("châssis à %.1f cm d'un obstacle, 5 au plus"), Out), Out <= 5);
				}
			}
		}
		for (const UPointLightComponent* Light : Lights)
		{
			const bool bSoft = !Light->bUseInverseSquaredFalloff;
			TestTrue(Name + TEXT(" : la lumière franche n'éclaire que vers le bas"), bSoft || (Light->IsA<USpotLightComponent>() && Light->GetForwardVector().Z < -0.99));
		}
		if (!One.bIndoors)
		{
			TestEqual(TEXT("surface d'une lampe de 1 m sur 30 cm"), Map->GetLamps()[0].Area, 0.3, 0.001);
			auto* Night = World->SpawnActor<ADroneNight>();
			Night->Show();
			Night->GetComponents(Lights);
			TestEqual(TEXT("la nuit, huit lumières"), Lights.Num(), 8);
			int32 Glowing = 0;
			TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
			for (const UInstancedStaticMeshComponent* Part : Parts)
			{
				const UMaterialInterface* Now = Part->GetMaterial(0);
				const UMaterialInstanceDynamic* Mine = Cast<UMaterialInstanceDynamic>(Now);
				Glowing += Mine && Mine->Parent && Mine->Parent->GetName() == TEXT("M_Portique") ? Part->GetInstanceCount() : 0;
			}
			TestEqual(TEXT("la nuit, toutes les lampes luisent"), Glowing, FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_Portique")) ? One.Lamps : 0);
		}
		Map->Destroy();
	}
	// En manga, une matière lumineuse sortirait noire : vitres, plafonniers et portiques de nuit sont peints.
	for (const TCHAR* Name : { TEXT("maps/tests/grande-maison.dsmap"), TEXT("maps/tests/lampes.dsmap") })
	{
		auto* Map = World->SpawnActor<ADroneGeneratedMap>();
		Map->bManga = true;
		Map->Load(FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / Name), nullptr);
		if (!Map->IsIndoors())
		{
			World->SpawnActor<ADroneNight>()->Show();
		}
		TInlineComponentArray<UInstancedStaticMeshComponent*> Parts(Map);
		TestTrue(TEXT("carte manga lue"), Parts.Num() > 0);
		for (const UInstancedStaticMeshComponent* Part : Parts)
		{
			const UMaterialInterface* Now = Part->GetMaterial(0);
			TestTrue(FString::Printf(TEXT("%s : %s peint en manga"), Name, *Part->GetName()), Now && Now->GetMaterial()->GetName() != TEXT("M_Portique"));
		}
		Map->Destroy();
	}
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimLookTest, "DroneSim.Ambiance",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Style, ambiance et sol lointain sont une image : rien de solide ni de brumeux ne s'ajoute, et la météo garde le dernier mot sur le ciel. */
bool FDroneSimLookTest::RunTest(const FString&)
{
	DsWeather Plain = {}, Sunny = {}, Cloudy = {}, Covered = {};
	Plain.visibility_m = Sunny.visibility_m = Cloudy.visibility_m = Covered.visibility_m = 20000;
	Sunny.has_sun = 1;
	Cloudy.has_cloud_cover = Covered.has_cloud_cover = 1;
	Cloudy.cloud_cover = 0.2;
	Covered.cloud_cover = 0.8;
	auto IdOf = [](const TCHAR* Id, const DsWeather* Weather) { return FString(DroneSim::ChooseLook(Id, Weather).Id); };
	TestEqual(TEXT("inconnue : clair"), IdOf(TEXT("aurore"), nullptr), FString());
	const bool bInstalled = FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_CielSoir"));
	for (const TCHAR* Id : { TEXT("overcast"), TEXT("evening") })
	{
		TestEqual(TEXT("choisie, ou clair sans décor installé"), IdOf(Id, &Plain), FString(bInstalled ? Id : TEXT("")));
		TestTrue(TEXT("la météo impose tout le ciel"), IdOf(Id, &Sunny).IsEmpty() && IdOf(Id, &Cloudy).IsEmpty());
		TestEqual(TEXT("nuages : ciel couvert"), IdOf(Id, &Covered), FString(bInstalled ? TEXT("overcast") : TEXT("")));
	}
	TestEqual(TEXT("nuit"), IdOf(TEXT("night"), &Plain), FString(FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_CielNuit")) ? TEXT("night") : TEXT("")));
	// En EV, une borne négative donnait une image toute blanche.
	const FDroneLook& Night = DroneSim::ChooseLook(TEXT("night"), &Plain);
	TestTrue(TEXT("exposition de nuit en luminance"), !Night.Dome || (Night.Darkest > 0 && Night.Darkest < Night.Brightest));
	UGameInstance* Game = NewObject<UGameInstance>(GEngine);
	Game->InitializeStandalone();
	UWorld* World = Game->GetWorld();
	const DsCatalog* Catalog = Game->GetSubsystem<UDroneSimSubsystem>()->GetCatalog();
	auto* Before = World->SpawnActor<ADroneGeneratedMap>();
	Before->Load(TEXT("bando"), Catalog);
	auto* After = World->SpawnActor<ADroneGeneratedMap>();
	After->bManga = true;
	After->Load(TEXT("bando"), Catalog);
	TestTrue(TEXT("sol prolongé hors des forêts"), After->WantsHorizon());
	After->AddHorizon();
	auto* Sun = World->SpawnActor<ADirectionalLight>();
	Sun->SetMobility(EComponentMobility::Movable);
	DroneSim::ShowLook(DroneSim::ChooseLook(TEXT("evening"), nullptr), *Sun, *World->SpawnActor<ASkyLight>());
	DroneSim::ShowInk(*World, DroneSim::ChooseLook(FString(), nullptr));
	TestTrue(TEXT("aucune brume ajoutée"), !TActorIterator<AExponentialHeightFog>(World));
	TestNull(TEXT("rien de solide ajouté"), DroneSim::FindAddedSolid(*World));
	const FVector Middle = Before->GetSceneryBox().GetCenter(), Half = Before->GetSceneryBox().GetExtent();
	TestTrue(TEXT("même boîte du décor"), Before->GetSceneryBox() == After->GetSceneryBox());
	for (int32 i = 0; i < 20; ++i)
	{
		// Dedans, puis loin dehors, au-dessus du sol prolongé.
		const FVector Point = Middle + (i < 15 ? 1.0 : 5.0) * Half * FVector(FMath::Cos(1.7 * i), FMath::Sin(2.3 * i), FMath::Cos(3.1 * i));
		TestEqual(TEXT("même distance aux obstacles"), After->DistanceToSurface(Point), Before->DistanceToSurface(Point));
	}
	TArray<UPrimitiveComponent*> Parts;
	After->GetComponents(Parts);
	int32 Added = 0;
	// Bando : 140 m sur 100, et les 50 m de sol que le générateur pose autour (MARGIN_M). Le nord est vers -Y.
	const FBox Soil(FVector(-5000, -15000, 0), FVector(19000, 5000, 0));
	for (const UPrimitiveComponent* Part : Parts)
	{
		TestTrue(TEXT("sans collision"), Part->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
		if (Part->GetName() == TEXT("Raccord") || Part->GetName() == TEXT("Lointain"))
		{
			++Added;
			const FBox Box = Part->Bounds.GetBox();
			const double Out = Part->GetName() == TEXT("Raccord") ? 20000 : 4000000;
			TestTrue(FString::Printf(TEXT("%s dépasse de %.0f m : %s"), *Part->GetName(), Out / 100, *Box.ToString()), FMath::IsNearlyEqual(Box.Min.X, Soil.Min.X - Out, 200) && FMath::IsNearlyEqual(Box.Max.X, Soil.Max.X + Out, 200) && FMath::IsNearlyEqual(Box.Min.Y, Soil.Min.Y - Out, 200) && FMath::IsNearlyEqual(Box.Max.Y, Soil.Max.Y + Out, 200));
		}
	}
	TestEqual(TEXT("raccord et lointain"), Added, FPackageName::DoesPackageExist(TEXT("/Game/Decor/M_SolLoin")) ? 2 : 0);
	Game->Shutdown();
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimGhostTest, "DroneSim.Fantome",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Le fantôme a la taille du drone, son nez devant, et rien ne peut le toucher. */
bool FDroneSimGhostTest::RunTest(const FString&)
{
	const TArray<FVector> Ends = DroneSim::GhostLines(35);
	double Far = 0;
	FBox Box(ForceInit);
	for (const FVector& End : Ends)
	{
		Far = FMath::Max(Far, End.Size());
		Box += End;
	}
	TestTrue(TEXT("des traits entiers"), Ends.Num() > 0 && Ends.Num() % 2 == 0);
	TestEqual(TEXT("taille du drone"), 2 * Far, 35.0, 0.5);
	TestTrue(TEXT("nez à l'avant"), Box.Max.X > -Box.Min.X + 1 && FMath::IsNearlyEqual(Box.Max.Y, -Box.Min.Y, 1e-6));
	TestEqual(TEXT("de près, un trait fin"), DroneSim::GhostLineWidth(100, 0.0018), 0.8, 1e-9);
	TestEqual(TEXT("de loin, toujours visible"), DroneSim::GhostLineWidth(6000, 0.0018) / (6000 * 0.0018), DroneSim::GhostPixels, 1e-9);
	const ADroneGhost* Ghost = GetDefault<ADroneGhost>();
	const UPrimitiveComponent* Lines = Cast<UPrimitiveComponent>(Ghost->GetRootComponent());
	TestTrue(TEXT("ni choc, ni ombre"), Lines && Lines->GetCollisionEnabled() == ECollisionEnabled::NoCollision && !Lines->CastShadow);
	TestEqual(TEXT("aucun son"), Ghost->GetComponents().Num(), 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimRaceTest, "DroneSim.Chrono",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Temps écrits sans arrondi flatteur, et cadre posé sur le portique, du bon côté. */
bool FDroneSimRaceTest::RunTest(const FString&)
{
	TestEqual(TEXT("millième, jamais arrondi vers le haut"), DroneSim::LapText(24318999999), FString(TEXT("24.318")));
	TestEqual(TEXT("minutes"), DroneSim::LapText(64005000000), FString(TEXT("1:04.005")));
	TestEqual(TEXT("retard"), DroneSim::DeltaText(213000000), FString(TEXT("+0.213")));
	TestEqual(TEXT("avance"), DroneSim::DeltaText(-61002000000), FString(TEXT("-1:01.002")));
	// Vers le nord : en haut à gauche, vu de l'arrière, c'est l'ouest.
	DsGate Gate = {};
	Gate.center_m[0] = 10;
	Gate.center_m[2] = 2;
	Gate.azimuth_deg = 90;
	Gate.width_m = 2;
	Gate.height_m = 1;
	const TStaticArray<FVector, 4> Corners = DroneSim::GateCorners(Gate);
	TestTrue(TEXT("haut gauche"), Corners[0].Equals(FVector(900, 0, 250), 1e-6));
	TestTrue(TEXT("bas droite"), Corners[2].Equals(FVector(1100, 0, 150), 1e-6));
	const FVector South(1000, 300, 200), North(1000, -300, 200);
	TestTrue(TEXT("au sud, on arrive"), !DroneSim::IsBehindGate(Gate, true, South) && DroneSim::IsBehindGate(Gate, false, South));
	TestTrue(TEXT("au nord, il faut faire le tour"), DroneSim::IsBehindGate(Gate, true, North) && !DroneSim::IsBehindGate(Gate, false, North));
	Gate.tilt_deg = 90;
	TestTrue(TEXT("couché : à plat"), DroneSim::GateCorners(Gate)[0].Equals(FVector(900, 50, 200), 1e-6));
	return true;
}
#endif
