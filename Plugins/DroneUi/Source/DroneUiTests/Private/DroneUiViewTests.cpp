// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiStyle.h"
#include "DroneUiTestTools.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Fonts/FontMeasure.h"
#include "Framework/Application/SlateApplication.h"
#include "ImageUtils.h"
#include "Input/HittestGrid.h"
#include "Layout/ArrangedChildren.h"
#include "Misc/Paths.h"
#include "Rendering/DrawElements.h"
#include "RenderingThread.h"
#include "SDroneUi.h"
#include "Widgets/SVirtualWindow.h"
#include "Widgets/Text/STextBlock.h"

#if WITH_DEV_AUTOMATION_TESTS
DRONEUI_TEST(FDroneUiStyleTest, "DroneUi.Style")

bool FDroneUiStyleTest::RunTest(const FString&)
{
	TestEqual(TEXT("noir sur blanc"), DroneUiStyle::Contrast(FColor::Black, FColor::White), 21.0, 0.01);
	TestTrue(TEXT("le magenta de l'OSD se perd sur l'herbe"), DroneUiStyle::Contrast(FColor::FromHex(TEXT("ff3dac")), FColor::FromHex(TEXT("a9a25a"))) < 3);
	for (const bool bNight : { false, true })
	{
		for (const DroneUiStyle::FPair& Pair : DroneUiStyle::Pairs(DroneUiStyle::Theme(bNight)))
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
};

static TArray<FDroneUiCase> Cases()
{
	using enum EDroneUiAction;
	TArray<FDroneUiCase> Out;
	TArray<EDroneUiAction> Path;
	for (int32 i = 0; i < 6; ++i)
	{
		Out.Add({ FString::Printf(TEXT("accueil-%d"), i), Path, i % 2 ? EDroneUiDevice::None : EDroneUiDevice::Radio });
		Path.Add(Down);
	}
	Out.Add({ TEXT("accueil-absent"), { Down, Accept }, EDroneUiDevice::Gamepad, false, EDroneUiInput::Gamepad });
	Path = { Accept };
	for (int32 i = 0; i < 7; ++i)
	{
		Out.Add({ FString::Printf(TEXT("vol-%d"), i), Path, EDroneUiDevice::Radio, false, (EDroneUiInput)(i % 4) });
		TArray<EDroneUiAction> Changed = Path;
		Changed.Append({ Accept, Down });
		Out.Add({ FString::Printf(TEXT("vol-%d-change"), i), Changed, EDroneUiDevice::Radio, false, (EDroneUiInput)(i % 4) });
		Path.Add(Down);
	}
	Out.Add({ TEXT("vol-sans-appareil"), { Accept }, EDroneUiDevice::None });
	Out.Add({ TEXT("vol-trop-lourd"), { Accept }, EDroneUiDevice::Radio, true });
	return Out;
}

static TSharedRef<FDroneUiModel> Play(const FDroneUiCase& Case, const FDroneUiTexts& Texts)
{
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->FakeDevice = Case.Device;
	Fake->bTooHeavy = Case.bTooHeavy;
	const TSharedRef<FDroneUiModel> Model = MakeShared<FDroneUiModel>(Fake, Texts);
	for (const EDroneUiAction Action : Case.Path)
	{
		Model->Do(Action, Case.Input);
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
	// Mêmes valeurs à remplacer dans les deux langues.
	auto Values = [](const FString& Text)
	{
		TArray<FString> Out;
		for (int32 At = 0, End; (At = Text.Find(TEXT("{"), ESearchCase::CaseSensitive, ESearchDir::FromStart, At)) != INDEX_NONE; At = End)
		{
			End = Text.Find(TEXT("}"), ESearchCase::CaseSensitive, ESearchDir::FromStart, At);
			Out.Add(Text.Mid(At, End - At));
		}
		Out.Sort();
		return FString::Join(Out, TEXT(" "));
	};
	for (const auto& [Key, Text] : French.Table)
	{
		TestEqual(Key, Values(English.Table.FindRef(Key)), Values(Text));
	}
	// Une clé demandée par un écran mais absente écrit une erreur au journal, qui fait échouer l'essai.
	for (const FDroneUiTexts& Texts : { French, English })
	{
		for (const FDroneUiCase& Case : Cases())
		{
			const TSharedRef<FDroneUiModel> M = Play(Case, Texts);
			FString All = M->Title() + M->Subtitle() + M->Effect();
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

DRONEUI_TEST(FDroneUiLayoutTest, "DroneUi.Place")

/** Aucun texte coupé, hors de l'écran ou posé sur un autre. */
bool FDroneUiLayoutTest::RunTest(const FString&)
{
	int32 Seen = 0;
	auto Check = [&](const FString& Name, const TSharedRef<FDroneUiModel>& Model, double Scale, const FVector2D& Size)
	{
		FDroneUiSettings Settings;
		Settings.TextScale = Scale;
		Settings.bReducedMotion = true;
		const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Model).Settings(Settings);
		const TSharedRef<SVirtualWindow> Window = SNew(SVirtualWindow).Size(Size);
		Window->SetContent(Ui);
		const FGeometry Root = FGeometry::MakeRoot(Size, FSlateLayoutTransform());
		// Le premier dessin donne sa taille à l'interface, le second s'y adapte.
		for (int32 i = 0; i < 2; ++i)
		{
			Ui->SlatePrepass(1);
			FSlateWindowElementList Elements(Window);
			FHittestGrid Grid;
			Ui->Paint(FPaintArgs(nullptr, Grid, FVector2D::ZeroVector, 0, 0), Root, FSlateRect(FVector2f::ZeroVector, FVector2f(Size)), Elements, 0, FWidgetStyle(), true);
		}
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
		TestTrue(Name + TEXT(" : textes vus"), Texts.Num() > 10);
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
	};
	const FShot Shots[] = {
		{ TEXT("accueil"), {} },
		{ TEXT("avant-le-vol"), { Accept, Down } },
		{ TEXT("avant-le-vol-voler"), { Accept, Down, Down, Down, Down, Down, Down } },
		{ TEXT("bando-libre"), { Accept, Down, Right, Down, Down, Down, Right } },
		{ TEXT("drone"), { Accept, Down, Down } },
		{ TEXT("meteo-anglais-grand"), { Accept, Down, Down, Down }, TEXT("en"), 1.5 },
		{ TEXT("accueil-sans-appareil-grand"), { Down, Down }, TEXT("fr"), 1.5, EDroneUiDevice::None },
	};
	for (const FShot& Shot : Shots)
	{
		for (const bool bNight : { false, true })
		{
			FDroneUiSettings Settings;
			Settings.bNight = bNight;
			Settings.TextScale = Shot.Scale;
			Settings.bReducedMotion = true;
			const TSharedRef<SDroneUi> Ui = SNew(SDroneUi, Play({ Shot.Name, Shot.Path, Shot.Device }, DroneUiLoadTexts(Shot.Language))).Settings(Settings);
			const TSharedRef<SWindow> Window = SNew(SWindow).Type(EWindowType::Menu).HasCloseButton(false).SizingRule(ESizingRule::FixedSize).AutoCenter(EAutoCenter::None)
				.ScreenPosition(FVector2D::ZeroVector).AdjustInitialSizeAndPositionForDPIScale(false).ClientSize(FVector2D(1920, 1080))[Ui];
			FSlateApplication::Get().AddWindow(Window);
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
	const FColor Active = DroneUiStyle::Theme(false).Active;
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
#endif
