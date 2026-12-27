// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiFakeBackend.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "GameFramework/PlayerController.h"
#include "Interfaces/IPluginManager.h"
#include "Misc/CommandLine.h"
#include "Misc/CoreDelegates.h"
#include "Modules/ModuleManager.h"
#include "SDroneUi.h"

/** `-DroneUiDemo` : ouvre les menus avec le faux simulateur. */
class FDroneUiModule : public IModuleInterface
{
	class FDemoBackend : public FDroneUiFakeBackend
	{
		virtual void Quit() override { FPlatformMisc::RequestExit(false); }
	};

	virtual void StartupModule() override
	{
		if (FParse::Param(FCommandLine::Get(), TEXT("DroneUiDemo")))
		{
			FCoreDelegates::OnFEngineLoopInitComplete.AddRaw(this, &FDroneUiModule::Open);
		}
	}
	virtual void ShutdownModule() override { FCoreDelegates::OnFEngineLoopInitComplete.RemoveAll(this); }

	void Open()
	{
		if (!GEngine || !GEngine->GameViewport)
		{
			return;
		}
		FDroneUiSettings Settings;
		// Nuit par défaut (choix de l'utilisateur) ; le jour reste disponible.
		Settings.bNight = !FParse::Param(FCommandLine::Get(), TEXT("DroneUiJour"));
		float TextScale = 1;
		FParse::Value(FCommandLine::Get(), TEXT("DroneUiTexte="), TextScale);
		Settings.TextScale = FMath::Clamp(TextScale, 1.f, 1.5f);
		FString Language = TEXT("fr");
		FParse::Value(FCommandLine::Get(), TEXT("DroneUiLangue="), Language);
		FDroneUiTexts Texts;
		Texts.Load(IPluginManager::Get().FindPlugin(TEXT("DroneUi"))->GetBaseDir() / TEXT("Resources/Textes") / FPaths::GetCleanFilename(Language) + TEXT(".json"));

		const TSharedRef<FDemoBackend> Backend = MakeShared<FDemoBackend>();
		// Pas de vraie radio dans la démonstration : une manette lue par Unreal doit répondre.
		Backend->FakeDevice = EDroneUiDevice::Gamepad;
		const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, MakeShared<FDroneUiModel>(Backend, MoveTemp(Texts))).Settings(Settings);
		GEngine->GameViewport->AddViewportWidgetContent(Ui);
		if (APlayerController* Player = GEngine->GetFirstLocalPlayerController(GEngine->GameViewport->GetWorld()))
		{
			Player->SetInputMode(FInputModeUIOnly().SetWidgetToFocus(Ui));
			Player->bShowMouseCursor = true;
		}
	}
};

IMPLEMENT_MODULE(FDroneUiModule, DroneUi);
