// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTestTools.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "EngineUtils.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "Misc/Paths.h"
#include "SDroneUi.h"

#if WITH_DEV_AUTOMATION_TESTS
/** Le vrai jeu, piloté par de vraies touches : scripts/unreal.sh essai-menus. */
namespace
{
/** Une étape : une action, puis une condition attendue. */
struct FStep
{
	FString Name;
	TFunction<void()> Do;
	TFunction<bool()> Until;
	double Seconds = 5;
};

/** Joue les étapes l'une après l'autre, une image à la fois. La première qui échoue arrête tout. */
class FPlaySteps : public IAutomationLatentCommand
{
public:
	FPlaySteps(FAutomationTestBase& InTest, TArray<FStep> InSteps) : Test(InTest), Steps(MoveTemp(InSteps)) {}
	virtual bool Update() override
	{
		if (Next >= Steps.Num())
		{
			return true;
		}
		const FStep& Step = Steps[Next];
		const double Now = FPlatformTime::Seconds();
		if (Since == 0)
		{
			Since = Now;
			if (Step.Do)
			{
				Step.Do();
			}
			return false;
		}
		if (!Step.Until || Step.Until())
		{
			UE_LOG(LogTemp, Display, TEXT("DRONEUI_JEU %s : %.1f s"), *Step.Name, Now - Since);
			Since = 0;
			++Next;
		}
		else if (Now - Since > Step.Seconds)
		{
			Test.AddError(TEXT("jamais arrivé : ") + Step.Name);
			return true;
		}
		return false;
	}

private:
	FAutomationTestBase& Test;
	TArray<FStep> Steps;
	int32 Next = 0;
	double Since = 0;
};

UWorld* World() { return GEngine->GameViewport->GetWorld(); }

APawn* Drone()
{
	const APlayerController* Player = GEngine->GetFirstLocalPlayerController(World());
	return Player ? Player->GetPawn() : nullptr;
}

FVector Place() { return Drone() ? Drone()->GetActorLocation() : FVector::ZeroVector; }

int32 Sceneries()
{
	int32 Count = 0;
	for (TActorIterator<AActor> It(World()); It; ++It)
	{
		Count += It->GetClass()->GetName() == TEXT("DroneGeneratedMap");
	}
	return Count;
}

void Key(const FKey& Which, bool bDown)
{
	const FKeyEvent Event(Which, FModifierKeysState(), 0, false, 0, 0);
	if (bDown)
	{
		FSlateApplication::Get().ProcessKeyDownEvent(Event);
	}
	else
	{
		FSlateApplication::Get().ProcessKeyUpEvent(Event);
	}
}

struct FScript
{
	FAutomationTestBase& Test;
	TArray<FStep> Steps;
	/** Trouvée quand elle a le clavier, au lancement. */
	TSharedRef<TSharedPtr<SDroneUi>> Ui = MakeShared<TSharedPtr<SDroneUi>>();

	void Open()
	{
		Steps.Add({ TEXT("menus ouverts, au clavier"), nullptr, [Ui = Ui]
			{
				const TSharedPtr<SWidget> Focused = FSlateApplication::Get().GetKeyboardFocusedWidget();
				if (Focused && Focused->GetType() == TEXT("SDroneUi"))
				{
					*Ui = StaticCastSharedPtr<SDroneUi>(Focused);
				}
				return Ui->IsValid();
			}, 20 });
	}
	void Press(std::initializer_list<FKey> Keys)
	{
		for (const FKey& Which : Keys)
		{
			Steps.Add({ Which.ToString(), [Which] { Key(Which, true); } });
			// Relâchée à une image suivante, comme un doigt.
			Steps.Add({ TEXT("relâche"), [Which] { Key(Which, false); } });
		}
	}
	void Check(const TCHAR* What, TFunction<bool(const FDroneUiModel&)> Right)
	{
		Steps.Add({ What, [this_ = &Test, Ui = Ui, What = FString(What), Right] { this_->TestTrue(What, Right(*(*Ui)->GetModel())); } });
	}
	void Reach(const TCHAR* What, EDroneUiScreen Screen, double Seconds = 5)
	{
		Steps.Add({ What, nullptr, [Ui = Ui, Screen] { return (*Ui)->GetModel()->Screen() == Screen; }, Seconds });
	}
	void Wait(double Seconds)
	{
		Steps.Add({ TEXT("attente"), nullptr, [End = MakeShared<double>(0), Seconds]
			{
				*End = *End > 0 ? *End : FPlatformTime::Seconds() + Seconds;
				return FPlatformTime::Seconds() > *End;
			}, Seconds + 1 });
	}
	void Photo(const TCHAR* Name)
	{
		// Fin de l'animation d'écran.
		Wait(0.4);
		Steps.Add({ Name, [this_ = &Test, Ui = Ui, Name = FString(Name)]
			{
				TArray<FColor> Pixels;
				FIntVector Size(0);
				this_->TestTrue(TEXT("image"), FSlateApplication::Get().TakeScreenshot(Ui->ToSharedRef(), Pixels, Size) && Size.X == 1920 && Size.Y == 1080);
				for (FColor& Color : Pixels)
				{
					Color.A = 255;
				}
				const FString File = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir()) / TEXT("travail/captures") / Name + TEXT(".png");
				this_->TestTrue(File, FImageUtils::SaveImageByExtension(*File, FImageView(Pixels.GetData(), Size.X, Size.Y, EGammaSpace::sRGB)));
			} });
	}
	/** Arme et monte au clavier. Betaflight refuse d'armer avant d'être prêt : recommencer toutes les 5 s. */
	void Climb(double Centimetres)
	{
		struct FTry
		{
			double Start = 0;
			double Ground = 0;
			int32 Phase = 0;
		};
		Steps.Add({ TEXT("décollage au clavier"), nullptr, [Try = MakeShared<FTry>(), Centimetres]
			{
				const double Now = FPlatformTime::Seconds();
				if (Try->Phase == 0)
				{
					Try->Ground = Place().Z;
					Try->Start = Now;
					Key(EKeys::Enter, true);
					Try->Phase = 1;
				}
				else if (Try->Phase == 1 && Now - Try->Start > 0.3)
				{
					Key(EKeys::Enter, false);
					Key(EKeys::PageUp, true);
					Try->Phase = 2;
				}
				const bool bUp = Place().Z - Try->Ground > Centimetres;
				if (Try->Phase == 2 && (bUp || Now - Try->Start > 5))
				{
					Key(EKeys::PageUp, false);
					Try->Phase = 3;
					if (!bUp)
					{
						Key(EKeys::Enter, true);
					}
				}
				else if (Try->Phase == 3 && !bUp && Now - Try->Start > 5.5)
				{
					Key(EKeys::Enter, false);
					Try->Phase = 0;
				}
				return bUp && Try->Phase == 3;
			}, 40 });
	}
	void Flight(const TCHAR* Name, double Centimetres)
	{
		Reach(Name, EDroneUiScreen::Flight, 30);
		Steps.Add({ TEXT("un seul décor, un drone"), [this_ = &Test] { this_->TestTrue(TEXT("un seul décor, un drone"), Sceneries() == 1 && Drone()); } });
		Climb(Centimetres);
	}
	void Leave()
	{
		Press({ EKeys::Escape });
		Reach(TEXT("pause"), EDroneUiScreen::Pause);
		Press({ EKeys::Down, EKeys::Down, EKeys::Enter });
		Reach(TEXT("retour au menu"), EDroneUiScreen::PreFlight);
		Steps.Add({ TEXT("ni drone, ni décor"), nullptr, [] { return !Drone() && Sceneries() == 0; } });
	}
};
}

DRONEUI_TEST(FDroneUiGameTest, "DroneUiJeu.Vols")

/** Deux vols, avec d'autres cartes et drones que ceux par défaut, sans relancer le jeu. */
bool FDroneUiGameTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.Check(TEXT("accueil réel"), [](const FDroneUiModel& M) { return M.Screen() == EDroneUiScreen::Home && M.Banner().IsEmpty() && M.Rows().Num() == 3 && M.Prefs().bNight; });
	S.Photo(TEXT("accueil-nuit"));
	S.Press({ EKeys::Enter, EKeys::Down });
	S.Photo(TEXT("carte-nuit"));
	S.Press({ EKeys::Right, EKeys::Down });
	S.Press({ EKeys::Gamepad_DPad_Right });
	S.Check(TEXT("autre carte au clavier, autre drone à la manette"), [](const FDroneUiModel& M) { return M.Choice().Map == TEXT("etherfpv.base/bando") && M.Choice().Drone == TEXT("etherfpv.base/reference-5inch-6s"); });
	S.Check(TEXT("non calé, non contrôlée"), [](const FDroneUiModel& M) { return M.Rows()[2].Value.Contains(TEXT("non calé")) && M.Rows()[1].Value.Contains(TEXT("non contrôlée")); });
	S.Photo(TEXT("drone-nuit"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down });
	S.Photo(TEXT("avant-vol-nuit"));
	// Thème jour, par les réglages.
	S.Press({ EKeys::Escape, EKeys::Down, EKeys::Enter, EKeys::Right });
	S.Photo(TEXT("reglages-jour"));
	S.Press({ EKeys::Escape, EKeys::Up });
	S.Photo(TEXT("accueil-jour"));
	S.Press({ EKeys::Enter });
	S.Photo(TEXT("avant-vol-jour"));
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up });
	S.Photo(TEXT("drone-jour"));
	S.Press({ EKeys::Up });
	S.Photo(TEXT("carte-jour"));
	S.Press({ EKeys::Escape, EKeys::Down, EKeys::Enter, EKeys::Left, EKeys::Escape, EKeys::Up, EKeys::Enter, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Check(TEXT("chargement"), [](const FDroneUiModel& M) { return M.IsLoading() || M.Screen() == EDroneUiScreen::Flight; });

	S.Flight(TEXT("premier vol"), 100);
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("pause"), EDroneUiScreen::Pause);
	S.Wait(0.3);
	const TSharedRef<FVector> Held = MakeShared<FVector>();
	S.Steps.Add({ TEXT("place tenue"), [Held] { *Held = Place(); } });
	// Un geste dans la pause ne commande pas le drone.
	S.Press({ EKeys::Down, EKeys::Up });
	S.Photo(TEXT("pause-nuit"));
	S.Steps.Add({ TEXT("drone arrêté pendant la pause"), [this, Held] { TestEqual(TEXT("place pendant la pause"), Place(), *Held, 0.1); } });
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("reprise"), EDroneUiScreen::Flight);
	S.Steps.Add({ TEXT("le vol continue"), nullptr, [Held] { return FVector::Dist(Place(), *Held) > 5; } });
	S.Leave();

	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Right, EKeys::Down, EKeys::Right, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Flight(TEXT("second vol"), 30);
	S.Leave();
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("accueil"), EDroneUiScreen::Home);
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameMissingTest, "DroneUiJeu.Manquant")

/** Relancé avec une carte enregistrée qui n'existe plus : elle bloque le vol sans être remplacée. */
bool FDroneUiGameMissingTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.Press({ EKeys::Enter, EKeys::Down });
	S.Check(TEXT("carte manquante, drone retrouvé"), [](const FDroneUiModel& M)
		{ return M.Choice().Map == TEXT("etherfpv.base/disparue") && M.Rows()[1].Value.Contains(TEXT("manquant")) && M.Choice().Drone == TEXT("etherfpv.base/whoop-65-1s"); });
	S.Photo(TEXT("carte-manquante-nuit"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Check(TEXT("aucun vol"), [](const FDroneUiModel& M) { return !M.IsLoading() && M.Screen() == EDroneUiScreen::PreFlight && M.Verdict().Detail.Contains(TEXT("etherfpv.base/disparue")); });
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameCrashTest, "DroneUiJeu.Panne")

/** Betaflight meurt en vol : retour au menu avec la raison, puis un nouveau vol. */
bool FDroneUiGameCrashTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.Press({ EKeys::Enter, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("en vol"), EDroneUiScreen::Flight, 30);
	S.Wait(3);
	S.Steps.Add({ TEXT("Betaflight tué"), [this]
		{
			int32 Killed = 0;
			FPlatformProcess::FProcEnumerator All;
			while (All.MoveNext())
			{
				// Seulement celui de ce jeu : d'autres peuvent voler sur la machine.
				const FPlatformProcess::FProcEnumInfo One = All.GetCurrent();
				if (One.GetParentPID() == FPlatformProcess::GetCurrentProcessId() && One.GetName().StartsWith(TEXT("betaflight")))
				{
					FProcHandle Handle = FPlatformProcess::OpenProcess(One.GetPID());
					FPlatformProcess::TerminateProc(Handle);
					++Killed;
				}
			}
			TestEqual(TEXT("un seul Betaflight"), Killed, 1);
		} });
	S.Reach(TEXT("retour au menu"), EDroneUiScreen::PreFlight, 10);
	S.Check(TEXT("raison montrée"), [](const FDroneUiModel& M) { return M.Verdict().Detail.Contains(TEXT("Betaflight")); });
	S.Photo(TEXT("vol-arrete-nuit"));
	S.Press({ EKeys::Enter });
	S.Flight(TEXT("nouveau vol"), 50);
	S.Leave();
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}
#endif
