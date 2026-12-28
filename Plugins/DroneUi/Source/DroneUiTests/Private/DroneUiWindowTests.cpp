// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Le vrai jeu, quitté pendant l'essai d'une taille de fenêtre puis relancé : scripts/ui.sh fenetre. */
#include "DroneUiTestTools.h"
#include "Engine/Engine.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/GameUserSettings.h"
#include "HAL/PlatformTime.h"
#include "SDroneUi.h"
#include "UnrealEngine.h"

#if WITH_DEV_AUTOMATION_TESTS
namespace
{
/** Celle du fichier d'Unreal au premier lancement. */
const FIntPoint FirstSize(1280, 720);

/** Laisse le temps à la fenêtre de changer, puis compare sa taille à celle du premier lancement. */
class FCheckSize : public IAutomationLatentCommand
{
public:
	FCheckSize(FAutomationTestBase& InTest, bool bInSame) : Test(InTest), bSame(bInSame) {}
	virtual bool Update() override
	{
		if (FPlatformTime::Seconds() - Start < 3)
		{
			return false;
		}
		UE_LOG(LogTemp, Display, TEXT("DRONEUI_FENETRE %dx%d"), GSystemResolution.ResX, GSystemResolution.ResY);
		Test.TestEqual(TEXT("taille du premier lancement"), FIntPoint(GSystemResolution.ResX, GSystemResolution.ResY) == FirstSize, bSame);
		if (!bSame)
		{
			// Ce que fait Unreal quand le jeu se ferme ; l'arrêt des essais automatiques, lui, coupe avant.
			GEngine->GetGameUserSettings()->SaveSettings();
		}
		return true;
	}

private:
	FAutomationTestBase& Test;
	bool bSame;
	double Start = FPlatformTime::Seconds();
};
}

DRONEUI_TEST(FDroneUiWindowLeftTest, "DroneUiJeu.FenetreQuittee")

/** Finit pendant les 15 s : le jeu se ferme alors sans validation. */
bool FDroneUiWindowLeftTest::RunTest(const FString&)
{
	FSlateApplication& App = FSlateApplication::Get();
	const TSharedPtr<SWidget> Ui = App.GetKeyboardFocusedWidget();
	if (!TestTrue(TEXT("les menus ont le clavier"), Ui.IsValid() && Ui->GetType() == TEXT("SDroneUi")))
	{
		return false;
	}
	auto Press = [&](const FKey& Key, int32 Times = 1)
	{
		for (int32 i = 0; i < Times; ++i)
		{
			App.ProcessKeyDownEvent(FKeyEvent(Key, FModifierKeysState(), 0, false, 0, 0));
			App.ProcessKeyUpEvent(FKeyEvent(Key, FModifierKeysState(), 0, false, 0, 0));
		}
	};
	// Accueil, Réglages, Image. Par son nom : l'accueil gagne des lignes.
	const FDroneUiModel& M = *StaticCastSharedPtr<SDroneUi>(Ui)->GetModel();
	const int32 Settings = M.Rows().IndexOfByPredicate([](const FDroneUiModel::FRow& Row) { return Row.Label == TEXT("Réglages"); });
	if (!TestTrue(TEXT("Réglages sous la première ligne de l'accueil"), Settings > 0 && M.Selected() == 0))
	{
		return false;
	}
	Press(EKeys::Down, Settings);
	Press(EKeys::Enter);
	TestTrue(TEXT("écran des réglages"), M.Screen() == EDroneUiScreen::Settings);
	Press(EKeys::Down, DroneUiSettings + (int32)EDroneUiScreen::Image - (int32)EDroneUiScreen::Controls);
	Press(EKeys::Enter);
	// Une autre définition, à l'essai.
	Press(EKeys::Down);
	Press(EKeys::Right);
	Press(EKeys::Down);
	Press(EKeys::Enter);
	ADD_LATENT_AUTOMATION_COMMAND(FCheckSize(*this, false));
	return true;
}

DRONEUI_TEST(FDroneUiWindowBackTest, "DroneUiJeu.FenetreRevenue")

bool FDroneUiWindowBackTest::RunTest(const FString&)
{
	ADD_LATENT_AUTOMATION_COMMAND(FCheckSize(*this, true));
	return true;
}
#endif
