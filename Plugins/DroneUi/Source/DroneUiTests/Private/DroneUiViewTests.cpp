// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Algo/AnyOf.h"
#include "AssetCompilingManager.h"
#include "Async/TaskGraphInterfaces.h"
#include "DroneSimStage.h"
#include "DroneSimWorkshop.h"
#include "DroneUiStyle.h"
#include "DroneUiTestTools.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Fonts/FontMeasure.h"
#include "GenericPlatform/GenericPlatformInputDeviceMapper.h"
#include "Framework/Application/SlateApplication.h"
#include "HAL/FileManager.h"
#include "ImageUtils.h"
#include "Input/HittestGrid.h"
#include "Layout/ArrangedChildren.h"
#include "Misc/CommandLine.h"
#include "Misc/Paths.h"
#include "Rendering/DrawElements.h"
#include "RHICommandList.h"
#include "RenderingThread.h"
#include "SDroneUi.h"
#include "TextureResource.h"
#include "Widgets/SVirtualWindow.h"
#include "Widgets/Text/STextBlock.h"

#if WITH_DEV_AUTOMATION_TESTS
DRONEUI_TEST(FDroneUiStyleTest, "DroneUi.Style")

bool FDroneUiStyleTest::RunTest(const FString&)
{
	TestTrue(TEXT("nuit par défaut"), FDroneUiPrefs().bNight);
	TestEqual(TEXT("noir sur blanc"), DroneUiStyle::Contrast(FColor::Black, FColor::White), 21.0, 0.01);
	TestTrue(TEXT("le magenta de l'OSD se perd sur l'herbe"), DroneUiStyle::Contrast(FColor::FromHex(TEXT("ff3dac")), FColor::FromHex(TEXT("a9a25a"))) < 3);
	for (int32 i = 0; i < 4; ++i)
	{
		const bool bNight = i % 2 == 1, bDistinct = i >= 2;
		for (const DroneUiStyle::FPair& Pair : DroneUiStyle::Pairs(DroneUiStyle::Theme(bNight, bDistinct)))
		{
			const double Contrast = DroneUiStyle::Contrast(Pair.Front, Pair.Behind);
			UE_LOG(LogTemp, Display, TEXT("DRONEUI_CONTRASTE %s %s %.1f (%.1f)"), bNight ? TEXT("nuit") : TEXT("jour"), Pair.Name, Contrast, Pair.Minimum);
			TestTrue(FString::Printf(TEXT("%s, %s : %.2f"), bNight ? TEXT("nuit") : TEXT("jour"), Pair.Name, Contrast), Contrast >= Pair.Minimum);
		}
	}
	const TSharedRef<FSlateFontMeasure> Measure = FSlateApplication::Get().GetRenderer()->GetFontMeasureService();
	for (const bool bBold : { false, true })
	{
		const FSlateFontInfo Font = DroneUiStyle::Font(40, bBold);
		TestEqual(TEXT("chiffres à largeur fixe"), Measure->Measure(TEXT("1111"), Font).X, Measure->Measure(TEXT("8888"), Font).X);
		// 1300 unités sur 2000 par chiffre, dans B612 : une autre police donnerait une autre largeur.
		TestEqual(TEXT("police B612"), (double)Measure->Measure(TEXT("8888888888"), Font).X, 260.0, 5.0);
	}
	return true;
}

/** Un état de chaque sorte d'écran. */
struct FDroneUiCase
{
	FString Name;
	TArray<EDroneUiAction> Path;
	EDroneUiDevice Device = EDroneUiDevice::Radio;
	bool bTooHeavy = false;
	EDroneUiInput Input = EDroneUiInput::Radio;
	void (*Setup)(FDroneUiFakeBackend&) = nullptr;
	/** Carte enregistrée au vol précédent. */
	FString SavedMap;
	bool bNight = true;
	/** Dernier refus de Betaflight. */
	int32 Problem = 0;
	/** Changé une fois les gestes faits. */
	void (*After)(FDroneUiFakeBackend&) = nullptr;
	/** Angle de caméra des réglages ; -1 : celui du drone. */
	int32 Tilt = -1;
};

static TArray<FDroneUiCase> Cases()
{
	using enum EDroneUiAction;
	TArray<FDroneUiCase> Out;
	TArray<EDroneUiAction> Path;
	for (int32 i = 0; i < 7; ++i)
	{
		Out.Add({ FString::Printf(TEXT("accueil-%d"), i), Path, i % 2 ? EDroneUiDevice::None : EDroneUiDevice::Radio });
		Path.Add(Down);
	}
	Out.Add({ TEXT("accueil-absent"), { Down, Down, Accept }, EDroneUiDevice::Gamepad, false, EDroneUiInput::Gamepad });
	Path = { Accept };
	for (int32 i = 0; i < DroneUiHangarRows; ++i)
	{
		Out.Add({ FString::Printf(TEXT("drone-%d"), i), Path, EDroneUiDevice::Radio, false, (EDroneUiInput)(i % 4) });
		Path.Add(Down);
	}
	Out.Add({ TEXT("drone-jamais"), { Accept, Down, Down, Down }, EDroneUiDevice::None, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F) { F.FakePrepared = EDroneUiPrepared::Never; F.FakeDrones[0].Width = 0.08; } });
	Out.Add({ TEXT("drone-abime"), { Accept, Down, Down, Down }, EDroneUiDevice::Radio, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F) { F.FakePrepared = EDroneUiPrepared::Damaged; } });
	Out.Add({ TEXT("drone-controler"), { Accept, Down, Down, Down }, EDroneUiDevice::Radio, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F) { F.FakePrepared = EDroneUiPrepared::ToCheck; } });
	Out.Add({ TEXT("drone-change"), { Accept, Down, Down, Down }, EDroneUiDevice::Radio, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F) { F.FakePrepared = EDroneUiPrepared::Changed; F.bCalibrated = false; F.FakeDrones[0].Name = TEXT("Drone de référence 5 pouces 6S"); } });
	Out.Add({ TEXT("drone-tien"), { Accept, Down, Down }, EDroneUiDevice::AtFlight, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F) { F.FakeDrones[0].Id = TEXT("local/generic-5in-2"); F.FakeDrones[0].Name = TEXT("5 pouces générique 2"); F.FakeDrones[0].Width = 1.2;
			F.KeepWorkshop(true);
			F.FakeWorkshop.Drones[0].Id = F.FakeDrones[0].Id;
			F.KeepWorkshop(false); } });
	Out.Add({ TEXT("drone-sans-appareil"), { Accept, Down, Accept }, EDroneUiDevice::None });
	Out.Add({ TEXT("drone-refuse"), { Accept, Down, Accept }, EDroneUiDevice::Radio, false, EDroneUiInput::Radio, [](FDroneUiFakeBackend& F)
		{
			F.FakeDrones[0].State = EDroneUiContent::Refused;
			F.FakeDrones[0].Problem = FString::ChrN(20, TEXT('m')) + TEXT(" ") + FString::ChrN(20, TEXT('m')) + TEXT(" fiche.toml illisible, et la suite du message prend toute la longueur permise à une raison du simulateur");
		} });
	Path = { Accept, Down, Accept };
	for (int32 i = 0; i < 8; ++i)
	{
		Out.Add({ FString::Printf(TEXT("vol-%d"), i), Path, EDroneUiDevice::Radio, false, (EDroneUiInput)(i % 4) });
		TArray<EDroneUiAction> Changed = Path;
		Changed.Append({ Accept, Down });
		Out.Add({ FString::Printf(TEXT("vol-%d-change"), i), Changed, EDroneUiDevice::Radio, false, (EDroneUiInput)(i % 4) });
		Path.Add(Down);
	}
	// Un défaut venu après « Ton drone », qui aurait arrêté le pilote avant.
	Out.Add({ TEXT("vol-sans-appareil"), { Accept, Down, Accept } });
	Out.Last().After = [](FDroneUiFakeBackend& F) { F.FakeDevice = EDroneUiDevice::None; };
	Out.Add({ TEXT("vol-trop-lourd"), { Accept, Down, Accept }, EDroneUiDevice::Radio, true });
	Out.Add({ TEXT("vol-chargement"), { Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down, Accept } });
	const auto Radio = EDroneUiInput::Radio;
	Out.Add({ TEXT("accueil-non-etalonne"), {}, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.bCalibrated = false; } });
	Out.Add({ TEXT("vol-non-etalonne"), { Accept, Down, Accept } });
	Out.Last().After = [](FDroneUiFakeBackend& F) { F.bCalibrated = false; };
	Out.Add({ TEXT("accueil-betaflight"), {}, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeBetaflight = EDroneUiBetaflight::Stopped; } });
	Out.Add({ TEXT("vol-betaflight"), { Accept, Down, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeBetaflight = EDroneUiBetaflight::Stopped; } });
	Out.Add({ TEXT("accueil-reglage"), {}, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeBetaflight = EDroneUiBetaflight::BadSetting; } });
	Out.Add({ TEXT("vol-reglage"), { Accept, Down, Accept } });
	Out.Last().After = [](FDroneUiFakeBackend& F) { F.FakeBetaflight = EDroneUiBetaflight::BadSetting; };
	Out.Add({ TEXT("vol-sans-portique"), { Accept, Down, Accept, Down, Down, Down, Down }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeMaps[0].Gates.Reset(); } });
	Out.Add({ TEXT("vol-ancien-record"), { Accept, Down, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeBest.Reset(); F.bFakeOtherMap = true; } });
	Out.Add({ TEXT("vol-vent"), { Accept, Down, Accept, Down, Down, Down, Right }, EDroneUiDevice::Radio });
	const auto Worlds = [](FDroneUiFakeBackend& F) { DroneUiAddWorlds(F); };
	Out.Add({ TEXT("vol-mars"), { Accept, Down, Accept, Right }, EDroneUiDevice::Radio, false, EDroneUiInput::Keyboard, Worlds });
	Out.Add({ TEXT("vol-mars-vent"), { Accept, Right, Down, Accept, Down, Down, Down, Right }, EDroneUiDevice::Radio, false, EDroneUiInput::Keyboard, Worlds });
	Out.Add({ TEXT("vol-lune"), { Accept, Down, Accept, Right, Right }, EDroneUiDevice::Radio, false, EDroneUiInput::Keyboard, Worlds });
	Out.Add({ TEXT("accueil-mars"), { Accept, Down, Accept, Right, Back, Back }, EDroneUiDevice::Radio, false, EDroneUiInput::Keyboard, Worlds });
	Out.Add({ TEXT("vol-vent-calcul"), { Accept, Down, Accept, Down, Down, Down, Right }, EDroneUiDevice::Radio, false, EDroneUiInput::Keyboard, [](FDroneUiFakeBackend& F) { F.FakeWalls = FDroneUiVerdict::EWalls::Reading; } });
	Out.Add({ TEXT("vol-sans-carte"), { Accept, Down, Accept, Down }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.FakeMaps.Reset(); } });
	// Ce que montre le vrai catalogue, avec les mentions les plus longues.
	const auto Catalog = [](FDroneUiFakeBackend& F)
	{
		F.bTimeTrial = false;
		F.FakeDevice = EDroneUiDevice::AtFlight;
		F.FakeBetaflight = EDroneUiBetaflight::Installed;
		F.FakeEntries = { EDroneUiEntry::Fly, EDroneUiEntry::Settings, EDroneUiEntry::Problems, EDroneUiEntry::Quit };
		F.FakeMaps[0].bKnown = F.FakeMaps[0].bValidated = false;
		F.FakeMaps[0].Version = TEXT("1.0.0");
		F.FakeMaps[0].State = EDroneUiContent::Missing;
		F.FakeMaps[0].Problem = FString::ChrN(20, TEXT('m')) + TEXT(" ") + FString::ChrN(20, TEXT('m')) + TEXT(" data/maps/anneau/1.0.0.dsmap/decor.dscol manque, et la suite du message prend toute la longueur permise à une raison du simulateur");
		F.FakeDrones[0].Name = TEXT("Petit drone caréné de 65 mm et plus");
		F.FakeDrones[0].Mass = 0;
		F.FakeWeathers.RemoveAt(0);
		F.FakeWeathers[0].Visibility = 1500;
		F.FakeWeathers[0].Density = 1.314;
		F.FakeWeathers[0].Fall = FDroneUiWeather::EFall::Snow;
		F.FakeWeathers[0].FallRate = 20;
	};
	Out.Add({ TEXT("catalogue-accueil"), {}, EDroneUiDevice::AtFlight, false, EDroneUiInput::Keyboard, Catalog });
	Out.Add({ TEXT("catalogue-carte"), { Accept, Down, Accept, Down }, EDroneUiDevice::AtFlight, false, EDroneUiInput::Keyboard, Catalog });
	Out.Add({ TEXT("catalogue-drone"), { Accept }, EDroneUiDevice::AtFlight, false, EDroneUiInput::Keyboard, Catalog });
	Out.Add({ TEXT("catalogue-meteo"), { Accept, Down, Accept, Down, Down, Down }, EDroneUiDevice::AtFlight, false, EDroneUiInput::Keyboard, Catalog });
	Out.Add({ TEXT("catalogue-disparu"), { Accept, Down, Accept, Down }, EDroneUiDevice::AtFlight, false, EDroneUiInput::Keyboard, Catalog, TEXT("une.extension.au.nom.long/une-carte-au-nom-vraiment-long") });
	Out.Add({ TEXT("reglages"), { Down, Down, Down, Down, Accept } });
	Out.Add({ TEXT("reglages-change"), { Down, Down, Down, Down, Accept, Down, Accept } });
	Out.Add({ TEXT("pause"), { Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.bFlies = F.bAskPause = true; } });
	Out.Add({ TEXT("pause-prereglage"), { Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.bFlies = F.bAskPause = F.bSettingsKept = true; } });
	// Les plus longs états d'une leçon : deux appareils, puis tout ce qu'un conseil peut dire.
	const auto Tried = [](FDroneUiFakeBackend& F)
	{
		F.FakeLessons[0].Radio = { 1, 5, 12, false };
		F.FakeLessons[0].Gamepad = { 2, 5, 9, false };
		F.FakeLessons[0].Note = TEXT("Progression abîmée : les essais lisibles ont été gardés, les autres sont perdus");
		F.FakeLessons[3].Problem = TEXT("data/lessons/lecon-4.toml manque");
	};
	Out.Add({ TEXT("lecons"), { Down, Accept } });
	Out.Add({ TEXT("lecons-avant"), { Down, Accept, Down } });
	Out.Add({ TEXT("lecons-essais"), { Down, Accept }, EDroneUiDevice::Radio, false, Radio, Tried });
	Out.Add({ TEXT("lecons-refusee"), { Down, Accept, Down, Down, Down }, EDroneUiDevice::Radio, false, Radio, Tried });
	Out.Add({ TEXT("lecons-lecture"), { Down, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.bLessonsRead = false; } });
	Out.Add({ TEXT("lecons-chargement"), { Down, Accept, Accept } });
	Out.Add({ TEXT("lecons-pause"), { Down, Accept, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F) { F.bFlies = F.bAskPause = true; } });
	Out.Add({ TEXT("lecons-conseil"), { Down, Accept, Accept }, EDroneUiDevice::Radio, false, Radio, [](FDroneUiFakeBackend& F)
		{
			F.bFlies = F.bAskPause = F.bTries = true;
		} });
	// Les gestes d'une radio sont pour l'étalonnage : ces écrans se parcourent au clavier.
	const auto Keys = EDroneUiInput::Keyboard;
	const TArray<EDroneUiAction> Settings = { Down, Down, Down, Down, Accept, Down, Down };
	static_assert(DroneUiSettings == 2);
	auto Screen = [&](const TCHAR* Name, int32 Row, std::initializer_list<EDroneUiAction> More, void (*Setup)(FDroneUiFakeBackend&) = nullptr)
	{
		TArray<EDroneUiAction> Full = Settings;
		for (int32 i = 0; i < Row; ++i)
		{
			Full.Add(Down);
		}
		Full.Add(Accept);
		Full.Append(More);
		Out.Add({ Name, Full, EDroneUiDevice::Radio, false, Keys, Setup });
	};
	const auto Two = [](FDroneUiFakeBackend& F)
	{
		F.FakeControls.Devices.Insert({ TEXT("0000:0002:manette"), TEXT("Manette sans fil au nom vraiment très long"), true }, 0);
		F.FakeControls.Sticks[0] = -100;
	};
	Screen(TEXT("commandes"), 0, {});
	Screen(TEXT("commandes-deux"), 0, {}, Two);
	Screen(TEXT("commandes-manette"), 0, { Right, Down, Down }, Two);
	// Manches poussés dans deux coins, armement tenu.
	Screen(TEXT("commandes-mode"), 0, { Right, Down, Down, Left }, [](FDroneUiFakeBackend& F)
		{
			F.FakeControls.Devices.Insert({ TEXT("054c:0ce6:manette"), TEXT("Manette"), true }, 0);
			const int32 Hands[] = { -60, 80, 100, -100 };
			FMemory::Memcpy(F.FakeControls.Hands, Hands, sizeof Hands);
			F.FakeControls.bHeld[0] = true;
		});
	Screen(TEXT("commandes-aucun"), 0, {}, [](FDroneUiFakeBackend& F) { F.FakeControls.Devices.Reset(); });
	for (int32 i = 0; i <= (int32)EDroneUiStep::Done; ++i)
	{
		Screen(*FString::Printf(TEXT("etalonnage-%d"), i), 0, { Down, Accept });
		for (int32 k = 0; k < i; ++k)
		{
			Out.Last().Path.Add(Accept);
		}
	}
	Screen(TEXT("etalonnage-refuse"), 0, { Down, Accept, Accept, Accept, Accept, Accept, Accept, Accept, Accept, Accept, Accept, Accept, Accept }, [](FDroneUiFakeBackend& F) { F.bSaveRefused = true; });
	Screen(TEXT("image"), 1, {});
	Screen(TEXT("image-champ"), 1, { Down, Down, Down, Down, Down, Down, Accept, Down });
	Screen(TEXT("image-essai"), 1, { Right, Down, Down, Accept });
	Screen(TEXT("son"), 2, {});
	const auto Broken = [](FDroneUiFakeBackend& F)
	{
		F.FakeTuner.Problem = 1;
		F.FakeTuner.Name = TEXT("throttle_limit_percent");
		F.FakeTuner.Value = 2000;
		F.FakeTuner.Min = 1000;
		F.FakeTuner.Max = 1998;
	};
	for (int32 i = 0; i < DroneUiBenchRows; ++i)
	{
		Screen(*FString::Printf(TEXT("etabli-%d"), i), 3, { Down, Down, Down, Down, Down, Down, Accept });
		for (int32 k = 0; k < i; ++k)
		{
			Out.Last().Path.Add(Down);
		}
	}
	Screen(TEXT("etabli-connecte"), 3, { Down, Down, Down, Down, Down, Down, Accept, Down, Down, Down, Down }, [](FDroneUiFakeBackend& F) { F.FakeBench = { .bReady = true, .App = EDroneUiApp::Connected, .Motors = { 100, 100, 100, 100 }, .News = 1, .Last = EDroneUiSaved::Kept, .When = FDateTime(2026, 12, 29, 14, 5, 9), .bInstalled = true }; });
	Screen(TEXT("etabli-quitter"), 3, { Down, Down, Down, Down, Down, Down, Accept, Back }, [](FDroneUiFakeBackend& F) { F.FakeBench.App = EDroneUiApp::Connected; });
	Screen(TEXT("etabli-ouvert"), 3, { Down, Down, Down, Down, Down, Down, Accept, Accept });
	const auto Lost = [](FDroneUiFakeBackend& F) { F.FakeBench = { .bFailed = true, .bShut = true, .bOpenNetwork = true }; };
	Screen(TEXT("etabli-absent"), 3, { Down, Down, Down, Down, Down, Down, Accept, Down, Up }, Lost);
	Screen(TEXT("etabli-copie"), 3, { Down, Down, Down, Down, Down, Down, Accept, Accept }, Lost);
	Screen(TEXT("etabli-echec"), 3, { Down, Down, Down, Down, Down, Down, Accept }, Lost);
	Screen(TEXT("etabli-port"), 3, { Down, Down, Down, Down, Down, Down, Accept, Down, Down, Down }, Lost);
	Screen(TEXT("etabli-gardee"), 3, { Down, Down, Down, Down, Down, Down, Accept }, [](FDroneUiFakeBackend& F) { F.FakeBench.News = 1; F.FakeBench.Last = EDroneUiSaved::Kept; });
	Screen(TEXT("etabli-reparer"), 3, { Down, Down, Down, Down, Down, Down, Accept }, [](FDroneUiFakeBackend& F) { F.FakeBench.bRepair = true; });
	for (int32 i = 0; i < 7; ++i)
	{
		Screen(*FString::Printf(TEXT("betaflight-%d"), i), 3, {});
		for (int32 k = 0; k < i; ++k)
		{
			Out.Last().Path.Add(Down);
		}
	}
	Screen(TEXT("betaflight-tenu"), 3, { Down, Down, Down, Down, Accept });
	Screen(TEXT("betaflight-refus"), 3, {}, Broken);
	Screen(TEXT("betaflight-occupe"), 3, {}, [](FDroneUiFakeBackend& F) { F.FakeTuner.bBusy = true; F.FakeTuner.bHasTuning = false; });
	Screen(TEXT("betaflight-reseau"), 3, {}, [](FDroneUiFakeBackend& F) { F.FakeTuner.bOpenNetwork = true; });
	Screen(TEXT("betaflight-brouillon"), 3, { Accept, Right, Back, Back });
	Screen(TEXT("betaflight-abime"), 3, { Down, Down, Down, Down, Down });
	Out.Last().Problem = 6;
	Screen(TEXT("rates"), 3, { Accept });
	Screen(TEXT("rates-refus"), 3, { Accept, Down, Down, Down, Right }, Broken);
	Screen(TEXT("angle"), 3, { Down, Accept });
	Screen(TEXT("angle-gaz"), 3, { Down, Accept, Down, Down, Down, Right, Right });
	Screen(TEXT("versions"), 3, { Down, Down, Down, Accept });
	Screen(TEXT("versions-tenu"), 3, { Down, Down, Down, Accept, Accept });
	Screen(TEXT("versions-aucune"), 3, { Down, Down, Down, Accept }, [](FDroneUiFakeBackend& F) { F.FakeTuner.Versions.Reset(); });
	for (int32 i = 2; i <= 16; ++i)
	{
		Screen(*FString::Printf(TEXT("betaflight-probleme-%d"), i), 3, {});
		Out.Last().Problem = i;
	}
	Screen(TEXT("osd"), 4, {});
	Screen(TEXT("acces"), 5, {});
	Screen(TEXT("acces-distinct"), 5, { Right, Right, Right, Right, Right, Down, Right, Down, Right });
	auto Shop = [&](const TCHAR* Name, std::initializer_list<EDroneUiAction> More, void (*Setup)(FDroneUiFakeBackend&) = nullptr)
	{
		TArray<EDroneUiAction> Full = { Down, Down, Accept };
		Full.Append(More);
		Out.Add({ Name, Full, EDroneUiDevice::Radio, false, Keys, Setup });
	};
	const auto Long = [](FDroneUiFakeBackend& F) { F.bLongCheck = true; };
	Shop(TEXT("atelier"), {});
	Shop(TEXT("atelier-effet"), { Down, Down, Down, Down, Right, Right });
	Shop(TEXT("atelier-refus"), { Down, Down, Left });
	Shop(TEXT("atelier-refus-garder"), { Down, Down, Left, Down, Down, Down, Accept });
	Shop(TEXT("atelier-garde"), { Down, Down, Down, Down, Down, Accept });
	Shop(TEXT("atelier-origine"), { Down, Down, Right, Down, Down, Down, Down, Accept, Up, Accept });
	Shop(TEXT("atelier-vol"), { Down, Down, Down, Down, Down, Accept, Down, Down, Accept }, Long);
	Shop(TEXT("atelier-rate"), { Down, Down, Down, Down, Down, Accept, Down, Down, Accept }, [](FDroneUiFakeBackend& F) { F.CheckFails = 3; });
	Shop(TEXT("atelier-rate-voler"), { Down, Down, Down, Down, Down, Accept, Down, Down, Accept, Down, Accept }, [](FDroneUiFakeBackend& F) { F.CheckFails = 1; });
	Shop(TEXT("atelier-brouillon"), { Down, Down, Down, Right, Back });
	Shop(TEXT("atelier-details"), { Down, Down, Down, Down, Right, Right, Down, Down, Accept });
	Shop(TEXT("atelier-controles"), { Down, Down, Left, Down, Down, Left, Down, Down, Accept, Down, Down, Down, Down, Down, Down, Down });
	for (int32 i = 0; i < 9; ++i)
	{
		Shop(*FString::Printf(TEXT("forme-%d"), i), { Right });
		for (int32 k = 0; k < i; ++k)
		{
			Out.Last().Path.Add(Down);
		}
	}
	Shop(TEXT("forme-deadcat"), { Right, Down, Left });
	Shop(TEXT("forme-desequilibre"), { Right, Down, Left, Down, Down, Down, Right, Right, Right });
	Shop(TEXT("forme-camera"), { Right, Down, Down, Down, Down, Down });
	Out.Last().Tilt = 30;
	Shop(TEXT("forme-refus"), { Right, Down, Down, Right, Right, Right, Right, Right, Right, Right, Right, Right, Right, Right, Right, Right, Right });
	Shop(TEXT("atelier-ferme"), {}, [](FDroneUiFakeBackend& F) { F.FakeWorkshop.Problem = 12; });
	const TArray<EDroneUiAction> Problems = { Down, Down, Down, Down, Down, Accept };
	Out.Add({ TEXT("problemes-aucun"), Problems, EDroneUiDevice::Radio, false, Keys });
	const auto All = [](FDroneUiFakeBackend& F)
	{
		F.FakeBetaflight = EDroneUiBetaflight::BadSetting;
		F.FakeMaps[0].State = EDroneUiContent::Missing;
	};
	Path = Problems;
	for (int32 i = 0; i < 4; ++i)
	{
		Out.Add({ FString::Printf(TEXT("problemes-%d"), i), Path, EDroneUiDevice::None, false, Keys, All });
		Path.Add(Down);
	}
	Out.Add({ TEXT("vol-sans-drone"), { Accept, Down, Accept, Down, Down } });
	Out.Last().After = [](FDroneUiFakeBackend& F) { F.FakeDrones.Reset(); };
	// Drone de l'atelier contre l'ordinateur : le refus, sa raison et les noms des vrais drones qui conviennent.
	Out.Add({ TEXT("course-atelier"), { Accept, Down, Accept, Down, Down, Down, Down, Right, Right } });
	Out.Last().Setup = [](FDroneUiFakeBackend& B)
	{
		const FDroneUiDrone Built = B.FakeDrones[0];
		for (const TCHAR* Name : { TEXT("5 pouces 6S"), TEXT("Petit drone caréné 65 mm") })
		{
			FDroneUiDrone& Shipped = B.FakeDrones.Add_GetRef(Built);
			Shipped.Id += Name;
			Shipped.Name = Name;
		}
		B.bVersus = true;
		B.FakeDrones[0].Id = TEXT("local/mon-drone");
		B.FakeDrones[0].Name = TEXT("Zéphyr");
		B.Untraced = { B.FakeDrones[0].Id };
	};
	return Out;
}

static TSharedRef<FDroneUiModel> Play(const FDroneUiCase& Case, const FDroneUiTexts& Texts, TFunctionRef<void(FDroneUiFakeBackend&)> Draw = [](FDroneUiFakeBackend&) {})
{
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->FakeDevice = Case.Device;
	Fake->bTooHeavy = Case.bTooHeavy;
	Fake->FakeTuner.Problem = Case.Problem;
	if (Case.Setup)
	{
		Case.Setup(*Fake);
	}
	FDroneUiPrefs Prefs;
	Prefs.bNight = Case.bNight;
	Prefs.Choice.Map = Case.SavedMap;
	Prefs.Options[EDroneUiOption::Tilt] = Case.Tilt;
	const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(Fake, Texts, Prefs);
	for (const EDroneUiAction Action : Case.Path)
	{
		Model->Do(Action, Case.Input);
	}
	if (Case.After)
	{
		Case.After(*Fake);
		Model->Tick(0);
	}
	for (int32 i = 0; Fake->bFlies && i < 200; ++i)
	{
		Model->Tick(i);
	}
	if (Fake->bWorkshopKept || Model->Screen() == EDroneUiScreen::Hangar)
	{
		Model->Tick(0);
		Draw(*Fake);
	}
	return Model;
}

DRONEUI_TEST(FDroneUiTextsTest, "DroneUi.Textes")

bool FDroneUiTextsTest::RunTest(const FString&)
{
	const FDroneUiTexts French = DroneUiLoadTexts(TEXT("fr")), English = DroneUiLoadTexts(TEXT("en"));
	TestTrue(TEXT("textes lus"), French.Table.Num() > 50);
	TestEqual(TEXT("clés absentes d'une langue"), FString::Join(FDroneUiTexts::Differences(French, English), TEXT(", ")), FString());
	FDroneUiTexts Cut = English;
	Cut.Table.Remove(TEXT("vol.voler"));
	TestEqual(TEXT("clé retirée : vue"), FString::Join(FDroneUiTexts::Differences(French, Cut), TEXT(", ")), FString(TEXT("vol.voler")));
	// Une accolade jamais fermée est signalée dès qu'une langue diffère de l'autre.
	// Mêmes valeurs à remplacer dans les deux langues.
	auto Values = [](const FString& Text)
	{
		TArray<FString> Out;
		for (int32 At = 0, End; (At = Text.Find(TEXT("{"), ESearchCase::CaseSensitive, ESearchDir::FromStart, At)) != INDEX_NONE; At = End)
		{
			End = Text.Find(TEXT("}"), ESearchCase::CaseSensitive, ESearchDir::FromStart, At);
			if (End == INDEX_NONE)
			{
				return FString(TEXT("accolade ouverte : ")) + Text;
			}
			Out.Add(Text.Mid(At, End - At));
		}
		Out.Sort();
		return FString::Join(Out, TEXT(" "));
	};
	for (const auto& [Key, Text] : French.Table)
	{
		TestEqual(Key, Values(English.Table.FindRef(Key)), Values(Text));
	}
	// Clés composées à l'exécution : étapes, gestes refusés et valeurs nommées.
	for (int32 i = 0; i <= (int32)EDroneUiStep::Done; ++i)
	{
		TestTrue(FString::Printf(TEXT("étape %d"), i), French.Table.Contains(FString::Printf(TEXT("etape.%d"), i)) && French.Table.Contains(FString::Printf(TEXT("etape.%d.detail"), i)) && (i == 0 || i > 8 || French.Table.Contains(FString::Printf(TEXT("geste.%d"), i))));
	}
	for (int32 i = 0; i < DroneUiOptionCount; ++i)
	{
		const FDroneUiOptionInfo& Info = DroneUiOption((EDroneUiOption)i);
		for (const int32 Value : Info.Values)
		{
			TestTrue(FString(Info.Text), French.Table.Contains(Info.Named.Contains(Value) ? FString::Printf(TEXT("%s.%d"), Info.Text, Value) : FString(Info.Unit)));
		}
		TestTrue(TEXT("défaut proposé"), Info.Values.Contains(Info.Default));
	}
	// Une clé demandée par un écran mais absente écrit une erreur au journal, qui fait échouer l'essai.
	for (const FDroneUiTexts& Texts : { French, English })
	{
		for (const FDroneUiCase& Case : Cases())
		{
			const TSharedRef<FDroneUiModel> M = Play(Case, Texts);
			FString All = M->Title() + M->Banner() + M->Subtitle() + M->Effect();
			auto Add = [&](const FDroneUiModel::FPair& Pair) { All += Pair.Name + Pair.Detail; };
			Add(M->Verdict());
			for (const FDroneUiModel::FRow& Row : M->Rows())
			{
				All += Row.Label + Row.Value + Row.Count;
			}
			for (const auto& Pairs : { M->Status(), M->Help() })
			{
				for (const FDroneUiModel::FPair& Pair : Pairs)
				{
					Add(Pair);
				}
			}
			TestFalse(Case.Name + TEXT(" : valeur non remplacée"), All.Contains(TEXT("{")));
		}
	}
	return true;
}

/** Dessine sans carte graphique. Le premier dessin donne sa taille à l'interface, le second s'y adapte. */
static void Paint(const TSharedRef<SDroneUi>& Ui, const TSharedRef<SWindow>& Window, const FVector2D& Size)
{
	for (int32 i = 0; i < 2; ++i)
	{
		Ui->SlatePrepass(1);
		FSlateWindowElementList Elements(Window);
		FHittestGrid Grid;
		Ui->Paint(FPaintArgs(nullptr, Grid, FVector2D::ZeroVector, 0, 0), FGeometry::MakeRoot(Size, FSlateLayoutTransform()), FSlateRect(FVector2f::ZeroVector, FVector2f(Size)), Elements, 0, FWidgetStyle(), true);
	}
}

DRONEUI_TEST(FDroneUiGatesTest, "DroneUi.Portiques")

/** Une carte de 0, 1 ou 2 portiques se dessine, quelle que soit la ligne choisie. */
bool FDroneUiGatesTest::RunTest(const FString&)
{
	const FVector2D Size(1920, 1080);
	for (const int32 Gates : { 2, 1, 0 })
	{
		const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
		Fake->FakeMaps[0].Gates.SetNum(Gates);
		const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(TEXT("fr")));
		DroneUiToPreFlight(*Model);
		const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model);
		const TSharedRef<SVirtualWindow> Window = SNew(SVirtualWindow).Size(Size);
		Window->SetContent(Ui);
		for (int32 Row = 0; Row <= DroneUiChoiceRows; ++Row)
		{
			Model->Hover(Row);
			Paint(Ui, Window, Size);
		}
		TestEqual(TEXT("dernière ligne"), Model->Selected(), DroneUiChoiceRows);
		TestEqual(TEXT("contre-la-montre sans portique refusé"), Fake->Check(Model->Choice()).Kind == FDroneUiVerdict::EKind::Refused, Gates == 0);
	}
	return true;
}

DRONEUI_TEST(FDroneUiKeepTest, "DroneUi.Decor")

/** Le décor n'est recalculé que s'il change. */
bool FDroneUiKeepTest::RunTest(const FString&)
{
	const FVector2D Size(1920, 1080);
	const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(MakeShared<FDroneUiFakeBackend>(), DroneUiLoadTexts(TEXT("fr")));
	DroneUiToPreFlight(*Model);
	Model->Hover(DroneUiChoiceRows);
	const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model);
	const TSharedRef<SVirtualWindow> Window = SNew(SVirtualWindow).Size(Size);
	Window->SetContent(Ui);
	Paint(Ui, Window, Size);
	const int32 Before = Ui->SceneBuilds();
	Model->Click(DroneUiChoiceRows);
	for (int32 i = 0; i < 10; ++i)
	{
		Paint(Ui, Window, Size);
	}
	TestTrue(TEXT("chargement en cours"), Model->IsLoading());
	TestEqual(TEXT("même décor pendant le chargement"), Ui->SceneBuilds(), Before);
	Model->Do(EDroneUiAction::Back, EDroneUiInput::Keyboard);
	Model->Hover(1);
	Paint(Ui, Window, Size);
	TestEqual(TEXT("autre ligne, autre décor"), Ui->SceneBuilds(), Before + 1);
	Model->Click(1);
	Paint(Ui, Window, Size);
	TestEqual(TEXT("autre carte, autre décor"), Ui->SceneBuilds(), Before + 2);
	return true;
}

DRONEUI_TEST(FDroneUiLayoutTest, "DroneUi.Place")

/** Aucun texte coupé, hors de l'écran ou posé sur un autre. */
bool FDroneUiLayoutTest::RunTest(const FString&)
{
	int32 Seen = 0;
	bool bRefusal = false;
	// Largeur de « 1900 KV, 32 g », sous une hélice au nom très long, par taille de texte.
	TMap<double, double> Motor;
	auto Check = [&](const FString& Name, const TSharedRef<FDroneUiModel>& Model, double Scale, const FVector2D& Size)
	{
		FDroneUiSettings Settings;
		Settings.TextScale = Scale;
		Settings.bReducedMotion = true;
		const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model).Settings(Settings);
		const TSharedRef<SVirtualWindow> Window = SNew(SVirtualWindow).Size(Size);
		Window->SetContent(Ui);
		const FGeometry Root = FGeometry::MakeRoot(Size, FSlateLayoutTransform());
		Paint(Ui, Window, Size);
		Ui->SlatePrepass(1);
		struct FText
		{
			FString Content;
			FSlateRect Rect;
		};
		TArray<FText> Texts;
		TFunction<void(const TSharedRef<SWidget>&, const FGeometry&)> Visit = [&](const TSharedRef<SWidget>& Widget, const FGeometry& Geometry)
		{
			if (Widget->GetType() == TEXT("STextBlock"))
			{
				const FString Content = StaticCastSharedRef<STextBlock>(Widget)->GetText().ToString();
				if (!Content.IsEmpty())
				{
					const FVector2D Wanted(Widget->GetDesiredSize()), Given(Geometry.GetLocalSize());
					TestTrue(FString::Printf(TEXT("%s : « %s » demande %s, reçoit %s"), *Name, *Content, *Wanted.ToString(), *Given.ToString()), Wanted.X <= Given.X + 1 && Wanted.Y <= Given.Y + 1);
					Texts.Add({ Content, Geometry.GetLayoutBoundingRect() });
					bRefusal |= Content.StartsWith(TEXT("Drone construit à l’atelier"));
					if (Content == TEXT("1900 KV, 32 g") && Name.StartsWith(TEXT("atelier-refus fr 1")) && Size.Y == 1080)
					{
						Motor.Add(Scale, Wanted.X);
					}
				}
			}
			FArrangedChildren Children(EVisibility::Visible);
			Widget->ArrangeChildren(Geometry, Children);
			for (int32 i = 0; i < Children.Num(); ++i)
			{
				Visit(Children[i].Widget, Children[i].Geometry);
			}
		};
		Visit(Ui, Root);
		TestTrue(Name + TEXT(" : textes vus"), Texts.Num() > 6);
		Seen += Texts.Num();
		for (int32 i = 0; i < Texts.Num(); ++i)
		{
			const FSlateRect R = Texts[i].Rect;
			TestTrue(FString::Printf(TEXT("%s : « %s » sort de l'écran : %s"), *Name, *Texts[i].Content, *R.ToString()), R.Left >= 0 && R.Top >= 0 && R.Right <= Size.X && R.Bottom <= Size.Y);
			for (int32 j = 0; j < i; ++j)
			{
				const FSlateRect Common = R.IntersectionWith(Texts[j].Rect);
				TestFalse(FString::Printf(TEXT("%s : « %s » touche « %s »"), *Name, *Texts[i].Content, *Texts[j].Content), Common.GetSize().X > 1 && Common.GetSize().Y > 1);
			}
		}
	};
	for (const TCHAR* Language : { TEXT("fr"), TEXT("en") })
	{
		for (const bool bLong : { false, true })
		{
			FDroneUiTexts Texts = DroneUiLoadTexts(Language);
			if (bLong)
			{
				for (auto& [Key, Text] : Texts.Table)
				{
					// Pas les signes seuls : virgule des nombres, flèche.
					if (Text.Len() > 1)
					{
						Text += FString::ChrN(FMath::CeilToInt32(Text.Len() * 0.3), TEXT('e'));
					}
				}
			}
			for (const FDroneUiCase& Case : Cases())
			{
				for (const double Scale : { 1.0, 1.5 })
				{
					for (const FVector2D& Size : { FVector2D(1920, 1080), FVector2D(1280, 720) })
					{
						Check(FString::Printf(TEXT("%s %s%s %.1f %.0f"), *Case.Name, Language, bLong ? TEXT(" long") : TEXT(""), Scale, Size.Y), Play(Case, Texts), Scale, Size);
					}
				}
			}
		}
	}
	TestTrue(TEXT("refus du drone de l'atelier dessiné"), bRefusal);
	TestTrue(TEXT("une ligne trop longue ne rapetisse qu'elle"), Motor.Num() == 2 && Motor[1.5] > 1.4 * Motor[1.0]);
	UE_LOG(LogTemp, Display, TEXT("DRONEUI_PLACE %d textes contrôlés"), Seen);
	return true;
}

/** Vraie fenêtre Slate, dessinée puis relue. */
static bool Capture(const TSharedRef<SWidget>& Widget, TArray<FColor>& Pixels, FIntVector& Size)
{
	// Les textes entrent dans l'atlas au premier dessin.
	for (int32 i = 0; i < 4; ++i)
	{
		FSlateApplication::Get().Tick();
		FlushRenderingCommands();
	}
	const bool bDone = FSlateApplication::Get().TakeScreenshot(Widget, Pixels, Size);
	for (FColor& Color : Pixels)
	{
		Color.A = 255;
	}
	return bDone;
}

static bool Save(const FString& Name, const TArray<FColor>& Pixels, const FIntVector& Size)
{
	const FString File = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir()) / TEXT("travail/captures-ui") / Name + TEXT(".png");
	return FImageUtils::SaveImageByExtension(*File, FImageView(Pixels.GetData(), Size.X, Size.Y, EGammaSpace::sRGB));
}

/** Vraies pièces du brouillon du faux atelier, calculées par le vrai, dans un dossier à part. */
struct FDroneUiRealPieces
{
	FString Folder = FPaths::CreateTempFilename(FPlatformProcess::UserTempDir(), TEXT("drone-dessin-"), TEXT(""));
	TUniquePtr<FDroneSimWorkshop> Shop;

	FDroneUiRealPieces()
	{
		IFileManager::Get().MakeDirectory(*Folder, true);
		FString Error;
		Shop = FDroneSimWorkshop::Open(Folder, TEXT("absent"), TEXT("absent"), TEXT("absent"), Error);
		Wait();
	}
	~FDroneUiRealPieces()
	{
		Shop.Reset();
		IFileManager::Get().DeleteDirectory(*Folder, false, true);
	}
	void Wait()
	{
		for (int32 i = 0; Shop && i < 5000 && Shop->Read().bBusy; ++i)
		{
			FPlatformProcess::Sleep(0.002f);
		}
	}
	/** Le drone de départ, avec deux longueurs de bras avant. */
	TPair<TSharedPtr<const FDroneSimModel>, TSharedPtr<const FDroneSimModel>> Arms(double First, double Second)
	{
		auto One = [&](double Front)
		{
			const int32 Same[] = { INDEX_NONE, INDEX_NONE, INDEX_NONE };
			FDroneSimWorkshop::FShape Shape = Shop->Drones()[0].Shape;
			Shape.Sizes[0] = Front;
			Shop->Try(0, Same, Shape);
			Wait();
			return Shop->Model(false);
		};
		const TSharedPtr<const FDroneSimModel> A = One(First);
		return { A, One(Second) };
	}
	void Draw(FDroneUiFakeBackend& Fake)
	{
		const FDroneUiWorkshop& W = Fake.FakeWorkshop;
		if (!Shop || W.Drones.IsEmpty())
		{
			return;
		}
		int32 Parts[DroneUiSlots];
		for (int32 i = 0; i < DroneUiSlots; ++i)
		{
			// Une pièce changée : la vraie dont la masse est la plus proche.
			const bool bSame = W.Draft.Parts[i] == W.Drones[W.Draft.Drone].Parts[i];
			const TArray<FDroneSimWorkshop::FPart> All = Shop->Parts(i);
			Parts[i] = INDEX_NONE;
			for (int32 k = 0; !bSame && k < All.Num(); ++k)
			{
				const double Mass = W.Parts[i][W.Draft.Parts[i]].Mass;
				Parts[i] = Parts[i] == INDEX_NONE || FMath::Abs(All[k].Mass - Mass) < FMath::Abs(All[Parts[i]].Mass - Mass) ? k : Parts[i];
			}
		}
		FDroneSimWorkshop::FShape Shape{ (int32)W.Draft.Shape.Layout };
		for (int32 i = 0; i < DroneUiSizes; ++i)
		{
			Shape.Sizes[i] = W.Draft.Shape.Sizes[i];
		}
		Shop->Try(0, Parts, Shape);
		Wait();
		Fake.FakeDrawings[0] = Shop->Model(false);
		Fake.FakeDrawings[1] = Shop->Model(true);
	}
};

DRONEUI_TEST(FDroneUiCapturesTest, "DroneUiImage.Captures")

bool FDroneUiCapturesTest::RunTest(const FString&)
{
	using enum EDroneUiAction;
	struct FShot
	{
		FString Name;
		TArray<EDroneUiAction> Path;
		const TCHAR* Language = TEXT("fr");
		double Scale = 1;
		EDroneUiDevice Device = EDroneUiDevice::Radio;
		TOptional<FDroneUiCase> Case;
	};
	FDroneUiRealPieces Pieces;
	TestTrue(TEXT("vraies pièces"), Pieces.Shop.IsValid() && Pieces.Shop->Model(true).IsValid());
	if (Pieces.Shop)
	{
		// Bras allongés : les pièces déplacées donnent la même image que refaites.
		const auto Steps = Pieces.Arms(0.095, 0.12);
		auto Pixels = [](std::initializer_list<TSharedPtr<const FDroneSimModel>> Models)
		{
			FDroneSimStage Stage;
			Stage.Dress(FDroneSimLook());
			TArray<FLinearColor> Out;
			for (const TSharedPtr<const FDroneSimModel>& Model : Models)
			{
				FDroneSimStage::FView View;
				View.Turn = 0.1;
				View.Apart = 0.5;
				Stage.Show(Model);
				Stage.Paint(View, FIntPoint(320, 200));
				Stage.Image()->GameThread_GetRenderTargetResource()->ReadLinearColorPixels(Out);
			}
			return Out;
		};
		auto Apart = [](const TArray<FLinearColor>& A, const TArray<FLinearColor>& B)
		{
			int32 Out = A.Num() == B.Num() ? 0 : MAX_int32;
			for (int32 i = 0; Out < MAX_int32 && i < A.Num(); ++i)
			{
				Out += !A[i].Equals(B[i], 0.05f);
			}
			return Out;
		};
		const TArray<FLinearColor> Fresh = Pixels({ Steps.Value });
		const int32 Moved = Apart(Pixels({ Steps.Key, Steps.Value }), Fresh), Different = Apart(Pixels({ Steps.Key }), Fresh);
		TestTrue(FString::Printf(TEXT("pièces déplacées : %d points faux, %d entre les deux formes"), Moved, Different), Different > 1000 && Moved < Different / 50);
	}
	TArray<FShot> Shots = {
		{ TEXT("accueil"), {} },
		{ TEXT("avant-le-vol"), { Accept, Down, Accept, Down } },
		{ TEXT("avant-le-vol-voler"), { Accept, Down, Accept, Down, Down, Down, Down, Down, Down, Down } },
		{ TEXT("bando-libre"), { Accept, Down, Accept, Down, Right, Down, Down, Down, Right } },
		{ TEXT("ton-drone"), { Accept } },
		{ TEXT("ton-drone-anglais-grand"), { Accept, Down, Down }, TEXT("en"), 1.5 },
		{ TEXT("meteo-anglais-grand"), { Accept, Down, Accept, Down, Down, Down }, TEXT("en"), 1.5 },
		{ TEXT("accueil-sans-appareil-grand"), { Down, Down }, TEXT("fr"), 1.5, EDroneUiDevice::None },
	};
	// Les écrans des réglages, par leur nom dans Cases().
	for (const FDroneUiCase& Case : Cases())
	{
		static const TCHAR* Wanted[] = { TEXT("drone-jamais"), TEXT("drone-change"), TEXT("drone-tien"), TEXT("drone-sans-appareil"), TEXT("lecons-essais"), TEXT("lecons-conseil"), TEXT("vol-ancien-record"), TEXT("vol-vent"), TEXT("vol-vent-calcul"), TEXT("catalogue-meteo"), TEXT("reglages"), TEXT("commandes"), TEXT("commandes-manette"), TEXT("commandes-mode"), TEXT("etalonnage-3"), TEXT("image"), TEXT("image-essai"), TEXT("son"), TEXT("etabli-0"), TEXT("etabli-connecte"), TEXT("etabli-absent"), TEXT("betaflight-0"), TEXT("betaflight-refus"), TEXT("betaflight-tenu"), TEXT("rates"), TEXT("angle"), TEXT("versions"), TEXT("osd"), TEXT("acces"), TEXT("problemes-0"), TEXT("atelier"), TEXT("atelier-effet"), TEXT("atelier-refus"), TEXT("atelier-vol"), TEXT("atelier-details"), TEXT("atelier-controles"), TEXT("atelier-rate-voler"), TEXT("forme-1"), TEXT("forme-2"), TEXT("forme-5"), TEXT("forme-deadcat"), TEXT("forme-desequilibre"), TEXT("forme-camera"), TEXT("forme-refus") };
		if (Algo::AnyOf(Wanted, [&](const TCHAR* One) { return Case.Name == One; }))
		{
			Shots.Add({ Case.Name, {}, TEXT("fr"), 1, EDroneUiDevice::Radio, Case });
		}
		if (Case.Name == TEXT("atelier-refus") || Case.Name == TEXT("forme-refus") || Case.Name == TEXT("forme-desequilibre") || Case.Name == TEXT("drone-tien") || Case.Name == TEXT("etabli-connecte") || Case.Name == TEXT("course-atelier") || Case.Name == TEXT("atelier-details") || Case.Name == TEXT("commandes") || Case.Name == TEXT("commandes-manette"))
		{
			Shots.Add({ Case.Name + TEXT("-grand"), {}, TEXT("fr"), 1.5, EDroneUiDevice::Radio, Case });
		}
	}
	const int32 Burst = Shots.Num();
	for (const FDroneUiCase& Case : Cases())
	{
		if (Case.Name == TEXT("atelier-effet") || Case.Name == TEXT("forme-1"))
		{
			Shots.Add({ Case.Name + TEXT("-eclate"), {}, TEXT("fr"), 1, EDroneUiDevice::Radio, Case });
		}
	}
	for (const FShot& Shot : Shots)
	{
		for (const bool bNight : { false, true })
		{
			FDroneUiSettings Settings;
			Settings.TextScale = Shot.Scale;
			Settings.bReducedMotion = true;
			FDroneUiCase Case = Shot.Case ? *Shot.Case : FDroneUiCase{ Shot.Name, Shot.Path, Shot.Device, false, EDroneUiInput::Radio };
			Case.bNight = bNight;
			const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Play(Case, DroneUiLoadTexts(Shot.Language), [&](FDroneUiFakeBackend& F) { Pieces.Draw(F); })).Settings(Settings);
			const TSharedRef<SWindow> Window = SNew(SWindow).Type(EWindowType::Menu).HasCloseButton(false).SizingRule(ESizingRule::FixedSize).AutoCenter(EAutoCenter::None)
				.ScreenPosition(FVector2D::ZeroVector).AdjustInitialSizeAndPositionForDPIScale(false).ClientSize(FVector2D(1920, 1080))[Ui];
			FSlateApplication::Get().AddWindow(Window);
			if (Ui->GetModel()->Drawing(true))
			{
				if (&Shot - Shots.GetData() >= Burst)
				{
					Ui->OnKeyDown(FGeometry(), FKeyEvent(EKeys::E, FModifierKeysState(), 0, false, 0, 0));
				}
				// Matières et formes neuves : prêtes après quelques images.
				for (const double End = FPlatformTime::Seconds() + 0.6; FPlatformTime::Seconds() < End;)
				{
					FSlateApplication::Get().Tick();
					FAssetCompilingManager::Get().FinishAllCompilation();
					FlushRenderingCommands();
				}
			}
			TArray<FColor> Pixels;
			FIntVector Size(0);
			const FString Name = Shot.Name + (bNight ? TEXT("-nuit") : TEXT("-jour"));
			TestTrue(Name + TEXT(" : relue"), Capture(Ui, Pixels, Size));
			TestEqual(Name + TEXT(" : taille"), Size.ToString(), FIntVector(1920, 1080, 0).ToString());
			if (Pixels.Num() == 1920 * 1080)
			{
				TestTrue(Name + TEXT(" : écrite"), Save(Name, Pixels, Size));
				// Coins : ligne d'aide en bas, ciel en haut.
				TestEqual(Name + TEXT(" : couleur du panneau"), Pixels[1920 * 1075 + 10], DroneUiStyle::Theme(bNight).Panel);
				TestTrue(Name + TEXT(" : décor dessiné"), Pixels[1920 * 300 + 1900] != DroneUiStyle::Theme(bNight).Back);
			}
			Window->RequestDestroyWindow();
			FSlateApplication::Get().Tick();
		}
	}
	return true;
}

DRONEUI_TEST(FDroneUiCostTest, "DroneUiCout.Atelier")

/** Coût du drone qui tourne : temps d'une image de l'atelier, processeur et carte graphique l'un après l'autre, avec et sans lui. */
bool FDroneUiCostTest::RunTest(const FString&)
{
	const TArray<FDroneUiCase> All = Cases();
	const FDroneUiCase* Case = All.FindByPredicate([](const FDroneUiCase& One) { return One.Name == TEXT("forme-deadcat"); });
	FDroneUiRealPieces Pieces;
	if (!TestTrue(TEXT("écran et vraies pièces"), Case && Pieces.Shop.IsValid()))
	{
		return false;
	}
	// Un pas de bras, touche tenue : nouvelles formes des bras et des hélices, sur le fil du jeu.
	{
		const auto Steps = Pieces.Arms(0.115, 0.116);
		if (!TestTrue(TEXT("deux longueurs"), Steps.Key && Steps.Value))
		{
			return false;
		}
		FDroneSimStage Stage;
		Stage.Dress(FDroneSimLook());
		TArray<double> Times;
		for (int32 i = 0; i < 101; ++i)
		{
			const double Start = FPlatformTime::Seconds();
			Stage.Show(i % 2 ? Steps.Value : Steps.Key);
			Times.Add(1000 * (FPlatformTime::Seconds() - Start));
			Stage.Paint({}, FIntPoint(980, 560));
			FlushRenderingCommands();
		}
		// Le jeu finit ces tâches à chaque image. Jamais prête, les menus repeindraient sans fin.
		const double Began = FPlatformTime::Seconds();
		while (!Stage.IsReady() && FPlatformTime::Seconds() < Began + 5)
		{
			FTaskGraphInterface::Get().ProcessThreadUntilIdle(ENamedThreads::GameThread);
			FAssetCompilingManager::Get().ProcessAsyncTasks();
			FPlatformProcess::Sleep(0.001f);
		}
		TestTrue(TEXT("matière prête"), Stage.IsReady());
		UE_LOG(LogTemp, Display, TEXT("DRONEUI_COUT matiere_prete_ms=%.1f"), 1000 * (FPlatformTime::Seconds() - Began));
		// Le premier pose tout le drone.
		const double Whole = Times[0];
		Times.RemoveAt(0);
		Times.Sort();
		UE_LOG(LogTemp, Display, TEXT("DRONEUI_COUT pas_de_bras tout_ms=%.2f mediane_ms=%.2f lente_ms=%.2f"), Whole, Times[50], Times[98]);
	}
	for (const FVector2D& Panel : { FVector2D(1920, 1080), FVector2D(1280, 720) })
	{
		// Sans, avec, puis sans de nouveau : une machine occupée se voit à l'écart entre les deux « sans ».
		for (const bool bDrawn : { false, true, false })
		{
			const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Play(*Case, DroneUiLoadTexts(TEXT("fr")), [&](FDroneUiFakeBackend& F) { if (bDrawn) { Pieces.Draw(F); } })).Settings(FDroneUiSettings());
			const TSharedRef<SWindow> Window = SNew(SWindow).Type(EWindowType::Menu).HasCloseButton(false).SizingRule(ESizingRule::FixedSize).AutoCenter(EAutoCenter::None)
				.ScreenPosition(FVector2D::ZeroVector).AdjustInitialSizeAndPositionForDPIScale(false).ClientSize(Panel)[Ui];
			FSlateApplication::Get().AddWindow(Window);
			TArray<double> Times;
			TArray<FColor> First, Last;
			FIntVector Size(0);
			// Les premières secondes, avec leurs matières et leurs formes neuves, ne comptent pas.
			for (const double End = FPlatformTime::Seconds() + 2; FPlatformTime::Seconds() < End;)
			{
				FSlateApplication::Get().Tick();
				FAssetCompilingManager::Get().FinishAllCompilation();
				FlushRenderingCommands();
			}
			Capture(Ui, First, Size);
			for (int32 i = 0; i < 600; ++i)
			{
				const double Start = FPlatformTime::Seconds();
				FSlateApplication::Get().Tick();
				ENQUEUE_RENDER_COMMAND(DroneUiCost)([](FRHICommandListImmediate& List) { List.BlockUntilGPUIdle(); });
				FlushRenderingCommands();
				Times.Add(1000 * (FPlatformTime::Seconds() - Start));
			}
			Capture(Ui, Last, Size);
			int32 Moved = 0;
			for (int32 i = 0; i < FMath::Min(First.Num(), Last.Num()); ++i)
			{
				Moved += First[i] != Last[i];
			}
			Times.Sort();
			const double Middle = Times[Times.Num() / 2], Slow = Times[Times.Num() * 99 / 100];
			UE_LOG(LogTemp, Display, TEXT("DRONEUI_COUT %.0f dessin=%d mediane_ms=%.2f lente_ms=%.2f images_s=%.0f points_changes=%d"), Panel.Y, bDrawn, Middle, Slow, 1000 / Middle, Moved);
			TestTrue(TEXT("il tourne, ou n'est pas là"), bDrawn == (Moved > 10000));
			TestTrue(TEXT("60 images par seconde tenues"), Slow < 1000.0 / 60);
			if (bDrawn)
			{
				TestTrue(TEXT("écrite"), Save(FString::Printf(TEXT("forme-deadcat-%.0f"), Panel.Y), Last, Size));
			}
			Window->RequestDestroyWindow();
			FSlateApplication::Get().Tick();
		}
	}
	return true;
}

DRONEUI_TEST(FDroneUiDemoTest, "DroneUiImage.Demonstration")

/** Le jeu lancé avec `-DroneUiDemo`, piloté par de vrais événements de clavier, de manette et de souris. */
bool FDroneUiDemoTest::RunTest(const FString&)
{
	FSlateApplication& App = FSlateApplication::Get();
	const TSharedPtr<SWidget> Ui = App.GetKeyboardFocusedWidget();
	if (!TestTrue(TEXT("l'interface a le clavier"), Ui.IsValid() && Ui->GetType() == TEXT("SDroneUi")))
	{
		return false;
	}
	const FColor Active = DroneUiStyle::Theme(!FParse::Param(FCommandLine::Get(), TEXT("DroneUiJour"))).Active;
	TArray<FColor> Pixels;
	FIntVector Size(0);
	// Milieu de la ligne choisie, lu près du bord droit du menu.
	auto Chosen = [&](const TCHAR* What, double X, double Y)
	{
		// Le premier pas lance l'animation : la laisser finir.
		App.Tick();
		FPlatformProcess::Sleep(0.2f);
		TestTrue(What, Capture(Ui.ToSharedRef(), Pixels, Size) && Size.X == 1920 && Size.Y == 1080);
		TestEqual(What, Pixels.IsValidIndex(1920 * int32(Y) + int32(X)) ? Pixels[1920 * int32(Y) + int32(X)] : FColor::Black, Active);
	};
	auto Press = [&](const FKey& Key) { App.ProcessKeyDownEvent(FKeyEvent(Key, FModifierKeysState(), 0, false, 0, 0)); };
	auto FlightY = [](int32 Row) { return DroneUiStyle::FlightTop + (Row + 0.5) * DroneUiStyle::FlightRow; };
	Chosen(TEXT("accueil"), 600, DroneUiStyle::HomeTop + 48);
	Press(EKeys::Enter);
	Chosen(TEXT("clavier : ton drone"), 700, DroneUiStyle::HomeTop + 48);
	Press(EKeys::Down);
	Press(EKeys::Enter);
	Chosen(TEXT("clavier : avant le vol"), 740, FlightY(0));
	Press(EKeys::Gamepad_DPad_Down);
	Chosen(TEXT("manette : croix"), 740, FlightY(1));
	App.ProcessAnalogInputEvent(FAnalogInputEvent(EKeys::Gamepad_RightY, FModifierKeysState(), 0, false, 0, 0, -1.f));
	App.Tick();
	App.ProcessAnalogInputEvent(FAnalogInputEvent(EKeys::Gamepad_RightY, FModifierKeysState(), 0, false, 0, 0, 0.f));
	Chosen(TEXT("manette : manche"), 740, FlightY(2));
	const FVector2D Row = Ui->GetTickSpaceGeometry().LocalToAbsolute(FVector2D(300, FlightY(5)) / FVector2D(1920, 1080) * FVector2D(Ui->GetTickSpaceGeometry().GetLocalSize()));
	const FPointerEvent Click(0, Row, Row - FVector2D(5, 5), TSet<FKey>{ EKeys::LeftMouseButton }, EKeys::LeftMouseButton, 0, FModifierKeysState());
	App.ProcessMouseMoveEvent(Click);
	App.ProcessMouseButtonDownEvent(nullptr, Click);
	Chosen(TEXT("souris"), 740, FlightY(5));
	return TestTrue(TEXT("écrite"), Save(TEXT("demonstration"), Pixels, Size));
}

DRONEUI_TEST(FDroneUiInputTest, "DroneUiImage.Entrees")

/** Souris et manette, par de vrais événements, dans une fenêtre qui donne accès au modèle. */
bool FDroneUiInputTest::RunTest(const FString&)
{
	FSlateApplication& App = FSlateApplication::Get();
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->FakeDevice = EDroneUiDevice::Gamepad;
	const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(Fake, DroneUiLoadTexts(TEXT("fr")));
	const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model);
	const TSharedRef<SWindow> Window = SNew(SWindow).Type(EWindowType::Menu).HasCloseButton(false).SizingRule(ESizingRule::FixedSize).AutoCenter(EAutoCenter::None)
		.ScreenPosition(FVector2D::ZeroVector).AdjustInitialSizeAndPositionForDPIScale(false).ClientSize(FVector2D(1920, 1080))[Ui];
	App.AddWindow(Window);
	App.SetKeyboardFocus(Ui);
	auto Wait = [&](double Seconds)
	{
		for (const double End = FPlatformTime::Seconds() + Seconds; FPlatformTime::Seconds() < End;)
		{
			App.Tick();
			FPlatformProcess::Sleep(0.01f);
		}
	};
	auto Mouse = [&](double Y, const FKey& Button, bool bDouble)
	{
		const FVector2D At = FVector2D(Ui->GetTickSpaceGeometry().LocalToAbsolute(FVector2D(300, Y)));
		const FPointerEvent Event(0, At, At, TSet<FKey>{ Button }, Button, 0, FModifierKeysState());
		if (bDouble)
		{
			App.ProcessMouseButtonDoubleClickEvent(nullptr, Event);
		}
		else
		{
			App.ProcessMouseButtonDownEvent(nullptr, Event);
		}
		App.ProcessMouseButtonUpEvent(Event);
		Wait(0.05);
	};
	auto Stick = [&](float Value)
	{
		App.ProcessAnalogInputEvent(FAnalogInputEvent(EKeys::Gamepad_RightY, FModifierKeysState(), 0, false, 0, 0, Value));
		Wait(0.05);
	};
	Wait(0.3);

	const double HomeFly = DroneUiStyle::HomeTop + 48, Map = DroneUiStyle::FlightTop + 1.5 * DroneUiStyle::FlightRow, Damage = DroneUiStyle::FlightTop + 5.5 * DroneUiStyle::FlightRow;
	// La première position connue arrive avec un grand écart, compté depuis le coin de l'écran.
	auto Move = [&](double X, const FVector2D& Delta)
	{
		const FVector2D At = FVector2D(Ui->GetTickSpaceGeometry().LocalToAbsolute(FVector2D(X, HomeFly + DroneUiStyle::HomeRow)));
		App.ProcessMouseMoveEvent(FPointerEvent(0, At, At - Delta, TSet<FKey>(), EKeys::Invalid, 0, FModifierKeysState()));
		Wait(0.05);
	};
	Move(300, FVector2D(300, 400));
	TestEqual(TEXT("souris posée à l'ouverture : le choix ne bouge pas"), Model->Selected(), 0);
	Move(310, FVector2D(10, 0));
	TestEqual(TEXT("souris déplacée : elle choisit"), Model->Selected(), 1);
	Mouse(HomeFly, EKeys::RightMouseButton, false);
	TestTrue(TEXT("le bouton droit ne valide pas"), Model->Screen() == EDroneUiScreen::Home);
	Mouse(HomeFly, EKeys::LeftMouseButton, false);
	TestTrue(TEXT("le bouton gauche valide"), Model->Screen() == EDroneUiScreen::Hangar);
	Mouse(HomeFly + DroneUiStyle::HomeRow, EKeys::LeftMouseButton, true);
	TestTrue(TEXT("double-clic sur un écran qui vient de s'ouvrir"), Model->Screen() == EDroneUiScreen::Hangar && Model->Selected() == 0);
	Mouse(HomeFly + DroneUiStyle::HomeRow, EKeys::LeftMouseButton, false);
	TestTrue(TEXT("clic sur Voler maintenant"), Model->Screen() == EDroneUiScreen::PreFlight);
	Mouse(Map, EKeys::LeftMouseButton, false);
	TestEqual(TEXT("premier clic"), Model->Choice().Map, Fake->FakeMaps[1].Id);
	Mouse(Map, EKeys::LeftMouseButton, true);
	TestEqual(TEXT("second clic rapide"), Model->Choice().Map, Fake->FakeMaps[0].Id);
	Mouse(Damage, EKeys::RightMouseButton, false);
	TestEqual(TEXT("le bouton droit ne change rien"), (int32)Model->Choice().Damage, 0);

	// Écrans Betaflight : survoler, changer une valeur, tenir un geste risqué, puis lâcher.
	auto At = [&](int32 Row) { return DroneUiStyle::HomeTop + (Row + 0.5) * (!Model->Note().IsEmpty() || Model->Rows().Num() > 7 ? DroneUiStyle::HomeSmallRow : DroneUiStyle::HomeRow); };
	auto Open = [&](std::initializer_list<EDroneUiAction> Actions)
	{
		for (const EDroneUiAction Action : Actions)
		{
			Model->Do(Action, EDroneUiInput::Keyboard);
		}
		Wait(0.05);
	};
	using enum EDroneUiAction;
	Open({ Back, Back, Down, Down, Down, Down, Accept, Down, Down, Down, Down, Down, Accept });
	TestTrue(TEXT("Betaflight"), Model->Screen() == EDroneUiScreen::Betaflight);
	Mouse(At(0), EKeys::LeftMouseButton, false);
	TestTrue(TEXT("clic : rates ouverts"), Model->Screen() == EDroneUiScreen::Rates);
	const FString Kind = Model->Rows()[0].Value;
	Mouse(At(0), EKeys::LeftMouseButton, false);
	TestNotEqual(TEXT("clic : autre type"), Model->Rows()[0].Value, Kind);
	Mouse(At(2), EKeys::RightMouseButton, false);
	TestEqual(TEXT("bouton droit : rien"), Model->Selected(), 0);
	Open({ Back });
	Mouse(At(2), EKeys::LeftMouseButton, false);
	TestEqual(TEXT("clic : appliqué"), Fake->FakeTuner.Done, 1);
	Mouse(At(5), EKeys::LeftMouseButton, false);
	Wait(1.2);
	TestFalse(TEXT("clic bref sur un geste à tenir : rien"), Fake->TunerAsked.IsSet());
	const FVector2D Held = FVector2D(Ui->GetTickSpaceGeometry().LocalToAbsolute(FVector2D(300, At(5))));
	const FPointerEvent Hold(0, Held, Held, TSet<FKey>{ EKeys::LeftMouseButton }, EKeys::LeftMouseButton, 0, FModifierKeysState());
	App.ProcessMouseButtonDownEvent(nullptr, Hold);
	Wait(1.2);
	App.ProcessMouseButtonUpEvent(Hold);
	TestTrue(TEXT("clic tenu : réglages d'origine"), Fake->TunerAsked == EDroneUiTunerAction::Reset);
	Mouse(At(6), EKeys::LeftMouseButton, false);
	TestTrue(TEXT("clic : établi"), Model->Screen() == EDroneUiScreen::Bench);
	Open({ Back, Back, Back, Up, Up, Up, Up, Accept, Accept });
	TestTrue(TEXT("revenu avant le vol"), Model->Screen() == EDroneUiScreen::PreFlight);

	// Manche poussé vers le bas, puis perdu : la sélection ne bouge plus.
	auto Lost = [&](const TCHAR* What, TFunctionRef<void()> Lose)
	{
		Model->Hover(0);
		Stick(-1);
		TestEqual(FString(What) + TEXT(" : le manche agit"), Model->Selected(), 1);
		Lose();
		Wait(0.8);
		TestEqual(What, Model->Selected(), 1);
		Fake->FakeDevice = EDroneUiDevice::Gamepad;
		App.SetKeyboardFocus(Ui);
		Wait(0.6);
		TestEqual(FString(What) + TEXT(", après le retour"), Model->Selected(), 1);
		Stick(0);
	};
	Lost(TEXT("manette débranchée"), []
		{ IPlatformInputDeviceMapper::Get().GetOnInputDeviceConnectionChange().Broadcast(EInputDeviceConnectionState::Disconnected, PLATFORMUSERID_NONE, INPUTDEVICEID_NONE); });
	Lost(TEXT("radio reconnue"), [&] { Fake->FakeDevice = EDroneUiDevice::Radio; });
	Lost(TEXT("clavier et manette pris par une autre fenêtre"), [&] { App.ClearKeyboardFocus(); });

	// La radio est aussi vue comme une manette par Unreal.
	Fake->FakeDevice = EDroneUiDevice::Radio;
	Wait(0.05);
	Model->Hover(0);
	App.ProcessKeyDownEvent(FKeyEvent(EKeys::Gamepad_DPad_Down, FModifierKeysState(), 0, false, 0, 0));
	Stick(-1);
	TestEqual(TEXT("radio vue comme une manette"), Model->Selected(), 0);
	Window->RequestDestroyWindow();
	App.Tick();
	return true;
}
#endif
