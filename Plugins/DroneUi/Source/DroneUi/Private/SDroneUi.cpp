// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "SDroneUi.h"

#include "Brushes/SlateColorBrush.h"
#include "Brushes/SlateRoundedBoxBrush.h"
#include "DroneUiKeys.h"
#include "DroneUiPad.h"
#include "DroneUiScene.h"
#include "DroneUiSlate.h"
#include "Fonts/FontMeasure.h"
#include "Framework/Application/SlateApplication.h"
#include "GenericPlatform/GenericPlatformInputDeviceMapper.h"
#include "Rendering/DrawElements.h"
#include "SDroneUiDrone.h"
#include "SDroneUiExtensions.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SDPIScaler.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SLeafWidget.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

using namespace DroneUiStyle;

using DroneUiSlate::Convert;
using DroneUiSlate::Draw;

/** Relief, portiques et route. Le décor n'est recalculé que s'il change ; la route glisse vers le nouveau choix. */
class SDroneUiScene : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiScene) {}
	SLATE_END_ARGS()
	void Construct(const FArguments&) { SetClipping(EWidgetClipping::ClipToBounds); }

	/** Rend le décor, gardé si rien n'a changé. */
	const FDroneUiScene& Show(const FDroneUiSceneInput& Wanted, bool bGlide)
	{
		if (!Input || !(*Input == Wanted))
		{
			const double Now = FSlateApplication::Get().GetCurrentTime();
			From = Current(Now);
			Input = Wanted;
			Build();
			Since = bGlide ? Now : -1;
		}
		return Scene;
	}

	virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(Width, Height); }
	virtual int32 OnPaint(const FPaintArgs& Args, const FGeometry& Geometry, const FSlateRect&, FSlateWindowElementList& Out, int32 Layer, const FWidgetStyle&, bool) const override
	{
		const FSlateRenderTransform Transform = Geometry.GetAccumulatedRenderTransform();
		const double Wanted = 1 / (Unit * Geometry.GetAccumulatedLayoutTransform().GetScale());
		if (Pixel != Wanted)
		{
			Pixel = Wanted;
			Build();
		}
		if (!Placed || !(*Placed == Transform))
		{
			Placed = Transform;
			Convert(Scene.Mesh, Transform, Vertices, Indexes, Unit);
		}
		Draw(Out, Layer, Vertices, Indexes);

		FDroneUiMesh Route;
		Route.Pixel = Pixel;
		const FDroneUiRoute Points = Current(FSlateApplication::Get().GetCurrentTime());
		TArray<FVector2D> Path;
		for (const FVector2D& P : Points)
		{
			if (!Path.Num() || !P.Equals(Path.Last(), 0.01))
			{
				Path.Add(P);
			}
		}
		Route.Line(Path, 0.4, Theme(Input->bNight, Input->bDistinct).Active);
		DroneUiSlate::DrawMesh(Out, Layer + 1, Route, Transform, Unit);
		return Layer + 1;
	}

	mutable int32 Builds = 0;

private:
	void Build() const
	{
		++Builds;
		Scene = Input->Build(Pixel);
		Placed.Reset();
	}

	FDroneUiRoute Current(double Now) const
	{
		const double Share = Since < 0 ? 1 : FMath::Clamp((Now - Since) / RouteSeconds, 0.0, 1.0);
		FDroneUiRoute Out;
		for (int32 i = 0; i < Out.Num(); ++i)
		{
			Out[i] = FMath::Lerp(From[i], Scene.Route[i], Share);
		}
		return Out;
	}

	TOptional<FDroneUiSceneInput> Input;
	FDroneUiRoute From{ InPlace, FVector2D::ZeroVector };
	double Since = -1;
	mutable double Pixel = 1.0 / Unit;
	mutable FDroneUiScene Scene;
	mutable TOptional<FSlateRenderTransform> Placed;
	mutable TArray<FSlateVertex> Vertices;
	mutable TArray<SlateIndex> Indexes;
};

/** Petit dessin d'une taille donnée ; `Side` : pixels de l'interface par unité du dessin. */
class SDroneUiPicture : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SDroneUiPicture) {}
	SLATE_END_ARGS()
	void Construct(const FArguments&, const FVector2D& InSize, double InSide, TFunction<void(FDroneUiMesh&)> InDraw)
	{
		Size = InSize;
		Side = InSide;
		Drawn = MoveTemp(InDraw);
	}
	virtual FVector2D ComputeDesiredSize(float) const override { return Size * Side; }
	virtual int32 OnPaint(const FPaintArgs&, const FGeometry& Geometry, const FSlateRect&, FSlateWindowElementList& Out, int32 Layer, const FWidgetStyle&, bool) const override
	{
		FDroneUiMesh Mesh;
		Mesh.Pixel = 1 / (Side * Geometry.GetAccumulatedLayoutTransform().GetScale());
		Drawn(Mesh);
		DroneUiSlate::DrawMesh(Out, Layer, Mesh, Geometry.GetAccumulatedRenderTransform(), Side);
		return Layer;
	}

private:
	FVector2D Size;
	double Side = 1;
	TFunction<void(FDroneUiMesh&)> Drawn;
};

static const FSlateBrush* Plain()
{
	static const FSlateColorBrush Brush(FLinearColor::White);
	return &Brush;
}

void SDroneUi::Construct(const FArguments& Args, TSharedRef<FDroneUiModel> InModel)
{
	Model = InModel;
	Given = Args._Settings;
	Scene = SNew(SDroneUiScene);
	Rebuild();
	// Débranchée manche poussé, une manette n'annonce jamais le retour au centre.
	IPlatformInputDeviceMapper::Get().GetOnInputDeviceConnectionChange().AddSP(this, &SDroneUi::OnDeviceChange);
}

void SDroneUi::OnDeviceChange(EInputDeviceConnectionState, FPlatformUserId, FInputDeviceId)
{
	PadStick = FVector2D::ZeroVector;
}

const FDroneUiTheme& SDroneUi::Colors() const
{
	return Theme(Model->Prefs().bNight, Model->Prefs().Options[EDroneUiOption::Colors] == 1);
}

void SDroneUi::OnFocusLost(const FFocusEvent&)
{
	PadStick = FVector2D::ZeroVector;
	Model->Release();
}

FReply SDroneUi::Press(const FPointerEvent& Event, bool bDouble, TFunctionRef<void()> Action)
{
	// Un second clic rapide compte, sauf si le premier a ouvert cet écran.
	if (Event.GetEffectingButton() == EKeys::LeftMouseButton && !(bDouble && bClickOpened))
	{
		const EDroneUiScreen Before = Model->Screen();
		Action();
		bClickOpened = Model->Screen() != Before;
	}
	return FReply::Handled().SetUserFocus(AsShared());
}

double SDroneUi::Measure(const FString& Content, double Size, bool bBold, double Scale) const
{
	return FSlateApplication::Get().GetRenderer()->GetFontMeasureService()->Measure(Content, Font(Size * Settings.TextScale, bBold), Scale).X / Scale;
}

TSharedRef<STextBlock> SDroneUi::Text(const FString& Content, double Size, FColor Color, bool bBold, double WrapAt) const
{
	return SNew(STextBlock).Text(FText::FromString(Content)).Font(Font(Size * Settings.TextScale, bBold)).ColorAndOpacity(FLinearColor(Color)).WrapTextAt(0.97 * WrapAt);
}

TSharedRef<SWidget> SDroneUi::Panel(TSharedRef<SWidget> Content) const
{
	return SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(Colors().Panel)).Padding(FMargin(PanelPadX, PanelPadY))[Content];
}

SDroneUi::FColumns SDroneUi::Columns() const
{
	FColumns Out{ LabelWidth };
	for (const FDroneUiModel::FRow& R : Model->Rows())
	{
		if (!R.Value.IsEmpty())
		{
			// Selon la taille de la fenêtre, les lettres sont arrondies au pixel : 3 % de marge.
			Out.Label = FMath::Max(Out.Label, 1.05 * Measure(R.Label, BodyText, false));
			Out.Value = FMath::Max(Out.Value, 1.03 * Measure(R.Value, ValueText, true));
			Out.Count = FMath::Max(Out.Count, 1.03 * Measure(R.Count, BodyText, false));
		}
	}
	Out.Value = FMath::Min(Out.Value, MaxMenuWidth - Out.Label - Out.Count - 2 * PanelPadX - 2 * PanelGap);
	return Out;
}

double SDroneUi::MenuWidth() const
{
	const FColumns C = Columns();
	double Out = C.Value == 0 ? HomeWidth : FMath::Clamp(C.Label + C.Value + C.Count + 2 * PanelPadX + 2 * PanelGap, FlightWidth, MaxMenuWidth);
	for (const FDroneUiModel::FRow& R : Model->Rows())
	{
		if (R.Value.IsEmpty())
		{
			Out = FMath::Max(Out, 1.03 * Measure(R.Label, EntryText, true) + 2 * PanelPadX);
		}
	}
	return Out;
}

TSharedRef<SWidget> SDroneUi::Row(int32 Index, const FDroneUiModel::FRow& Content, double RowWidth, double RowHeight)
{
	const FDroneUiTheme& T = Colors();
	const bool bOn = Index == Model->Selected();
	const bool bGo = Model->Screen() == EDroneUiScreen::PreFlight;
	// À mi-chemin du fond : encore lisible.
	const FColor Ink = bOn ? T.OnActive : Content.bOff ? FMath::Lerp(FLinearColor(T.Panel), FLinearColor(T.Ink), 0.5f).ToFColor(true) : T.Ink;
	const TSharedRef<SHorizontalBox> Line = SNew(SHorizontalBox);
	if (Content.Value.IsEmpty())
	{
		Line->AddSlot().VAlign(VAlign_Center)[Text(Content.Label, bGo ? GoText : EntryText, Ink, bOn || bGo)];
	}
	else
	{
		const FColumns C = Columns();
		Line->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, PanelGap, 0)[SNew(SBox).WidthOverride(C.Label)[Text(Content.Label, BodyText, Ink)]];
		// Un nom long suivi de ses mentions, en grands textes : le réduire plutôt que le couper, sans toucher aux autres lignes.
		// Mesuré aussi dans une fenêtre de 720 lignes, où l'arrondi au pixel élargit les petites lettres.
		double Size = ValueText;
		while (Size > 1 && FMath::Max(Measure(Content.Value, Size, true), Measure(Content.Value, Size, true, 2.0 / 3)) > C.Value)
		{
			Size -= 0.5;
		}
		Line->AddSlot().VAlign(VAlign_Center)[Text(Content.Value, Size, Ink, true)];
		Line->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(PanelGap, 0, 0, 0)[Text(Content.Count, BodyText, Ink)];
	}
	static const FSlateRoundedBoxBrush DayEdit(FLinearColor::Transparent, 0.f, FLinearColor(Theme(false).Ink), 6.f), NightEdit(FLinearColor::Transparent, 0.f, FLinearColor(Theme(true).Ink), 6.f);
	const FSlateBrush* Edit = bOn && Model->IsEditing() ? (Model->Prefs().bNight ? &NightEdit : &DayEdit) : FCoreStyle::Get().GetBrush("NoBrush");
	return SNew(SBox).WidthOverride(RowWidth).HeightOverride(RowHeight)
	[
		SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Line)).Padding(FMargin(0, Stroke, 0, 0))
		[
			SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(bOn ? T.Active : T.Panel)).Padding(0)
			.OnMouseMove_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event)
				{
					// Seul un vrai mouvement compte : Slate rejoue la position du curseur quand l'écran change, et
					// annonce la première, souris posée, comme un grand déplacement.
					const FVector2D At(Event.GetScreenSpacePosition());
					const bool bMoved = MouseAt.IsSet() && !At.Equals(*MouseAt) && !Event.GetCursorDelta().IsNearlyZero();
					MouseAt = At;
					if (bMoved)
					{
						Model->Hover(Index);
					}
					return FReply::Handled();
				})
			.OnMouseButtonDown_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event) { return Press(Event, false, [&] { Model->Click(Index); }); })
			.OnMouseDoubleClick_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event) { return Press(Event, true, [&] { Model->Click(Index); }); })
			[
				SNew(SBorder).BorderImage(Edit).Padding(FMargin(PanelPadX, 0)).VAlign(VAlign_Center)[Line]
			]
		]
	];
}

TSharedRef<SWidget> SDroneUi::Pilot(double Wide, double Tall) const
{
	const FDroneUiTheme& T = Colors();
	const FDroneUiControls& C = Model->Controls();
	const int32 Focus = Model->ControlsFocus();
	static const TCHAR* Names[] = { TEXT("commandes.roulis"), TEXT("commandes.tangage"), TEXT("commandes.gaz"), TEXT("commandes.lacet"), TEXT("commandes.armer"), TEXT("commandes.angle") };
	const TSharedRef<SVerticalBox> Lines = SNew(SVerticalBox);
	if (C.Mode)
	{
		// Le rôle de chaque manche se lit sous lui, puis celui des deux boutons.
		auto Named = [&](int32 i, TFunction<void(FDroneUiMesh&)> Sign)
		{
			const double Side = Settings.TextScale;
			return SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 11, 0)[SNew(SDroneUiPicture, FVector2D(DroneUiPad::Icon, DroneUiPad::Icon), Side, MoveTemp(Sign))]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[Text(Model->Say(Names[i]), BodyText, T.Ink, i == Focus)];
		};
		const double Side = FMath::Min(Wide / DroneUiPad::Width, 1.2);
		Lines->AddSlot().AutoHeight().HAlign(HAlign_Center).Padding(0, PanelPadY)[SNew(SDroneUiPicture, FVector2D(DroneUiPad::Width, DroneUiPad::Height), Side, [&T, C, Focus](FDroneUiMesh& Mesh) { DroneUiPad::Pad(Mesh, T, C, Focus); })];
		const TSharedRef<SHorizontalBox> Hands = SNew(SHorizontalBox);
		for (const bool bLeft : { true, false })
		{
			// Gaz ou tangage de haut en bas, lacet ou roulis de côté.
			const int32 Up = C.IsLeft(2) == bLeft ? 2 : 1, Across = C.IsLeft(3) == bLeft ? 3 : 0, Button = !bLeft;
			const TSharedRef<SVerticalBox> Roles = SNew(SVerticalBox);
			Roles->AddSlot().AutoHeight().Padding(0, 4)[Named(Up, [&T](FDroneUiMesh& Mesh) { DroneUiPad::Arrows(Mesh, T.Ink, true); })];
			Roles->AddSlot().AutoHeight().Padding(0, 4)[Named(Across, [&T](FDroneUiMesh& Mesh) { DroneUiPad::Arrows(Mesh, T.Ink, false); })];
			if (C.Buttons[Button] != INDEX_NONE)
			{
				Roles->AddSlot().AutoHeight().Padding(0, PanelGap, 0, 4)[Named(4 + Button, [&T, Face = C.Face(C.Buttons[Button]), bHeld = C.bHeld[Button]](FDroneUiMesh& Mesh) { DroneUiPad::Button(Mesh, T, Face, bHeld); })];
			}
			Hands->AddSlot().AutoWidth()[SNew(SBox).WidthOverride(Wide / 2)[Roles]];
		}
		Lines->AddSlot().AutoHeight().Padding(0, PanelGap, 0, 0)[Hands];
	}
	else
	{
		double Label = LabelWidth;
		for (const TCHAR* Name : Names)
		{
			Label = FMath::Max(Label, 1.05 * Measure(Model->Say(Name), BodyText, true));
		}
		const FVector2D Size(Wide - Label - PanelGap, 28);
		for (int32 i = 0; i < 6; ++i)
		{
			Lines->AddSlot().AutoHeight().Padding(0, PanelPadY)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, PanelGap, 0)[SNew(SBox).WidthOverride(Label)[Text(Model->Say(Names[i]), BodyText, T.Ink, i == Focus)]]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[SNew(SDroneUiPicture, Size, 1.0, [&T, Size, Value = C.Level(i), i, Focus](FDroneUiMesh& Mesh) { DroneUiPad::Bar(Mesh, T, Size, Value, i < 2 || i == 3, i == Focus); })]
			];
		}
	}
	return SNew(SBox).MinDesiredHeight(Tall)[Panel(Lines)];
}

TSharedRef<SWidget> SDroneUi::Craft(double Wide, double Tall) const
{
	const FDroneUiTheme& T = Colors();
	const TArray<FDroneUiModel::FPair> Sheet = Model->Sheet();
	double Label = 0;
	for (const FDroneUiModel::FPair& One : Sheet)
	{
		Label = FMath::Max(Label, 1.05 * Measure(One.Name, BodyText, false));
	}
	const TSharedRef<SVerticalBox> Lines = SNew(SVerticalBox);
	const double Side = FMath::Min(Wide / DroneUiPad::Width, 1.2);
	const FVector2D Size = FVector2D(DroneUiPad::Width, DroneUiPad::Height) * Side;
	if (Drone)
	{
		Drone->Resize(Size);
	}
	Lines->AddSlot().AutoHeight().HAlign(HAlign_Center).Padding(0, 0, 0, PanelPadY)[Drone ? TSharedRef<SWidget>(Drone.ToSharedRef()) : SNew(SDroneUiPicture, Size / Side, Side, [&T, Meters = Model->Drone().Width](FDroneUiMesh& Mesh) { DroneUiPad::Craft(Mesh, T, Meters); })];
	for (const FDroneUiModel::FPair& One : Sheet)
	{
		Lines->AddSlot().AutoHeight().Padding(0, 4)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, PanelGap, 0)[SNew(SBox).WidthOverride(Label)[Text(One.Name, BodyText, T.Ink)]]
			+ SHorizontalBox::Slot().AutoWidth()[Text(One.Detail, BodyText, T.Ink, true, Wide - Label - PanelGap)]
		];
	}
	return SNew(SBox).MinDesiredHeight(Tall)[Panel(Lines)];
}

TSharedRef<SWidget> SDroneUi::Shop(double Wide, double Tall) const
{
	const FDroneUiTheme& T = Colors();
	const FString Message = Model->Effect(), Figures = Model->ShopFigures();
	// Un refus long, en grands textes, prend sa place sur le dessin, jamais plus de deux tiers.
	auto Lines = [&](const FString& Long, double Size)
	{
		int32 Out = 0;
		TArray<FString> Parts;
		Long.ParseIntoArrayLines(Parts);
		for (const FString& One : Parts)
		{
			Out += FMath::CeilToInt32(1.1 * Measure(One, Size, false) / Wide);
		}
		return Out;
	};
	double Size = BodyText;
	while (Size * Settings.TextScale > BodyText && (Lines(Message, Size) + Lines(Figures, Size)) * 1.3 * Size * Settings.TextScale > 0.62 * Tall)
	{
		Size -= 1;
	}
	Drone->Resize(FVector2D(Wide, 100));
	return SNew(SBox).HeightOverride(Tall)
	[
		Panel(SNew(SVerticalBox)
			+ SVerticalBox::Slot()[Drone.ToSharedRef()]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, PanelPadY, 0, 0)[Text(Figures, Size, T.Ink, true, Wide)]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, PanelPadY, 0, 0)[Text(Message, Size, T.Ink, false, Wide)])
	];
}

TSharedRef<SWidget> SDroneUi::Help()
{
	const FDroneUiTheme& T = Colors();
	const TSharedRef<SHorizontalBox> Line = SNew(SHorizontalBox);
	const TArray<FDroneUiModel::FPair> Gestures = Model->Help();
	double Letters = 0;
	for (const FDroneUiModel::FPair& G : Gestures)
	{
		Letters += Measure(G.Name, BodyText, true) + Measure(G.Detail, BodyText, false);
	}
	// Quatre gestes en grands textes : les réduire plutôt que perdre le retour, avec 5 % de marge pour l'arrondi au pixel.
	const double Room = Width - 2 * Margin - Gestures.Num() * (HelpGap + 11), Size = BodyText * FMath::Min(1.0, 0.95 * Room / Letters);
	for (int32 i = 0; i < Gestures.Num(); ++i)
	{
		const TSharedRef<SWidget> Pair = SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 11, 0)[Text(Gestures[i].Name, Size, T.Ink, true)]
			+ SHorizontalBox::Slot().AutoWidth()[Text(Gestures[i].Detail, Size, T.Ink)];
		// Le retour reste visible et se clique, quel que soit l'appareil.
		auto Click = [this, bBack = i == Gestures.Num() - 1]
		{
			if (bBack)
			{
				Model->Do(EDroneUiAction::Back, EDroneUiInput::Mouse);
			}
		};
		Line->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, HelpGap, 0)
		[
			SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("NoBrush")).Padding(0)
			.OnMouseButtonDown_Lambda([this, Click](const FGeometry&, const FPointerEvent& Event) { return Press(Event, false, Click); })
			.OnMouseDoubleClick_Lambda([this, Click](const FGeometry&, const FPointerEvent& Event) { return Press(Event, true, Click); })
			[Pair]
		];
	}
	return SNew(SBox).HeightOverride(HelpHeight)
	[
		SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Line)).Padding(FMargin(0, Stroke, 0, 0))
		[
			SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Panel)).Padding(FMargin(Margin, 0)).VAlign(VAlign_Center)[Line]
		]
	];
}

void SDroneUi::Rebuild()
{
	// Les réglages du pilote suivent tout de suite ; une option de lancement ne peut qu'en ajouter.
	const FDroneUiOptions& Options = Model->Prefs().Options;
	Settings.TextScale = FMath::Max(Given.TextScale, Options[EDroneUiOption::TextSize] / 100.0);
	Settings.bReducedMotion = Given.bReducedMotion || Options[EDroneUiOption::Motion] == 1;
	const FDroneUiTheme& T = Colors();
	const bool bHome = Model->Screen() != EDroneUiScreen::PreFlight, bPause = Model->Screen() == EDroneUiScreen::Pause;
	const bool bSameScreen = Shown != MAX_uint32 && ShownScreen == Model->Screen();
	if (Shown != MAX_uint32 && !bSameScreen && !Settings.bReducedMotion)
	{
		ScreenSince = FSlateApplication::Get().GetCurrentTime();
	}
	Shown = Model->Revision();
	ShownScreen = Model->Screen();
	if (ShownScreen == EDroneUiScreen::Flight)
	{
		// Toujours là pour suivre le vol, sans rien couvrir ni recevoir.
		Front.Reset();
		SetVisibility(EVisibility::SelfHitTestInvisible);
		ChildSlot[SNullWidget::NullWidget];
		return;
	}
	SetVisibility(EVisibility::Visible);
	if (Model->Extensions())
	{
		Show(SNew(SDroneUiExtensions, Model.ToSharedRef()).Settings(Settings), false);
		return;
	}

	const TArray<FDroneUiModel::FRow> Rows = Model->Rows();
	const int32 Selected = Model->Selected();
	const double Top = bHome ? HomeTop : FlightTop, RowHeight = !bHome ? FlightRow : !Model->Note().IsEmpty() || Rows.Num() > (Model->Screen() == EDroneUiScreen::Home ? 6 : 7) ? HomeSmallRow : HomeRow, Wide = MenuWidth();
	const double MenuRight = (Margin + Wide) / Unit;
	const bool bGo = !bHome && Selected == Rows.Num() - 1;
	const double RowY = (Top + Selected * RowHeight + (bGo ? GoRow : RowHeight) / 2) / Unit;

	// Ton drone : son dessin et sa fiche. Commandes : ce que lit le jeu.
	const bool bCraft = Model->Screen() == EDroneUiScreen::Hangar, bShop = Model->Screen() == EDroneUiScreen::Workshop, bBeside = bCraft || bShop || (Model->Screen() == EDroneUiScreen::Controls && Model->Controls().Device());
	if (const TSharedPtr<const FDroneSimModel> Drawing = Model->Drawing(bCraft); Drawing || bShop)
	{
		Drone = Drone ? Drone : SNew(SDroneUiDrone);
		Drone->Show(Drawing ? Drawing : Model->Drawing(true), Model->Drawing(true), Model->ChosenPieces(), T, Settings.bReducedMotion);
	}
	else
	{
		// Sa petite scène ne sert plus.
		Drone.Reset();
	}
	const double HeadBottom = Settings.TextScale > 1 ? (HeadTop + (TitleText + BodyText * Settings.TextScale) * 1.25) / Unit : 0;
	const FDroneUiScene& Layout = Scene->Show({ Model->Screen(), Model->Prefs().bNight, FMath::Max(1, Rows.Num()), Selected, bHome ? FDroneUiMap() : Model->Map(), bHome ? 0 : Model->Weather().Wind, MenuRight, RowY, HeadBottom, Options[EDroneUiOption::Colors] == 1, bBeside ? MenuRight + PanelGap / Unit : 0 }, bSameScreen && !Settings.bReducedMotion);

	const TSharedRef<SOverlay> Stage = SNew(SOverlay);
	const TSharedRef<SWidget> Head = SNew(SVerticalBox)
		// Le titre est déjà grand : il ne suit pas la taille du texte.
		+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Left)[SNew(STextBlock).Text(FText::FromString(Model->Title())).Font(Font(TitleText, true)).ColorAndOpacity(FLinearColor(T.Ink))]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)[Text(Model->Subtitle(), BodyText, T.Ink, false, Width - 2 * Margin - (bPause ? 2 * PanelPadX : 0))];
	// Sur l'image du vol, aucun texte n'est lisible sans fond.
	Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(Margin, bPause ? HeadTop - PanelPadY : HeadTop, 0, 0)[bPause ? Panel(Head) : Head];

	if (const FString Banner = Model->Banner(); !Banner.IsEmpty())
	{
		Stage->AddSlot().HAlign(HAlign_Right).VAlign(VAlign_Top).Padding(0, PanelGap, Margin, 0)[Panel(Text(Banner, BodyText, T.Ink, true, BannerWidth))];
	}

	const TSharedRef<SVerticalBox> Menu = SNew(SVerticalBox);
	for (int32 i = 0; i < Rows.Num(); ++i)
	{
		Menu->AddSlot().AutoHeight()[Row(i, Rows[i], Wide, !bHome && i == Rows.Num() - 1 ? GoRow : RowHeight)];
	}
	Menu->AddSlot().AutoHeight()[SNew(SBox).HeightOverride(Stroke)[SNew(SImage).Image(Plain()).ColorAndOpacity(FLinearColor(T.Line))]];
	Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(Margin, Top, 0, 0)[Menu];

	if (bBeside)
	{
		const double Left = Margin + Wide + PanelGap;
		Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(Left, Top, 0, 0)[bShop ? Shop(Width - Margin - Left - 2 * PanelPadX, Height - HelpHeight - Top - PanelGap) : bCraft ? Craft(Width - Margin - Left - 2 * PanelPadX, Rows.Num() * RowHeight) : Pilot(Width - Margin - Left - 2 * PanelPadX, Rows.Num() * RowHeight)];
	}
	else if (Model->Screen() == EDroneUiScreen::Home)
	{
		const TSharedRef<SHorizontalBox> Status = SNew(SHorizontalBox);
		for (const FDroneUiModel::FPair& Pair : Model->Status())
		{
			Status->AddSlot().AutoWidth().Padding(Status->NumSlots() > 0 ? HelpGap : 0, 0, 0, 0)
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()[Text(Pair.Name, BodyText, T.Ink, true)]
				+ SVerticalBox::Slot().AutoHeight()[Text(Pair.Detail, BodyText, T.Ink)]
			];
		}
		Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Bottom).Padding(Margin, 0, 0, HelpHeight + PanelGap)[Panel(Status)];
	}
	else if (const FString Note = Model->Note(); !Note.IsEmpty())
	{
		Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Bottom).Padding(Margin, 0, 0, HelpHeight + PanelGap)[Panel(Text(Note, BodyText, T.Ink, false, Width - 2 * Margin - 2 * PanelPadX))];
	}
	else if (!bHome)
	{
		const FDroneUiModel::FPair Verdict = Model->Verdict();
		// Un texte long, en grands textes, reste au-dessus de l'aide : le réduire, jamais sous la taille normale.
		auto Fit = [&](const FString& Long, double Wrap, double Tall)
		{
			double Size = BodyText;
			while (Size * Settings.TextScale > BodyText && FMath::CeilToDouble(1.1 * Measure(Long, Size, false) / Wrap) * 1.3 * Size * Settings.TextScale > Tall)
			{
				Size -= 1;
			}
			return Size;
		};
		const double Wrap = Wide - 2 * PanelPadX, VerdictTop = Top + DroneUiChoiceRows * FlightRow + GoRow + Stroke + PanelGap;
		const double Tall = Height - HelpHeight - VerdictTop - 2 * PanelPadY - 1.3 * ValueText * Settings.TextScale;
		const TSharedRef<STextBlock> Detail = Text(Verdict.Detail, Fit(Verdict.Detail, Wrap, Tall), T.Ink, false, Wrap);
		VerdictDetail = Detail;
		Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(Margin, VerdictTop, 0, 0)
		[
			SNew(SBox).WidthOverride(Wide)
			[
				Panel(SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight()[Text(Verdict.Name, ValueText, T.Ink, true)]
					+ SVerticalBox::Slot().AutoHeight()[Detail])
			]
		];

		if (!bGo)
		{
			const FString Effect = Model->Effect();
			// Près de la carte, sans sortir de l'écran ; un long texte passe à la ligne.
			double Left = Margin + Wide + 17 * Unit, Right = Width - Margin / 2;
			if (Layout.RouteX > 0)
			{
				// À gauche du trait de la route s'il y a la place, sinon du côté le plus large.
				const double RouteLeft = Margin + Wide + 6.5 * Unit, Before = (Layout.RouteX - 1.5) * Unit, After = (Layout.RouteX + 1.5) * Unit;
				const double Wanted = 1.05 * Measure(Effect, BodyText, false) + 2 * PanelPadX;
				const bool bBefore = Before - RouteLeft >= FMath::Min(Wanted, Right - After);
				Left = bBefore ? RouteLeft : After;
				Right = bBefore ? Before : Right;
			}
			const double Room = Right - Left - 2 * PanelPadX;
			const TSharedRef<SWidget> Label = Panel(Text(Effect, Layout.bLabelInSky ? Fit(Effect, Room, Height - HelpHeight - Layout.LabelY * Unit - 2 * PanelPadY) : BodyText, T.Ink, false, Room));
			Stage->AddSlot().HAlign(HAlign_Left).VAlign(Layout.bLabelInSky ? VAlign_Top : VAlign_Bottom)
				.Padding(Layout.bLabelInSky ? FMargin(Left, Layout.LabelY * Unit, 0, 0) : FMargin(Left, 0, 0, Height - Layout.LabelY * Unit))[Label];
		}
	}
	else if (const FString Message = Model->Effect(); !Message.IsEmpty())
	{
		// Détails de l'atelier : à droite des lignes, où un refus long a toute la hauteur.
		const double Left = Margin + Wide + PanelGap;
		Stage->AddSlot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(Left, Top, 0, 0)[Panel(Text(Message, BodyText, T.Ink, false, Width - Margin - Left - 2 * PanelPadX))];
	}
	Stage->AddSlot().VAlign(VAlign_Bottom)[Help()];
	Show(SNew(SOverlay) + SOverlay::Slot()[bPause ? SNullWidget::NullWidget : Scene.ToSharedRef()] + SOverlay::Slot()[Stage], bPause);
	Front = Stage;
}

void SDroneUi::Show(const TSharedRef<SWidget>& Content, bool bPause)
{
	Front = Content;
	// Scène 16:9 centrée : une fenêtre d'une autre forme garde des bandes à la couleur du fond.
	ChildSlot
	[
		SNew(SBorder).BorderImage(bPause ? FCoreStyle::Get().GetBrush("NoBrush") : Plain()).BorderBackgroundColor(FLinearColor(Colors().Back)).Padding(0)
		[
			SNew(SDPIScaler).DPIScale_Lambda([this]
				{
					const FVector2D Size(GetTickSpaceGeometry().GetLocalSize());
					return Size.X > 0 && Size.Y > 0 ? FMath::Min(Size.X / Width, Size.Y / Height) : 1.0;
				})
			[
				SNew(SBox).HAlign(HAlign_Center).VAlign(VAlign_Center)
				[
					SNew(SBox).WidthOverride(Width).HeightOverride(Height)
					[Content]
				]
			]
		]
	];
}

int32 SDroneUi::SceneBuilds() const
{
	return Scene->Builds;
}

void SDroneUi::Tick(const FGeometry&, const double Now, const float)
{
	Model->Tick(Now);
	if (!Model->UsesPad())
	{
		PadStick = FVector2D::ZeroVector;
	}
	Model->PadStick(PadStick, Now);
	if (Drone)
	{
		Drone->Turn(Model->Screen() == EDroneUiScreen::Workshop ? PadStick.X : 0);
	}
	if (Shown != Model->Revision())
	{
		Rebuild();
		// Slate a déjà mesuré cette image : sans cela, les nouveaux textes auraient une taille nulle pendant une image.
		SlatePrepass(GetTickSpaceGeometry().Scale);
	}
	else if (Model->IsLoading())
	{
		VerdictDetail->SetText(FText::FromString(Model->Verdict().Detail));
	}
	if (!Front)
	{
		return;
	}
	Front->SetRenderOpacity(ScreenSince < 0 ? 1 : FMath::Clamp((Now - ScreenSince) / ScreenSeconds, 0.0, 1.0));
}

FReply SDroneUi::OnKeyDown(const FGeometry&, const FKeyEvent& Event)
{
	const FKey Key = Event.GetKey();
	if (Key == EKeys::Gamepad_Special_Right && Model->CancelWizard())
	{
		return FReply::Handled();
	}
	if (Drone && Model->Screen() == EDroneUiScreen::Workshop && (Key == EKeys::E || (Key == EKeys::Gamepad_FaceButton_Top && Model->UsesPad())))
	{
		if (!Event.IsRepeat())
		{
			Drone->Burst();
		}
		return FReply::Handled();
	}
	const TOptional<EDroneUiAction> Action = DroneUiKeyAction(Key);
	const bool bOnce = Action == EDroneUiAction::Accept || Action == EDroneUiAction::Back;
	if (Action && !(bOnce && Event.IsRepeat()) && (!Key.IsGamepadKey() || Model->UsesPad()))
	{
		Model->Do(*Action, Key.IsGamepadKey() ? EDroneUiInput::Gamepad : EDroneUiInput::Keyboard);
	}
	// Tabulation comprise : le menu garde toujours les touches.
	return Action || Key == EKeys::Tab || Key.IsGamepadKey() ? FReply::Handled() : FReply::Unhandled();
}

FReply SDroneUi::OnKeyUp(const FGeometry&, const FKeyEvent& Event)
{
	if (DroneUiKeyAction(Event.GetKey()) != EDroneUiAction::Accept)
	{
		return FReply::Unhandled();
	}
	Model->Release();
	return FReply::Handled();
}

FReply SDroneUi::OnMouseButtonUp(const FGeometry&, const FPointerEvent&)
{
	Model->Release();
	return FReply::Handled();
}

void SDroneUi::OnMouseLeave(const FPointerEvent& Event)
{
	SCompoundWidget::OnMouseLeave(Event);
	// Relâchée hors de la fenêtre, la souris ne le dirait pas. Clavier et manette ne sont pas concernés.
	if (Event.IsMouseButtonDown(EKeys::LeftMouseButton))
	{
		Model->Release();
	}
}

FReply SDroneUi::OnAnalogValueChanged(const FGeometry&, const FAnalogInputEvent& Event)
{
	if (Model->UsesPad())
	{
		if (Event.GetKey() == EKeys::Gamepad_RightX)
		{
			PadStick.X = Event.GetAnalogValue();
		}
		else if (Event.GetKey() == EKeys::Gamepad_RightY)
		{
			PadStick.Y = Event.GetAnalogValue();
		}
	}
	return FReply::Handled();
}

FReply SDroneUi::OnMouseButtonDown(const FGeometry&, const FPointerEvent&)
{
	return FReply::Handled().SetUserFocus(AsShared());
}

FReply SDroneUi::OnMouseWheel(const FGeometry&, const FPointerEvent& Event)
{
	Model->Do(Event.GetWheelDelta() > 0 ? EDroneUiAction::Left : EDroneUiAction::Right, EDroneUiInput::Mouse);
	return FReply::Handled();
}
