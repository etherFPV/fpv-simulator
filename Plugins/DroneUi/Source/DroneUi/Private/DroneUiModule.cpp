// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Containers/Ticker.h"
#include "DroneTestOptions.h"
#include "DroneUiFakeBackend.h"
#include "DroneUiSimBackend.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/GameViewportClient.h"
#include "Framework/Application/IInputProcessor.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/PlayerController.h"
#include "Interfaces/IPluginManager.h"
#include "Misc/CommandLine.h"
#include "Misc/CoreDelegates.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"
#include "SDroneUi.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUi, Log, All);

/** Une touche encore tenue quand les commandes changent de main n'agit pas : ni sur le vol, ni sur le menu. Unreal prend sinon sa répétition pour un appui. */
class FDroneUiNoRepeat : public IInputProcessor
{
	virtual bool HandleKeyDownEvent(FSlateApplication&, const FKeyEvent& Event) override
	{
		static const FKey Once[] = { EKeys::Enter, EKeys::Escape, EKeys::P, EKeys::BackSpace, EKeys::Gamepad_FaceButton_Bottom, EKeys::Gamepad_FaceButton_Right, EKeys::Gamepad_Special_Right };
		return Event.IsRepeat() && MakeArrayView(Once).Contains(Event.GetKey());
	}
	virtual void Tick(const float, FSlateApplication&, TSharedRef<ICursor>) override {}
};

/** Ouvre les menus au lancement du jeu, sauf si une option demande un vol direct. `-DroneUiDemo` : avec le faux simulateur. */
class FDroneUiModule : public IModuleInterface
{
	class FDemoBackend : public FDroneUiFakeBackend
	{
		virtual void Quit() override { FPlatformMisc::RequestExit(false); }
	};

	virtual void StartupModule() override { FCoreDelegates::OnFEngineLoopInitComplete.AddRaw(this, &FDroneUiModule::Open); }
	virtual void ShutdownModule() override
	{
		FCoreDelegates::OnFEngineLoopInitComplete.RemoveAll(this);
		FTSTicker::RemoveTicker(Ticker);
	}

	static FDroneUiTexts LoadTexts(const FString& Language)
	{
		// Ici passe tout choix de langue, au démarrage comme dans les réglages. Aussi « extensions.en ».
		DroneSim::SetEnglish(Language.EndsWith(TEXT("en")));
		FDroneUiTexts Texts;
		Texts.Load(IPluginManager::Get().FindPlugin(TEXT("DroneUi"))->GetBaseDir() / TEXT("Resources/Textes") / Language + TEXT(".json"));
		return Texts;
	}

	void Open()
	{
		if (!GEngine || !GEngine->GameViewport)
		{
			return;
		}
		const bool bDemo = DRONE_TEST_FLAG("DroneUiDemo");
		IDroneSimFlight* Sim = IDroneSimFlight::Get(GEngine->GameViewport->GetGameInstance());
		if (!bDemo && !(Sim && Sim->IsMenu()))
		{
			return;
		}
		FDroneUiSettings Settings;
		float TextScale = 1;
		FParse::Value(FCommandLine::Get(), TEXT("DroneUiTexte="), TextScale);
		Settings.TextScale = FMath::Clamp(TextScale, 1.f, 1.5f);

		// La démonstration ne touche pas aux réglages du pilote.
		const FString File = bDemo ? FString() : Sim->GetSettingsFolder() / TEXT("interface.toml");
		FDroneUiPrefs Prefs;
		const FDroneUiPrefs::EFile Found = bDemo ? FDroneUiPrefs::EFile::Good : Prefs.Load(File);
		if (FParse::Param(FCommandLine::Get(), TEXT("DroneUiJour")))
		{
			Prefs.bNight = false;
		}
		FString Language;
		if (FParse::Value(FCommandLine::Get(), TEXT("DroneUiLangue="), Language))
		{
			Prefs.Language = Language == TEXT("en") ? TEXT("en") : TEXT("fr");
		}

		TSharedPtr<IDroneUiBackend> Backend;
		if (bDemo)
		{
			const TSharedRef<FDemoBackend> Demo = MakeShared<FDemoBackend>();
			// Pas de vraie radio dans la démonstration : une manette lue par Unreal doit répondre.
			Demo->FakeDevice = EDroneUiDevice::Gamepad;
			Backend = Demo;
		}
		else
		{
			Real = MakeShared<FDroneUiSimBackend>(*Sim);
			Backend = Real;
		}
		const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(Backend.ToSharedRef(), LoadTexts(Prefs.Language), Prefs);
		Model->LoadTexts = &FDroneUiModule::LoadTexts;
		if (Found != FDroneUiPrefs::EFile::Good)
		{
			UE_LOG(LogDroneUi, Warning, TEXT("DRONEUI_REGLAGES illisibles : %s"), *File);
			Model->Notify({ Found == FDroneUiPrefs::EFile::SetAside ? TEXT("reglages.abime") : TEXT("reglages.bloque"), {} });
		}
		if (!bDemo && !Sim->GetLeftover().IsEmpty())
		{
			Model->Notify({ TEXT("refus.texte"), { { TEXT("texte"), DroneUiShortName(Sim->GetLeftover(), 160) } } });
		}
		if (!bDemo && Found != FDroneUiPrefs::EFile::Locked)
		{
			Model->OnPrefs = [File](const FDroneUiPrefs& Now)
			{
				// Hors du journal : Shipping ne calcule pas ce qu'on y écrit.
				const bool bSaved = DroneSim::SaveFile(File, Now.Write());
				UE_CLOG(!bSaved, LogDroneUi, Warning, TEXT("DRONEUI_REGLAGES non enregistrés : %s"), *File);
				return bSaved;
			};
		}
		const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model).Settings(Settings);
		GEngine->GameViewport->AddViewportWidgetContent(Ui);
		if (Real)
		{
			Real->ShareInput(Ui);
			FSlateApplication::Get().RegisterInputPreProcessor(MakeShared<FDroneUiNoRepeat>());
			Ticker = FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([this, Weak = TWeakPtr<SDroneUi>(Ui)](float)
				{
					const TSharedPtr<SDroneUi> Shown = Weak.Pin();
					if (Shown)
					{
						Real->ShareInput(Shown.ToSharedRef());
					}
					return Shown.IsValid();
				}));
		}
		else if (APlayerController* Player = GEngine->GetFirstLocalPlayerController(GEngine->GameViewport->GetWorld()))
		{
			Player->SetInputMode(FInputModeUIOnly().SetWidgetToFocus(Ui));
			Player->bShowMouseCursor = true;
		}
	}

	TSharedPtr<FDroneUiSimBackend> Real;
	FTSTicker::FDelegateHandle Ticker;
};

IMPLEMENT_MODULE(FDroneUiModule, DroneUi);
