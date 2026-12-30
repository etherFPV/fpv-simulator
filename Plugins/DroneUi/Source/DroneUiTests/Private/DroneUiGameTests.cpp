// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiExtensions.h"
#include "DroneUiTestTools.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "EngineUtils.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "HAL/FileManager.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/OutputDevice.h"
#include "Misc/OutputDeviceRedirector.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "SDroneUi.h"
#include "SocketSubsystem.h"
#include "Sockets.h"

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

/** Plus longue attente entre deux images depuis la dernière remise à zéro. */
double LastFrame = 0, LongestFrame = 0;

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
		LongestFrame = FMath::Max(LongestFrame, LastFrame > 0 ? Now - LastFrame : 0);
		LastFrame = Now;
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

/** Le logiciel Betaflight, vu du port : une connexion, puis des messages MSP. */
struct FRealApp
{
	FUniqueSocket Line;

	bool Connect()
	{
		ISocketSubsystem* All = ISocketSubsystem::Get(PLATFORM_SOCKETSUBSYSTEM);
		const TSharedRef<FInternetAddr> To = All->CreateInternetAddr();
		bool bValid = false;
		To->SetIp(TEXT("127.0.0.1"), bValid);
		To->SetPort(5761);
		Line = All->CreateUniqueSocket(NAME_Stream, TEXT("Logiciel"));
		return bValid && Line && Line->Connect(*To);
	}
	/** Contenu de la réponse ; vide si rien ne répond. */
	TArray<uint8> Ask(uint8 What, const ANSICHAR* Text = "")
	{
		TArray<uint8> Out = { '$', 'M', '<', (uint8)FCStringAnsi::Strlen(Text), What };
		Out.Append(reinterpret_cast<const uint8*>(Text), Out[3]);
		uint8 Sum = 0;
		for (int32 i = 3; i < Out.Num(); ++i)
		{
			Sum ^= Out[i];
		}
		Out.Add(Sum);
		uint8 Answer[260] = {};
		int32 Done = 0, Got = 0;
		if (!Line || !Line->Send(Out.GetData(), Out.Num(), Done))
		{
			return {};
		}
		while ((Got < 6 || Got < 6 + Answer[3]) && Line->Wait(ESocketWaitConditions::WaitForRead, FTimespan::FromSeconds(2)) && Line->Recv(Answer + Got, sizeof Answer - Got, Done) && Done > 0)
		{
			Got += Done;
		}
		return Got >= 6 && Answer[2] == '>' && Answer[4] == What ? TArray<uint8>(Answer + 5, Answer[3]) : TArray<uint8>();
	}
};

void Key(const FKey& Which, bool bDown, bool bRepeat = false)
{
	const FKeyEvent Event(Which, FModifierKeysState(), 0, bRepeat, 0, 0);
	if (bDown)
	{
		FSlateApplication::Get().ProcessKeyDownEvent(Event);
	}
	else
	{
		FSlateApplication::Get().ProcessKeyUpEvent(Event);
	}
}

/** La même manette virtuelle pour Unreal et pour le simulateur : `manette`, de drone-radio. */
void Pad(const TCHAR* Kind, int32 Code, int32 Value)
{
	FString File;
	FParse::Value(FCommandLine::Get(), TEXT("DroneManette="), File);
	FFileHelper::SaveStringToFile(FString::Printf(TEXT("%s %d %d\n"), Kind, Code, Value), *File, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM, &IFileManager::Get(), FILEWRITE_Append);
}
// Codes Linux d'une DualSense. Gaz : 0 en haut, 128 au repos.
constexpr int32 Cross = 0x130, Circle = 0x131, Triangle = 0x133, Shoulder = 0x136, OtherShoulder = 0x137, LeftStick = 0x13d, Options = 0x13b, ThrottleAxis = 1, RollAxis = 3, HatY = 17;
/** Décompte de 3 s avant la reprise, et un peu de marge pour la vérifier des deux côtés. */
constexpr double Countdown = 3, Early = 2.2;

struct FScript
{
	FAutomationTestBase& Test;
	TArray<FStep> Steps;
	/** Trouvée quand elle a le clavier, au lancement. */
	TSharedRef<TSharedPtr<SDroneUi>> Ui = MakeShared<TSharedPtr<SDroneUi>>();

	void Open()
	{
		// Tapé dans la console d'un jeu déjà ouvert, l'essai changerait les réglages du joueur : il s'arrête là.
		Steps.Add({ TEXT("dossiers d'essai, pas ceux du joueur"), nullptr, [] { return DroneUiIsIsolated(FCommandLine::Get()); }, 0 });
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
	/** Flèche droite, sur la ligne choisie, jusqu'à cette valeur. */
	void Pick(const TCHAR* Id, TFunction<FString(const FDroneUiChoice&)> Value)
	{
		Steps.Add({ Id, nullptr, [Ui = Ui, Id = FString(Id), Value, bDown = MakeShared<bool>(false)]
			{
				if (!*bDown && Value((*Ui)->GetModel()->Choice()) == Id)
				{
					return true;
				}
				*bDown = !*bDown;
				Key(EKeys::Right, *bDown);
				return false;
			} });
	}
	void Tap(std::initializer_list<int32> Buttons)
	{
		for (const int32 Button : Buttons)
		{
			Steps.Add({ TEXT("bouton"), [Button] { Pad(TEXT("bouton"), Button, 1); } });
			Wait(0.1);
			Steps.Add({ TEXT("relâche"), [Button] { Pad(TEXT("bouton"), Button, 0); } });
			Wait(0.1);
		}
	}
	void Axis(int32 Code, int32 Value)
	{
		Steps.Add({ TEXT("axe"), [Code, Value] { Pad(TEXT("axe"), Code, Value); } });
		Wait(0.1);
	}
	void Down(int32 Times)
	{
		for (int32 i = 0; i < Times; ++i)
		{
			Axis(HatY, 1);
			Axis(HatY, 0);
		}
	}
	/** Le drone ne bouge pas pendant ce temps. */
	void Still(const TCHAR* What, double Seconds)
	{
		const TSharedRef<FVector> At = MakeShared<FVector>();
		Steps.Add({ TEXT("place"), [At] { *At = Place(); } });
		Wait(Seconds);
		Steps.Add({ What, [this_ = &Test, At, What = FString(What)] { this_->TestEqual(What, Place(), *At, 1.0); } });
	}
	/** Le drone est monté d'autant après ce temps. */
	void Rises(const TCHAR* What, double Seconds, double Centimetres)
	{
		const TSharedRef<FVector> At = MakeShared<FVector>();
		Steps.Add({ TEXT("place"), [At] { *At = Place(); } });
		Wait(Seconds);
		Steps.Add({ What, [this_ = &Test, At, Centimetres, What = FString(What)] { this_->TestTrue(FString::Printf(TEXT("%s : %.0f cm"), *What, Place().Z - At->Z), Place().Z - At->Z > Centimetres); } });
	}
	void Check(const TCHAR* What, TFunction<bool(const FDroneUiModel&)> Right)
	{
		Steps.Add({ What, [this_ = &Test, Ui = Ui, What = FString(What), Right] { this_->TestTrue(What, Right(*(*Ui)->GetModel())); } });
	}
	/** Le vol s'est arrêté sur le menu de pause, qui dit pourquoi. */
	void Lost(const TCHAR* What)
	{
		Steps.Add({ What, nullptr, [Ui = Ui]
			{
				const FDroneUiModel& M = *(*Ui)->GetModel();
				return M.Screen() == EDroneUiScreen::Pause && M.Subtitle().Contains(TEXT("Manette débranchée"));
			} });
	}
	void Plug(bool bIn)
	{
		Steps.Add({ TEXT("branchement"), [bIn] { Pad(TEXT("branchee"), bIn, 0); } });
		// Le simulateur et Unreal la retrouvent chacun de leur côté.
		Wait(2);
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
	/** Une ligne de l'accueil par son nom : il en gagne souvent. */
	void AtHome(const TCHAR* Label) { AtLine(EDroneUiScreen::Home, Label); }
	/** De « Ton drone » à « Avant le vol ». */
	void FlyNow()
	{
		AtLine(EDroneUiScreen::Hangar, TEXT("Voler maintenant"));
		Press({ EKeys::Enter });
		Reach(TEXT("avant le vol"), EDroneUiScreen::PreFlight);
	}
	/** De l'accueil à « Avant le vol ». */
	void PreFlight()
	{
		AtHome(TEXT("Voler"));
		Press({ EKeys::Enter });
		FlyNow();
	}
	/** L'écran garde sa ligne d'une visite à l'autre : la chercher par son nom. */
	void AtLine(EDroneUiScreen Screen, const TCHAR* Label)
	{
		Steps.Add({ FString(TEXT("ligne ")) + Label, nullptr, [Ui = Ui, Screen, Label = FString(Label)]
			{
				const FDroneUiModel& M = *(*Ui)->GetModel();
				const int32 At = M.Rows().IndexOfByPredicate([&](const FDroneUiModel::FRow& Row) { return Row.Label == Label; });
				if (M.Screen() != Screen || M.Extensions() || At == INDEX_NONE || M.Selected() == At)
				{
					return M.Screen() == Screen && !M.Extensions() && At != INDEX_NONE;
				}
				const FKey Which = M.Selected() < At ? EKeys::Down : EKeys::Up;
				Key(Which, true);
				Key(Which, false);
				return false;
			} });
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
	S.Check(TEXT("accueil réel"), [](const FDroneUiModel& M) { return M.Screen() == EDroneUiScreen::Home && M.Banner().IsEmpty() && M.Rows().Num() == 7 && M.Prefs().bNight; });
	S.Photo(TEXT("accueil-nuit"));
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("ton drone"), EDroneUiScreen::Hangar);
	S.Photo(TEXT("ton-drone-nuit"));
	S.Press({ EKeys::Gamepad_DPad_Right });
	S.Photo(TEXT("ton-drone-autre-nuit"));
	S.FlyNow();
	S.Press({ EKeys::Down });
	S.Photo(TEXT("carte-nuit"));
	S.Press({ EKeys::Right, EKeys::Down });
	S.Check(TEXT("autre carte au clavier, autre drone à la manette"), [](const FDroneUiModel& M) { return M.Choice().Map == TEXT("etherfpv.base/bando") && M.Choice().Drone == TEXT("etherfpv.base/reference-5inch-6s"); });
	S.Check(TEXT("non calé, non contrôlée"), [](const FDroneUiModel& M) { return M.Rows()[2].Value.Contains(TEXT("non calé")) && M.Rows()[1].Value.Contains(TEXT("non contrôlée")); });
	S.Photo(TEXT("drone-nuit"));
	S.Press({ EKeys::Down, EKeys::Right, EKeys::Right });
	S.Check(TEXT("dix météos, turbulence non calée"), [](const FDroneUiModel& M) { return M.Choice().Weather == TEXT("etherfpv.base/venteux") && M.Rows()[3].Count == TEXT("3 sur 10") && M.Rows()[3].Value.Contains(TEXT("non calée")); });
	S.Photo(TEXT("meteo-nuit"));
	S.Press({ EKeys::Down });
	S.Check(TEXT("contre-la-montre d'abord, non classé dans le vent"), [](const FDroneUiModel& M) { return M.Choice().Mode == EDroneUiMode::TimeTrial && M.Verdict().Name == TEXT("Non classé") && M.Verdict().Detail.Contains(TEXT("vent")); });
	S.Photo(TEXT("mode-chrono-nuit"));
	S.Press({ EKeys::Right });
	S.Check(TEXT("vol libre"), [](const FDroneUiModel& M) { return M.Choice().Mode == EDroneUiMode::Free && M.Verdict().Name == TEXT("Vol libre"); });
	S.Press({ EKeys::Down, EKeys::Down });
	S.Check(TEXT("bando couvert par défaut, soir en variante"), [](const FDroneUiModel& M) { return M.Selected() == (int32)EDroneUiRow::Look && M.Look() == TEXT("overcast") && M.Rows()[M.Selected()].Count == TEXT("1 sur 3"); });
	S.Photo(TEXT("ambiance-nuit"));
	S.Press({ EKeys::Down });
	S.Photo(TEXT("avant-vol-nuit"));
	// Thème jour, par les réglages.
	S.Press({ EKeys::Escape, EKeys::Escape });
	S.AtHome(TEXT("Réglages"));
	S.Press({ EKeys::Enter, EKeys::Right });
	S.Photo(TEXT("reglages-jour"));
	S.Press({ EKeys::Escape });
	S.AtHome(TEXT("Voler"));
	S.Photo(TEXT("accueil-jour"));
	S.Press({ EKeys::Enter });
	S.Photo(TEXT("ton-drone-jour"));
	S.FlyNow();
	S.Photo(TEXT("avant-vol-jour"));
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Left });
	S.Photo(TEXT("mode-chrono-jour"));
	S.Press({ EKeys::Right, EKeys::Up });
	S.Photo(TEXT("meteo-jour"));
	S.Press({ EKeys::Up });
	S.Photo(TEXT("drone-jour"));
	S.Press({ EKeys::Up });
	S.Photo(TEXT("carte-jour"));
	S.Press({ EKeys::Escape, EKeys::Escape });
	S.AtHome(TEXT("Réglages"));
	S.Press({ EKeys::Enter, EKeys::Left, EKeys::Escape });
	S.PreFlight();
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Check(TEXT("chargement"), [](const FDroneUiModel& M) { return M.IsLoading() || M.Screen() == EDroneUiScreen::Flight; });

	S.Reach(TEXT("premières images"), EDroneUiScreen::Flight, 30);
	S.Photo(TEXT("premieres-images"));
	S.Flight(TEXT("premier vol"), 100);
	S.Press({ EKeys::P });
	S.Reach(TEXT("pause par P"), EDroneUiScreen::Pause);
	S.Wait(0.3);
	const TSharedRef<FVector> Held = MakeShared<FVector>();
	S.Steps.Add({ TEXT("place tenue"), [Held] { *Held = Place(); } });
	// Un geste dans la pause ne commande pas le drone.
	S.Press({ EKeys::Down, EKeys::Up });
	S.Photo(TEXT("pause-nuit"));
	S.Steps.Add({ TEXT("drone arrêté pendant la pause"), [this, Held] { TestEqual(TEXT("place pendant la pause"), Place(), *Held, 0.1); } });
	// Entrée tenue sur « Reprendre » : elle se répète, sans couper les moteurs.
	S.Steps.Add({ TEXT("Entrée tenue"), [] { Key(EKeys::Enter, true); } });
	S.Reach(TEXT("reprise"), EDroneUiScreen::Flight);
	S.Still(TEXT("arrêté pendant le décompte"), Early);
	S.Photo(TEXT("reprise-decompte-nuit"));
	for (int32 i = 0; i < 5; ++i)
	{
		S.Wait(0.05);
		S.Steps.Add({ TEXT("répétition"), [] { Key(EKeys::Enter, true, true); } });
	}
	S.Wait(Countdown - Early);
	S.Rises(TEXT("moteurs toujours en marche"), 1.5, 200);
	S.Steps.Add({ TEXT("relâche"), [] { Key(EKeys::Enter, false); } });
	// « Réapparaître » au clavier baisse aussi l'interrupteur. Levé, voir `essai-recommencer`.
	S.Press({ EKeys::P });
	S.Reach(TEXT("pause avant de réapparaître"), EDroneUiScreen::Pause);
	S.Press({ EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("réapparaître"), EDroneUiScreen::Flight);
	S.Wait(4);
	S.Still(TEXT("désarmé au départ"), 3);
	S.Photo(TEXT("reapparu-nuit"));
	S.Leave();

	// Le petit drone, pour la première pièce.
	S.Press({ EKeys::Escape });
	S.AtLine(EDroneUiScreen::Hangar, TEXT("Drone"));
	S.Pick(TEXT("etherfpv.base/whoop-65-1s"), [](const FDroneUiChoice& C) { return C.Drone; });
	S.FlyNow();
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Right, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Left, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Flight(TEXT("second vol, en contre-la-montre"), 30);
	S.Photo(TEXT("vol-chrono"));
	S.Leave();
	S.Press({ EKeys::Escape, EKeys::Escape });
	S.Reach(TEXT("accueil"), EDroneUiScreen::Home);
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameWorldsTest, "DroneUiJeu.Mondes")

/** Un vol sur Mars, puis un sur Titan, choisis dans les menus sans relancer le jeu. */
bool FDroneUiGameWorldsTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.PreFlight();
	auto World = [](const FDroneUiChoice& C) { return C.World; };
	auto Drone = [](const FDroneUiChoice& C) { return C.Drone; };
	auto Sky = [](const FDroneUiChoice& C) { return C.Weather; };
	S.Pick(TEXT("etherfpv.base/mars"), World);
	S.Check(TEXT("drone de la Terre refusé, drone martien conseillé"), [](const FDroneUiModel& M) { return M.Verdict().Name == TEXT("Vol impossible") && M.Verdict().Detail.Contains(TEXT("Drone martien 5 kg")); });
	S.Photo(TEXT("monde-mars"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Enter });
	S.AtLine(EDroneUiScreen::Hangar, TEXT("Drone"));
	S.Pick(TEXT("etherfpv.base/mars-5kg"), Drone);
	S.Photo(TEXT("ton-drone-mars"));
	S.FlyNow();
	S.Check(TEXT("Mars accepté"), [](const FDroneUiModel& M) { return M.Verdict().Name != TEXT("Vol impossible"); });
	// Son vent souffle, mais aucune eau ne tombe hors de la Terre : scripts/unreal.sh le contrôle.
	S.Press({ EKeys::Down });
	S.Pick(TEXT("etherfpv.base/pluie"), Sky);
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Flight(TEXT("vol sur Mars"), 100);
	S.Photo(TEXT("vol-mars"));
	S.Leave();
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Up });
	S.Pick(TEXT("etherfpv.base/calme"), Sky);
	S.Press({ EKeys::Up, EKeys::Enter });
	S.AtLine(EDroneUiScreen::Hangar, TEXT("Drone"));
	S.Pick(TEXT("etherfpv.base/5inch-6s"), Drone);
	S.FlyNow();
	S.Check(TEXT("drone de la Terre : retour sur Terre"), [](const FDroneUiModel& M) { return M.Choice().World.IsEmpty(); });
	S.Press({ EKeys::Up, EKeys::Up });
	S.Pick(TEXT("etherfpv.base/titan"), World);
	S.Photo(TEXT("monde-titan"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Flight(TEXT("vol sur Titan"), 100);
	S.Photo(TEXT("vol-titan"));
	S.Leave();
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameMissingTest, "DroneUiJeu.Manquant")

/** Relancé avec une carte enregistrée qui n'existe plus : elle bloque le vol sans être remplacée. */
bool FDroneUiGameMissingTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.PreFlight();
	S.Press({ EKeys::Down });
	S.Check(TEXT("carte manquante, drone retrouvé"), [](const FDroneUiModel& M)
		{ return M.Choice().Map == TEXT("etherfpv.base/disparue") && M.Rows()[1].Value.Contains(TEXT("manquant")) && M.Choice().Drone == TEXT("etherfpv.base/whoop-65-1s"); });
	S.Photo(TEXT("carte-manquante-nuit"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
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
	S.PreFlight();
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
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

DRONEUI_TEST(FDroneUiGamePadTest, "DroneUiJeu.Manette")

/** Tout à la manette, lue à la fois par Unreal et par le simulateur : menus, vol, pause, reprise, réapparition, retour. */
bool FDroneUiGamePadTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.Tap({ Cross });
	S.Reach(TEXT("ton drone"), EDroneUiScreen::Hangar);
	S.Down((int32)EDroneUiHangar::Fly);
	S.Tap({ Cross });
	S.Reach(TEXT("avant-vol à la manette"), EDroneUiScreen::PreFlight);
	S.Down(DroneUiChoiceRows);
	S.Tap({ Cross });
	S.Reach(TEXT("en vol"), EDroneUiScreen::Flight, 30);
	// Betaflight refuse d'armer avant d'être prêt.
	S.Wait(9);
	S.Tap({ Triangle });
	S.Axis(ThrottleAxis, 70);
	S.Rises(TEXT("décollage à la manette"), 2, 50);
	S.Tap({ Options });
	S.Reach(TEXT("pause par Options"), EDroneUiScreen::Pause);
	S.Axis(ThrottleAxis, 128);
	S.Steps.Add({ TEXT("Croix tenue"), [] { Pad(TEXT("bouton"), Cross, 1); } });
	S.Reach(TEXT("reprise demandée"), EDroneUiScreen::Flight);
	S.Still(TEXT("arrêté tant que les gaz ne sont pas remis"), 1.5);
	S.Photo(TEXT("reprise-gaz-nuit"));
	S.Steps.Add({ TEXT("relâche"), [] { Pad(TEXT("bouton"), Cross, 0); } });
	S.Tap({ Options });
	S.Reach(TEXT("Options pendant la reprise"), EDroneUiScreen::Pause);
	S.Tap({ Circle });
	S.Reach(TEXT("Rond reprend"), EDroneUiScreen::Flight);
	// Un manche hors du centre pendant le décompte le recommence, et bloque la reprise tant qu'il y reste.
	S.Axis(ThrottleAxis, 70);
	S.Wait(1.5);
	S.Axis(RollAxis, 220);
	S.Still(TEXT("arrêté, roulis hors du centre"), Countdown + 1);
	S.Photo(TEXT("reprise-manche-nuit"));
	S.Axis(RollAxis, 128);
	S.Still(TEXT("décompte recommencé en entier"), Early);
	S.Wait(Countdown - Early + 0.4);
	S.Rises(TEXT("le vol continue, toujours armé"), 1, 50);

	S.Tap({ Options });
	S.Reach(TEXT("seconde pause"), EDroneUiScreen::Pause);
	S.Axis(ThrottleAxis, 128);
	S.Down(1);
	S.Tap({ Cross });
	S.Reach(TEXT("réapparaître"), EDroneUiScreen::Flight);
	S.Wait(4);
	S.Axis(ThrottleAxis, 70);
	S.Still(TEXT("désarmé au départ"), 1.5);
	S.Axis(ThrottleAxis, 128);
	S.Tap({ Triangle });
	S.Axis(ThrottleAxis, 70);
	S.Rises(TEXT("réarmé par Triangle"), 2, 50);

	// Manette éteinte pendant la pause : même rebranchée, le vol ne repart pas moteurs coupés.
	S.Tap({ Options });
	S.Reach(TEXT("troisième pause"), EDroneUiScreen::Pause);
	S.Plug(false);
	S.Lost(TEXT("manette perdue en pause"));
	S.Photo(TEXT("manette-debranchee-nuit"));
	S.Press({ EKeys::Enter });
	S.Still(TEXT("arrêté sans manette"), 1);
	S.Lost(TEXT("toujours en pause"));
	S.Plug(true);
	S.Tap({ Cross });
	S.Still(TEXT("arrêté, manette rebranchée"), 1);
	S.Lost(TEXT("encore en pause"));
	S.Down(1);
	S.Tap({ Cross });
	S.Reach(TEXT("réapparaître, manette rebranchée"), EDroneUiScreen::Flight);
	S.Wait(4);
	S.Tap({ Triangle });
	S.Axis(ThrottleAxis, 70);
	S.Rises(TEXT("nouveau départ"), 2, 50);

	// Éteinte pendant l'attente des gaz.
	S.Tap({ Options });
	S.Reach(TEXT("dernière pause"), EDroneUiScreen::Pause);
	S.Axis(ThrottleAxis, 128);
	S.Tap({ Cross });
	S.Reach(TEXT("attente des gaz"), EDroneUiScreen::Flight);
	S.Plug(false);
	S.Lost(TEXT("manette perdue pendant l'attente"));
	S.Still(TEXT("arrêté"), 1);
	S.Plug(true);
	S.Down(2);
	S.Tap({ Cross });
	S.Reach(TEXT("retour au menu"), EDroneUiScreen::PreFlight);

	// À l'établi, les manches vont à Betaflight : armé, il demande des moteurs, qui ne tournent pas.
	S.Tap({ Circle });
	S.Reach(TEXT("ton drone, après le vol"), EDroneUiScreen::Hangar);
	S.Down((int32)EDroneUiHangar::Betaflight - (int32)EDroneUiHangar::Fly);
	S.Tap({ Cross });
	S.Reach(TEXT("établi à la manette"), EDroneUiScreen::Bench);
	auto Motors = [](const FDroneUiModel& M) { return M.Rows()[(int32)EDroneUiBenchRow::Motors].Value; };
	S.Wait(12);
	S.Check(TEXT("désarmé : rien de demandé"), [Motors](const FDroneUiModel& M) { return Motors(M) == TEXT("0 · 0 · 0 · 0 %"); });
	S.Tap({ Triangle });
	S.Axis(ThrottleAxis, 20);
	S.Steps.Add({ TEXT("manches lues par Betaflight"), nullptr, [Ui = S.Ui, Motors]
		{
			const FString Now = Motors(*(*Ui)->GetModel());
			return Now[0] != TEXT('0') && !Now.Contains(TEXT("· 0"));
		}, 5 });
	S.Photo(TEXT("etabli-manette-nuit"));
	S.Axis(ThrottleAxis, 128);
	S.Tap({ Triangle });
	S.Tap({ Circle });
	S.Reach(TEXT("établi quitté"), EDroneUiScreen::Hangar);
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameSwitchTest, "DroneUiJeu.Interrupteur")

/** Radio à interrupteur : la manette virtuelle, étalonnée pour armer tant que L1 est tenu. Reposé au départ, interrupteur resté levé,
 * puis pause et reprise. Le script lit le geste demandé avant la fin de « arrêté, interrupteur levé ». */
bool FDroneUiGameSwitchTest::RunTest(const FString&)
{
	FScript S{ *this };
	auto Switch = [&](bool bUp) { S.Steps.Add({ bUp ? TEXT("interrupteur levé") : TEXT("interrupteur baissé"), [bUp] { Pad(TEXT("bouton"), Shoulder, bUp); } }); };
	S.Open();
	S.Tap({ Cross });
	S.Reach(TEXT("ton drone"), EDroneUiScreen::Hangar);
	S.Down((int32)EDroneUiHangar::Fly);
	S.Tap({ Cross });
	S.Reach(TEXT("avant-vol"), EDroneUiScreen::PreFlight);
	S.Down(DroneUiChoiceRows);
	S.Tap({ Cross });
	S.Reach(TEXT("en vol"), EDroneUiScreen::Flight, 30);
	S.Wait(9);
	const TSharedRef<FVector> Start = MakeShared<FVector>();
	S.Steps.Add({ TEXT("départ"), [Start] { *Start = Place(); } });
	Switch(true);
	S.Wait(0.5);
	S.Axis(ThrottleAxis, 70);
	S.Rises(TEXT("décollage à l'interrupteur"), 2, 50);
	S.Axis(ThrottleAxis, 128);
	S.Press({ EKeys::BackSpace });
	S.Wait(4);
	S.Still(TEXT("reposé, désarmé"), 1);
	S.Tap({ Options });
	S.Reach(TEXT("pause"), EDroneUiScreen::Pause);
	S.Tap({ Cross });
	S.Reach(TEXT("reprise, interrupteur resté levé"), EDroneUiScreen::Flight);
	S.Still(TEXT("arrêté, interrupteur levé"), Countdown + 1);
	S.Photo(TEXT("reprise-interrupteur-nuit"));
	Switch(false);
	S.Wait(Countdown + 1);
	Switch(true);
	S.Wait(0.5);
	S.Axis(ThrottleAxis, 70);
	S.Rises(TEXT("reparti après la reprise"), 2, 50);
	S.Axis(ThrottleAxis, 128);
	// Les interrupteurs choisis à l'étalonnage : R1 met en pause, L3 ramène au départ.
	S.Tap({ OtherShoulder });
	S.Reach(TEXT("pause par la radio"), EDroneUiScreen::Pause);
	S.Tap({ Cross });
	S.Reach(TEXT("reprise après la radio"), EDroneUiScreen::Flight);
	S.Wait(Countdown + 0.5);
	S.Tap({ LeftStick });
	S.Wait(3);
	S.Steps.Add({ TEXT("réapparu par la radio"), [this, Start] { TestEqual(TEXT("réapparu par la radio"), Place(), *Start, 20.0); } });
	Switch(false);
	S.Leave();
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameTuningTest, "DroneUiJeu.Betaflight")

/** Le vrai Betaflight, par les menus : un type de rates choisi, appliqué, puis relu en rouvrant l'écran. D'abord un vol : le port du logiciel y est fermé, même quand le jeu n'a plus la fenêtre, et l'image ne se fige pas ensuite. Enfin l'établi : une sauvegarde, comme celle du vrai logiciel, est gardée et relue. scripts/ui.sh betaflight. */
bool FDroneUiGameTuningTest::RunTest(const FString&)
{
	FScript S{ *this };
	const TSharedRef<FString> Before = MakeShared<FString>(), Chosen = MakeShared<FString>();
	auto Until = [&](const TCHAR* What, TFunction<bool(const FDroneUiModel&)> Right, double Seconds)
	{
		S.Steps.Add({ What, nullptr, [Ui = S.Ui, Right] { return Right(*(*Ui)->GetModel()); }, Seconds });
	};
	auto Read = [&] { Until(TEXT("réglages lus"), [](const FDroneUiModel& M) { return M.Rows()[0].Value == TEXT("Ouvrir"); }, 60); };
	// Une image longue se voit : 0,3 s au plus [supposé]. Betaflight, lui, met jusqu'à 3 s à s'arrêter.
	auto Smooth = [&](const TCHAR* What)
	{
		S.Steps.Add({ What, [this, What = FString(What)]
			{
				TestTrue(FString::Printf(TEXT("%s : image la plus longue %.2f s"), *What, LongestFrame), LongestFrame < 0.3);
				UE_LOG(LogTemp, Display, TEXT("DRONEUI_FIGE %s : %.3f s"), *What, LongestFrame);
			} });
	};
	auto Fresh = [&] { S.Steps.Add({ TEXT("mesure"), [] { LongestFrame = 0; } }); };
	S.Open();
	S.PreFlight();
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("en vol, posé"), EDroneUiScreen::Flight, 30);
	S.Steps.Add({ TEXT("autre fenêtre"), [] { FSlateApplication::Get().ProcessApplicationActivationEvent(false); } });
	S.Wait(6);
	S.Steps.Add({ TEXT("port fermé"), [this] { FRealApp App; TestFalse(TEXT("en vol, le logiciel n'entre pas"), App.Connect()); } });
	S.Check(TEXT("changer de fenêtre ne met pas en pause"), [](const FDroneUiModel& M) { return M.Screen() == EDroneUiScreen::Flight; });
	S.Steps.Add({ TEXT("retour au jeu"), [] { FSlateApplication::Get().ProcessApplicationActivationEvent(true); } });
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("pause"), EDroneUiScreen::Pause);
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down });
	S.Photo(TEXT("pause-betaflight-nuit"));
	S.Press({ EKeys::Up, EKeys::Enter });
	S.Reach(TEXT("vol quitté"), EDroneUiScreen::PreFlight);
	S.Press({ EKeys::Escape, EKeys::Escape });
	S.AtHome(TEXT("Réglages"));
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("réglages"), EDroneUiScreen::Settings);
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down });
	Fresh();
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("Betaflight"), EDroneUiScreen::Betaflight);
	S.Wait(0.3);
	Smooth(TEXT("ouvert juste après un vol"));
	Fresh();
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("quitté pendant la lecture"), EDroneUiScreen::Settings);
	S.Wait(0.3);
	Smooth(TEXT("quitté pendant la lecture"));
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("Betaflight, de nouveau"), EDroneUiScreen::Betaflight);
	Read();
	S.Photo(TEXT("betaflight-nuit"));
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("rates"), EDroneUiScreen::Rates);
	S.Check(TEXT("type d'avant"), [Before](const FDroneUiModel& M) { *Before = M.Rows()[0].Value; return !Before->IsEmpty(); });
	S.Press({ EKeys::Right });
	S.Check(TEXT("autre type"), [Before, Chosen](const FDroneUiModel& M) { *Chosen = M.Rows()[0].Value; return *Chosen != *Before; });
	S.Photo(TEXT("rates-nuit"));
	S.Press({ EKeys::Escape, EKeys::Down, EKeys::Down });
	S.Check(TEXT("à appliquer"), [](const FDroneUiModel& M) { return M.Selected() == 2 && M.Rows()[2].Value == TEXT("À faire"); });
	S.Press({ EKeys::Enter });
	Until(TEXT("appliqué"), [](const FDroneUiModel& M) { return M.Rows()[2].Value == TEXT("Rien à changer"); }, 60);
	S.Press({ EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("versions"), EDroneUiScreen::Versions);
	S.Check(TEXT("ancienne version gardée, la première est d'origine"), [](const FDroneUiModel& M) { return M.Rows().Last().Value == TEXT("Réglages d’origine"); });
	S.Photo(TEXT("versions-nuit"));
	// Rouvert : relu par un autre Betaflight, dans le fichier du pilote.
	S.Press({ EKeys::Escape, EKeys::Escape });
	S.Reach(TEXT("retour aux réglages"), EDroneUiScreen::Settings);
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("Betaflight rouvert"), EDroneUiScreen::Betaflight);
	Read();
	S.Press({ EKeys::Enter });
	S.Check(TEXT("type gardé"), [Chosen](const FDroneUiModel& M) { return M.Screen() == EDroneUiScreen::Rates && M.Rows()[0].Value == *Chosen; });
	// Le fichier change hors du jeu pendant un brouillon : refusé, dit, et rien n'est écrasé. Une ligne que Betaflight refuse n'est pas possible
	// d'ici, nos bornes sont les siennes : voir `sitl.rs` et `reglages.rs`.
	S.Press({ EKeys::Right, EKeys::Escape });
	const TSharedRef<TArray<uint8>> Outside = MakeShared<TArray<uint8>>();
	S.Steps.Add({ TEXT("fichier changé hors du jeu"), [this, Outside]
		{
			TArray<FString> Kept;
			FString File;
			FParse::Value(FCommandLine::Get(), TEXT("DroneDossier="), File);
			File /= TEXT("betaflight");
			IFileManager::Get().FindFiles(Kept, *(File / TEXT("versions/*.bin")), true, false);
			Kept.Sort();
			TestTrue(TEXT("version d'origine trouvée"), Kept.Num() > 1 && FFileHelper::LoadFileToArray(*Outside, *(File / TEXT("versions") / Kept[0])) && FFileHelper::SaveArrayToFile(*Outside, *(File / TEXT("eeprom.bin"))));
		} });
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Enter });
	Until(TEXT("refus dit"), [](const FDroneUiModel& M) { return M.Subtitle().Contains(TEXT("changés hors du jeu")); }, 60);
	S.Photo(TEXT("betaflight-refus-nuit"));
	S.Check(TEXT("valeur relue, brouillon parti"), [](const FDroneUiModel& M) { return M.Rows()[2].Value == TEXT("Rien à changer"); });
	S.Steps.Add({ TEXT("rien d'écrasé"), [this, Outside]
		{
			TArray<uint8> Now;
			FString File;
			FParse::Value(FCommandLine::Get(), TEXT("DroneDossier="), File);
			File /= TEXT("betaflight");
			TestTrue(TEXT("rien d'écrasé"), FFileHelper::LoadFileToArray(Now, *(File / TEXT("eeprom.bin"))) && Now == *Outside);
		} });
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Enter });
	S.Check(TEXT("type d'origine montré"), [Before](const FDroneUiModel& M) { return M.Screen() == EDroneUiScreen::Rates && M.Rows()[0].Value == *Before; });
	S.Press({ EKeys::Escape, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down });
	Fresh();
	S.Press({ EKeys::Enter });
	S.Reach(TEXT("établi"), EDroneUiScreen::Bench);
	S.Wait(0.3);
	Smooth(TEXT("établi ouvert"));
	auto Row = [](const FDroneUiModel& M, EDroneUiBenchRow Which) { return M.Rows()[(int32)Which].Value; };
	auto Link = [&](const TCHAR* What, const TCHAR* Value) { Until(What, [Row, Value](const FDroneUiModel& M) { return Row(M, EDroneUiBenchRow::Usb).StartsWith(TEXT("Branché")) && Row(M, EDroneUiBenchRow::Link) == Value; }, 60); };
	const TSharedRef<FRealApp> App = MakeShared<FRealApp>();
	Link(TEXT("USB branché, port libre"), TEXT("Libre"));
	S.Press({ EKeys::Down, EKeys::Enter });
	S.Check(TEXT("logiciel ouvert"), [](const FDroneUiModel& M) { return M.Subtitle().Contains(TEXT("Logiciel ouvert")); });
	S.Photo(TEXT("etabli-nuit"));
	S.Steps.Add({ TEXT("connexion"), [this, App, Row, Ui = S.Ui]
		{
			TestTrue(TEXT("le logiciel entre"), App->Connect());
			const TArray<uint8> Version = App->Ask(3);
			const FString Told = Row(*(*Ui)->GetModel(), EDroneUiBenchRow::Usb);
			TestTrue(TEXT("version du firmware : celle montrée, ") + Told, Version.Num() >= 3 && Told.EndsWith(FString::Printf(TEXT("%d.%d.%d"), 2000 + Version[0], Version[1], Version[2])));
		} });
	Link(TEXT("connecté"), TEXT("Connecté"));
	S.Steps.Add({ TEXT("sauvegarde"), [this, App]
		{
			App->Ask(11, "ETABLI");
			App->Ask(250);
			App->Ask(68);
		} });
	Until(TEXT("sauvegarde dite"), [Row](const FDroneUiModel& M) { return Row(M, EDroneUiBenchRow::Save) != TEXT("Aucune reçue") && M.Subtitle().Contains(TEXT("Sauvegarde gardée")); }, 20);
	S.Photo(TEXT("etabli-sauvegarde-nuit"));
	S.Steps.Add({ TEXT("logiciel fermé"), [App] { App->Line.Reset(); } });
	Link(TEXT("redémarré, port libre"), TEXT("Libre"));
	S.Steps.Add({ TEXT("valeur relue"), [this, App]
		{
			TestTrue(TEXT("nouvelle connexion"), App->Connect());
			const TArray<uint8> Name = App->Ask(10);
			TestEqual(TEXT("valeur gardée après le redémarrage"), FString(Name.Num(), reinterpret_cast<const ANSICHAR*>(Name.GetData())), FString(TEXT("ETABLI")));
			App->Line.Reset();
		} });
	Link(TEXT("port rendu"), TEXT("Libre"));
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("réglages rapides"), EDroneUiScreen::Betaflight);
	Read();
	S.Press({ EKeys::Up, EKeys::Up, EKeys::Up, EKeys::Enter });
	S.Reach(TEXT("versions, après l'établi"), EDroneUiScreen::Versions);
	S.Check(TEXT("version du logiciel gardée"), [](const FDroneUiModel& M) { return M.Rows()[0].Value == TEXT("Logiciel Betaflight"); });
	S.Press({ EKeys::Escape });
	Fresh();
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("page quittée"), EDroneUiScreen::Settings);
	S.Wait(0.3);
	Smooth(TEXT("page quittée"));
	S.Press({ EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("affichage en vol"), EDroneUiScreen::Osd);
	S.Photo(TEXT("osd-nuit"));
	S.Press({ EKeys::Escape, EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("accessibilité"), EDroneUiScreen::Access);
	S.Photo(TEXT("acces-nuit"));
	S.Press({ EKeys::Escape, EKeys::Escape, EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("problèmes"), EDroneUiScreen::Problems);
	S.Photo(TEXT("problemes-nuit"));
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameWorkshopTest, "DroneUiJeu.Atelier")

/** Batterie changée et gardée, vol ; une autre, second vol : sans relancer le jeu. Les masses volées sont lues par scripts/unreal.sh essai-atelier. */
bool FDroneUiGameWorkshopTest::RunTest(const FString&)
{
	FScript S{ *this };
	auto Until = [&](const TCHAR* What, TFunction<bool(const FDroneUiModel&)> Right)
	{
		S.Steps.Add({ What, nullptr, [Ui = S.Ui, Right] { return Right(*(*Ui)->GetModel()); }, 20 });
	};
	enum { BatteryRow = 4, KeepRow = 5, FlyRow = 8 };
	auto AtRow = [&](int32 Row)
	{
		S.Steps.Add({ TEXT("ligne de l'atelier"), nullptr, [Ui = S.Ui, Row]
			{
				const int32 At = (*Ui)->GetModel()->Selected();
				if (At != Row)
				{
					const FKey Which = At < Row ? EKeys::Down : EKeys::Up;
					Key(Which, true);
					Key(Which, false);
				}
				return At == Row;
			} });
	};
	auto ToMode = [&](EDroneUiMode Wanted)
	{
		AtRow((int32)EDroneUiRow::Mode);
		S.Steps.Add({ TEXT("mode choisi"), nullptr, [Ui = S.Ui, Wanted]
			{
				const bool bThere = (*Ui)->GetModel()->Choice().Mode == Wanted;
				if (!bThere)
				{
					Key(EKeys::Right, true);
					Key(EKeys::Right, false);
				}
				return bThere;
			} });
	};
	bool bRefused = false;
	S.Open();
	for (const TCHAR* Name : { TEXT("atelier-premier"), TEXT("atelier-second") })
	{
		S.AtHome(TEXT("Atelier"));
		S.Press({ EKeys::Enter });
		S.Reach(TEXT("atelier"), EDroneUiScreen::Workshop);
		Until(TEXT("drones et pièces lus"), [](const FDroneUiModel& M) { return M.Rows()[BatteryRow].Value.Contains(TEXT("mAh")) && !M.Subtitle().Contains(TEXT("…")); });
		AtRow(BatteryRow);
		S.Press({ EKeys::Right });
		Until(TEXT("avant et après"), [](const FDroneUiModel& M) { return M.Subtitle().Contains(TEXT("→")) && !M.Subtitle().Contains(TEXT("…")); });
		S.Photo(Name);
		AtRow(KeepRow);
		S.Press({ EKeys::Enter });
		Until(TEXT("gardé"), [](const FDroneUiModel& M) { return M.Rows()[KeepRow].Value == TEXT("Rien à garder"); });
		AtRow(FlyRow);
		S.Press({ EKeys::Enter });
		S.Reach(TEXT("avant le vol"), EDroneUiScreen::PreFlight);
		S.Check(TEXT("son drone, permis tout de suite"), [](const FDroneUiModel& M) { return M.Choice().Drone.StartsWith(TEXT("local/")) && M.Verdict().Name != TEXT("Vol impossible"); });
		if (!bRefused)
		{
			bRefused = true;
			// Contre l'ordinateur, refusé avant le vol, avec la raison ; contre la montre, possible mais jamais classé.
			ToMode(EDroneUiMode::Versus);
			S.Check(TEXT("course refusée, raison dite"), [](const FDroneUiModel& M) { return M.Verdict().Name == TEXT("Vol impossible") && M.Verdict().Detail.Contains(TEXT("atelier")); });
			S.Photo(TEXT("atelier-course-refusee"));
			ToMode(EDroneUiMode::TimeTrial);
			S.Check(TEXT("jamais classé"), [](const FDroneUiModel& M) { return M.Verdict().Name == TEXT("Non classé") && M.Verdict().Detail.Contains(TEXT("livrés avec le jeu")); });
			S.Photo(TEXT("atelier-non-classe"));
		}
		AtRow(DroneUiChoiceRows);
		S.Press({ EKeys::Enter });
		S.Flight(Name, 100);
		S.Leave();
		S.Press({ EKeys::Escape, EKeys::Escape });
	}
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameRaceTest, "DroneUiJeu.Course")

/** Nouvelles de la course, lues au journal du simulateur. */
class FRaceNews : public FOutputDevice
{
public:
	FRaceNews() { GLog->AddOutputDevice(this); }
	virtual ~FRaceNews() override
	{
		if (GLog)
		{
			GLog->RemoveOutputDevice(this);
		}
	}
	virtual void Serialize(const TCHAR* Text, ELogVerbosity::Type, const FName&) override
	{
		if (FCString::Strstr(Text, TEXT("DRONESIM_COURSE")))
		{
			Signals += FCString::Strstr(Text, TEXT("texte=Partez")) != nullptr;
			Ends += FCString::Strstr(Text, TEXT("texte=Course finie")) != nullptr;
		}
	}
	int32 Signals = 0, Ends = 0;
};

/** Programmes des adversaires encore lancés par ce jeu : un autre jeu peut voler sur la machine. */
static int32 RivalsLeft()
{
	int32 Left = 0;
	FPlatformProcess::FProcEnumerator All;
	while (All.MoveNext())
	{
		const FPlatformProcess::FProcEnumInfo One = All.GetCurrent();
		Left += One.GetParentPID() == FPlatformProcess::GetCurrentProcessId() && One.GetName().StartsWith(TEXT("drone-pilot"));
	}
	return Left;
}

/** Une course entière : trois adversaires choisis dans le menu, le départ, le classement, la revanche. scripts/unreal.sh essai-course. */
bool FDroneUiGameRaceTest::RunTest(const FString&)
{
	FScript S{ *this };
	const TSharedRef<FRaceNews> News = MakeShared<FRaceNews>();
	S.Open();
	S.PreFlight();
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Down });
	// Contre-la-montre, vol libre, puis neuf courses : la dernière est la plus dure.
	for (int32 i = 0; i < 10; ++i)
	{
		S.Press({ EKeys::Right });
	}
	S.Check(TEXT("trois adversaires, bons, dans le vent"), [](const FDroneUiModel& M)
		{ return M.Choice().Mode == EDroneUiMode::Versus && M.Choice().Rivals == 3 && M.Choice().Level == 2 && M.Choice().Weather == TEXT("etherfpv.base/venteux"); });
	S.Photo(TEXT("course-menu-nuit"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("sur la grille"), EDroneUiScreen::Flight, 60);
	S.Steps.Add({ TEXT("signal"), nullptr, [News] { return News->Signals == 1; }, 60 });
	S.Steps.Add({ TEXT("trois programmes"), nullptr, [] { return RivalsLeft() == 3; }, 5 });
	// Le joueur part après le signal, puis laisse les autres finir : il est classé sans être arrivé.
	S.Climb(100);
	S.Photo(TEXT("course-depart-nuit"));
	S.Wait(8);
	S.Photo(TEXT("course-en-vol-nuit"));
	// Le premier arrive en 35 s environ, puis les autres ont 60 s.
	S.Steps.Add({ TEXT("course finie"), nullptr, [News] { return News->Ends == 1; }, 150 });
	S.Steps.Add({ TEXT("plus aucun adversaire après la fin"), nullptr, [] { return RivalsLeft() == 0; }, 5 });
	S.Photo(TEXT("course-classement-nuit"));
	S.Press({ EKeys::Escape });
	S.Reach(TEXT("pause"), EDroneUiScreen::Pause);
	S.Photo(TEXT("course-pause-nuit"));
	S.Press({ EKeys::Down, EKeys::Enter });
	S.Reach(TEXT("revanche"), EDroneUiScreen::Flight);
	S.Steps.Add({ TEXT("second signal"), nullptr, [News] { return News->Signals == 2; }, 60 });
	S.Leave();
	// La revanche est quittée en pleine course : ses adversaires volaient encore.
	S.Steps.Add({ TEXT("plus aucun adversaire au menu"), nullptr, [] { return RivalsLeft() == 0; }, 5 });
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameRecordsTest, "DroneUiJeu.Records")

/** Avant le vol, le record gardé par un autre lancement du jeu ; pas dans une autre météo : scripts/unreal.sh essai-records. */
bool FDroneUiGameRecordsTest::RunTest(const FString&)
{
	FScript S{ *this };
	S.Open();
	S.PreFlight();
	S.Steps.Add({ TEXT("record lu"), nullptr, [Ui = S.Ui]
		{
			const FString Detail = (*Ui)->GetModel()->Verdict().Detail;
			const bool bRead = Detail.Contains(TEXT("Record à battre"));
			UE_CLOG(bRead, LogTemp, Display, TEXT("DRONEUI_RECORD %s"), *Detail);
			return bRead;
		}, 10 });
	S.Check(TEXT("peut être classé"), [](const FDroneUiModel& M) { return M.Verdict().Name == TEXT("Peut être classé"); });
	S.Photo(TEXT("record-a-battre-nuit"));
	S.Press({ EKeys::Down, EKeys::Down, EKeys::Down, EKeys::Right });
	S.Steps.Add({ TEXT("autre météo : aucun record"), nullptr, [Ui = S.Ui] { return (*Ui)->GetModel()->Verdict().Detail.Contains(TEXT("Aucun record")); }, 10 });
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}

DRONEUI_TEST(FDroneUiGameExtensionsTest, "DroneUiJeu.Extensions")

/** Vraies archives, préparées par scripts/ui.sh extensions : une abîmée, puis 1.1.0 et 1.0.0 de la même. */
bool FDroneUiGameExtensionsTest::RunTest(const FString&)
{
	FScript S{ *this };
	const auto Page = [Ui = S.Ui] { return (*Ui)->GetModel()->Extensions(); };
	// Descend jusqu'à la ligne dans cet état dont la fiche contient ce texte.
	auto Aim = [&](const TCHAR* State, const TCHAR* Part)
	{
		S.Steps.Add({ FString(TEXT("ligne ")) + State + TEXT(" ") + Part, nullptr, [Page, State = FString(State), Part = FString(Part)]
			{
				const TSharedPtr<FDroneUiExtensionsScreen> P = Page();
				if (!P || P->IsBusy())
				{
					return false;
				}
				if (P->Rows()[P->Selected()].Value == State && FString::Join(P->Details(), TEXT("\n")).Contains(Part))
				{
					return true;
				}
				Key(EKeys::Down, true);
				Key(EKeys::Down, false);
				return false;
			} });
	};
	auto Says = [&](const TCHAR* Part, double Seconds = 20)
	{
		S.Steps.Add({ Part, nullptr, [Page, Part = FString(Part)] { return Page() && !Page()->IsBusy() && Page()->Subtitle().Contains(Part); }, Seconds });
	};
	auto OpenPage = [&]
	{
		S.AtHome(TEXT("Extensions"));
		S.Press({ EKeys::Enter });
		S.Steps.Add({ TEXT("page lue"), nullptr, [Page] { return Page() && !Page()->IsBusy(); }, 10 });
	};
	const int32 Weather = (int32)EDroneUiRow::Weather;
	// L'écran garde sa ligne d'une visite à l'autre.
	auto AtWeather = [&]
	{
		S.Steps.Add({ TEXT("ligne de la météo"), nullptr, [Ui = S.Ui, Weather]
			{
				const FDroneUiModel& M = *(*Ui)->GetModel();
				if (M.Screen() != EDroneUiScreen::PreFlight || M.Selected() == Weather)
				{
					return M.Screen() == EDroneUiScreen::PreFlight;
				}
				const FKey Which = M.Selected() < Weather ? EKeys::Down : EKeys::Up;
				Key(Which, true);
				Key(Which, false);
				return false;
			} });
	};
	const TSharedRef<FString> Record = MakeShared<FString>();
	auto ReadRecord = [&](const TCHAR* What, TFunction<void(const FString&)> Then)
	{
		S.Steps.Add({ What, nullptr, [Ui = S.Ui, Then]
			{
				const FString Detail = (*Ui)->GetModel()->Verdict().Detail;
				const bool bRead = Detail.Contains(TEXT("Record à battre"));
				if (bRead)
				{
					Then(Detail);
				}
				return bRead;
			}, 10 });
	};

	S.Open();
	S.PreFlight();
	ReadRecord(TEXT("record avant"), [Record](const FString& Detail) { *Record = Detail; });
	S.Press({ EKeys::Escape, EKeys::Escape });
	OpenPage();
	S.Photo(TEXT("extensions-liste"));
	Aim(TEXT("refusée"), TEXT(""));
	S.Press({ EKeys::Enter });
	S.Steps.Add({ TEXT("abîmée : rien à installer"), nullptr, [Page] { return Page()->Rows().Num() == 1; } });
	S.Photo(TEXT("extensions-refusee"));
	S.Press({ EKeys::Escape });

	Aim(TEXT("à installer"), TEXT("Version 1.1.0"));
	S.Press({ EKeys::Enter, EKeys::Enter });
	S.Photo(TEXT("extensions-confirmer"));
	S.Press({ EKeys::Down, EKeys::Enter });
	Says(TEXT("1.1.0 est installée"));

	S.Press({ EKeys::Escape });
	S.PreFlight();
	AtWeather();
	S.Steps.Add({ TEXT("sa météo se choisit, « communauté »"), nullptr, [Ui = S.Ui, Weather]
		{
			if ((*Ui)->GetModel()->Rows()[Weather].Value.Contains(TEXT("communauté")))
			{
				return true;
			}
			Key(EKeys::Right, true);
			Key(EKeys::Right, false);
			return false;
		} });
	S.Photo(TEXT("extensions-meteo"));

	S.Press({ EKeys::Escape, EKeys::Escape });
	OpenPage();
	Aim(TEXT("à installer"), TEXT("Version 1.0.0"));
	S.Press({ EKeys::Enter, EKeys::Enter });
	Says(TEXT("plus ancienne que la 1.1.0"));
	S.Photo(TEXT("extensions-ancienne"));
	// « Annuler » est choisi : la 1.1.0 reste.
	S.Press({ EKeys::Enter, EKeys::Escape });
	Aim(TEXT("installée"), TEXT("Version 1.1.0"));
	Aim(TEXT("à installer"), TEXT("Version 1.0.0"));
	S.Press({ EKeys::Enter, EKeys::Enter, EKeys::Down, EKeys::Enter });
	Says(TEXT("1.0.0 est installée"));

	// La version de secours redevient active, et l'autre reste en réserve.
	Aim(TEXT("installée"), TEXT("Version 1.0.0"));
	S.Press({ EKeys::Enter });
	S.Steps.Add({ TEXT("secours proposé"), nullptr, [Page] { return Page()->Rows()[0].Label == TEXT("Revenir à la version 1.1.0"); } });
	S.Press({ EKeys::Enter, EKeys::Down, EKeys::Enter });
	Says(TEXT("1.1.0 est active"));

	Aim(TEXT("installée"), TEXT("Version 1.1.0"));
	S.Press({ EKeys::Enter, EKeys::Down, EKeys::Enter });
	Says(TEXT("Tes records sont gardés"));
	S.Press({ EKeys::Down, EKeys::Enter });
	Says(TEXT("est retirée. Tes records sont gardés"));
	S.Photo(TEXT("extensions-retiree"));
	S.Press({ EKeys::Escape });
	S.PreFlight();
	S.Check(TEXT("sa météo a quitté le jeu, sans être remplacée"), [Weather](const FDroneUiModel& M) { return M.Choice().Weather == TEXT("ami.meteo/doux") && !M.Rows()[Weather].Value.Contains(TEXT("communauté")); });
	S.Photo(TEXT("extensions-meteo-partie"));
	// La phrase dit vrai : le record d'avant est toujours là, au temps près.
	AtWeather();
	S.Steps.Add({ TEXT("de nouveau temps calme"), nullptr, [Ui = S.Ui]
		{
			if ((*Ui)->GetModel()->Choice().Weather == TEXT("etherfpv.base/calme"))
			{
				return true;
			}
			Key(EKeys::Right, true);
			Key(EKeys::Right, false);
			return false;
		} });
	ReadRecord(TEXT("record après"), [this, Record](const FString& Detail) { TestEqual(TEXT("même record"), Detail, *Record); });
	ADD_LATENT_AUTOMATION_COMMAND(FPlaySteps(*this, MoveTemp(S.Steps)));
	return true;
}
#endif
