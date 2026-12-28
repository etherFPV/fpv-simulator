// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "SDroneUiLessons.h"

#include "Brushes/SlateColorBrush.h"
#include "DroneUiKeys.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SDPIScaler.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

using namespace DroneUiStyle;

/** Nom, puis état : plus large que l'accueil, l'état d'une leçon est une phrase. */
static constexpr double LessonsWidth = Width - 2 * Margin, NameWidth = 720;

static const FSlateBrush* White()
{
	static const FSlateColorBrush Brush(FLinearColor::White);
	return &Brush;
}

void SDroneUiLessons::Construct(const FArguments& Args, TSharedRef<FDroneUiLessonsModel> InModel)
{
	Model = InModel;
	Settings = Args._Settings;
	Theme = Args._Theme;
	OnClosed = Args._OnClosed;
	Rebuild();
}

TSharedRef<SWidget> SDroneUiLessons::Text(const FString& Content, double Size, FColor Color, bool bBold, double WrapAt) const
{
	return SNew(STextBlock).Text(FText::FromString(Content)).Font(Font(Size * Settings.TextScale, bBold)).ColorAndOpacity(FLinearColor(Color)).WrapTextAt(0.97 * WrapAt);
}

TSharedRef<SWidget> SDroneUiLessons::Panel(TSharedRef<SWidget> Content) const
{
	return SNew(SBorder).BorderImage(White()).BorderBackgroundColor(FLinearColor(Theme.Panel)).Padding(FMargin(PanelPadX, PanelPadY))[Content];
}

TSharedRef<SWidget> SDroneUiLessons::Row(int32 Index, const FDroneUiLessonsModel::FRow& Content)
{
	const bool bOn = Index == Model->Selected();
	const FColor Ink = bOn ? Theme.OnActive : Theme.Ink;
	return SNew(SBorder).BorderImage(White()).BorderBackgroundColor(FLinearColor(Theme.Line)).Padding(FMargin(0, Stroke, 0, 0))
	[
		SNew(SBorder).BorderImage(White()).BorderBackgroundColor(FLinearColor(bOn ? Theme.Active : Theme.Panel)).Padding(FMargin(PanelPadX, PanelPadY))
		.OnMouseMove_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event)
			{
				// Slate rejoue la position du curseur quand l'écran change : seul un vrai mouvement compte.
				if (!Event.GetCursorDelta().IsNearlyZero())
				{
					Model->Hover(Index);
				}
				return FReply::Handled();
			})
		.OnMouseButtonDown_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event)
			{
				if (Event.GetEffectingButton() == EKeys::LeftMouseButton)
				{
					Model->Click(Index);
				}
				return FReply::Handled().SetUserFocus(AsShared());
			})
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[SNew(SBox).WidthOverride(NameWidth)[Text(Content.Label, ValueText, Ink, bOn, NameWidth)]]
			+ SHorizontalBox::Slot().VAlign(VAlign_Center).Padding(PanelGap, 0, 0, 0)[Text(Content.Value, BodyText, Ink, false, LessonsWidth - NameWidth - PanelGap - 2 * PanelPadX)]
		]
	];
}

void SDroneUiLessons::Rebuild()
{
	Shown = Model->Revision();
	if (Model->Screen() == EDroneUiLessonScreen::Flight)
	{
		// Toujours là pour suivre le vol, sans rien couvrir ni recevoir.
		SetVisibility(EVisibility::SelfHitTestInvisible);
		ChildSlot[SNullWidget::NullWidget];
		return;
	}
	SetVisibility(EVisibility::Visible);
	const bool bPause = Model->Screen() == EDroneUiLessonScreen::Pause;
	const TSharedRef<SVerticalBox> Stage = SNew(SVerticalBox);
	// Sur l'image du vol, aucun texte n'est lisible sans fond.
	Stage->AddSlot().AutoHeight()
	[
		Panel(SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight()[Text(Model->Title(), EntryText, Theme.Ink, true, LessonsWidth)]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)[Text(Model->Subtitle(), BodyText, Theme.Ink, false, LessonsWidth - 2 * PanelPadX)])
	];
	const TArray<FDroneUiLessonsModel::FRow> Rows = Model->Rows();
	const TSharedRef<SVerticalBox> Menu = SNew(SVerticalBox);
	for (int32 i = 0; i < Rows.Num(); ++i)
	{
		Menu->AddSlot().AutoHeight()[Row(i, Rows[i])];
	}
	Stage->AddSlot().AutoHeight().Padding(0, PanelGap, 0, 0)[Menu];
	if (Model->Screen() == EDroneUiLessonScreen::List)
	{
		Stage->AddSlot().AutoHeight().Padding(0, PanelGap, 0, 0)[Panel(Text(Model->Limits(), BodyText, Theme.Ink, false, LessonsWidth - 2 * PanelPadX))];
	}
	// Scène 16:9 centrée, à la même échelle que les autres menus.
	ChildSlot
	[
		SNew(SBorder).BorderImage(White()).BorderBackgroundColor(bPause ? FLinearColor::Transparent : FLinearColor(Theme.Back)).Padding(0)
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
					[
						SNew(SOverlay) + SOverlay::Slot().VAlign(VAlign_Top).Padding(FMargin(Margin, HeadTop))[Stage]
					]
				]
			]
		]
	];
}

void SDroneUiLessons::Tick(const FGeometry&, const double Now, const float)
{
	Model->Tick();
	Model->PadStick(PadStick, Now);
	if (Model->IsClosed())
	{
		// Peut retirer ce widget : rien après.
		OnClosed.ExecuteIfBound();
		return;
	}
	if (Shown != Model->Revision())
	{
		Rebuild();
		// Slate a déjà mesuré cette image : sans cela, les nouveaux textes auraient une taille nulle pendant une image.
		SlatePrepass(GetTickSpaceGeometry().Scale);
	}
}

FReply SDroneUiLessons::OnKeyDown(const FGeometry&, const FKeyEvent& Event)
{
	const FKey Key = Event.GetKey();
	const TOptional<EDroneUiAction> Action = DroneUiKeyAction(Key);
	const bool bOnce = Action == EDroneUiAction::Accept || Action == EDroneUiAction::Back;
	if (Action && !(bOnce && Event.IsRepeat()))
	{
		Model->Do(*Action);
	}
	// Tabulation comprise : l'écran garde toujours les touches.
	return Action || Key == EKeys::Tab || Key.IsGamepadKey() ? FReply::Handled() : FReply::Unhandled();
}

FReply SDroneUiLessons::OnAnalogValueChanged(const FGeometry&, const FAnalogInputEvent& Event)
{
	if (Event.GetKey() == EKeys::Gamepad_RightX)
	{
		PadStick.X = Event.GetAnalogValue();
	}
	else if (Event.GetKey() == EKeys::Gamepad_RightY)
	{
		PadStick.Y = Event.GetAnalogValue();
	}
	return FReply::Handled();
}
