// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "SDroneUiExtensions.h"

#include "Brushes/SlateColorBrush.h"
#include "DroneUiKeys.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

using namespace DroneUiStyle;

/** La liste à gauche, la fiche à droite : ce qui sera installé reste sous les yeux jusqu'à la confirmation. */
static constexpr double ListWidth = 960, SheetWidth = Width - 2 * Margin - ListWidth - PanelGap;
static constexpr double Bottom = HelpHeight + PanelGap;

static const FSlateBrush* Plain()
{
	static const FSlateColorBrush Brush(FLinearColor::White);
	return &Brush;
}

void SDroneUiExtensions::Construct(const FArguments& Args, TSharedRef<FDroneUiExtensionsScreen> InScreen)
{
	Screen = InScreen;
	Settings = Args._Settings;
	bNight = Args._Night;
	OnLeave = Args._OnLeave;
	Rebuild();
}

void SDroneUiExtensions::Leave(bool bStays)
{
	if (!bStays)
	{
		OnLeave.ExecuteIfBound();
	}
}

TSharedRef<SWidget> SDroneUiExtensions::Text(const FString& Content, double Size, FColor Color, bool bBold, double WrapAt) const
{
	// STextBlock n'interprète aucune balise : le nom choisi par un inconnu reste un nom.
	return SNew(STextBlock).Text(FText::FromString(Content)).Font(Font(Size * Settings.TextScale, bBold)).ColorAndOpacity(FLinearColor(Color)).WrapTextAt(0.97 * WrapAt).WrappingPolicy(ETextWrappingPolicy::AllowPerCharacterWrapping);
}

TSharedRef<SWidget> SDroneUiExtensions::Row(int32 Index, const FDroneUiModel::FRow& Content)
{
	const FDroneUiTheme& T = Theme(bNight);
	const bool bOn = Index == Screen->Selected();
	const FColor Ink = bOn ? T.OnActive : T.Ink;
	const TSharedRef<SHorizontalBox> Line = SNew(SHorizontalBox)
		+ SHorizontalBox::Slot().VAlign(VAlign_Center)[Text(Content.Label, ValueText, Ink, bOn)]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(PanelGap, 0, 0, 0)[Text(Content.Value, BodyText, Ink)]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(PanelGap, 0, 0, 0)[Text(Content.Count, BodyText, Ink)];
	return SNew(SBox).WidthOverride(ListWidth).MinDesiredHeight(FlightRow)
	[
		SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Line)).Padding(FMargin(0, Stroke, 0, 0))
		[
			SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(bOn ? T.Active : T.Panel)).Padding(FMargin(PanelPadX, 0)).VAlign(VAlign_Center)
			.OnMouseMove_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event)
				{
					// Comme dans SDroneUi : seul un vrai mouvement compte.
					const FVector2D At(Event.GetScreenSpacePosition());
					const bool bMoved = MouseAt.IsSet() && !At.Equals(*MouseAt) && !Event.GetCursorDelta().IsNearlyZero();
					MouseAt = At;
					if (bMoved)
					{
						Screen->Hover(Index);
					}
					return FReply::Handled();
				})
			// Pas de double clic : le second pourrait tomber sur la confirmation, à la même place.
			.OnMouseButtonDown_Lambda([this, Index](const FGeometry&, const FPointerEvent& Event)
				{
					if (Event.GetEffectingButton() == EKeys::LeftMouseButton)
					{
						Leave(Screen->Click(Index));
					}
					return FReply::Handled().SetUserFocus(AsShared());
				})
			.OnMouseDoubleClick_Lambda([](const FGeometry&, const FPointerEvent&) { return FReply::Handled(); })
			[Line]
		]
	];
}

void SDroneUiExtensions::Rebuild()
{
	const FDroneUiTheme& T = Theme(bNight);
	Shown = Screen->Revision();

	const TSharedRef<SScrollBox> List = SNew(SScrollBox);
	const TArray<FDroneUiModel::FRow> Rows = Screen->Rows();
	TSharedPtr<SWidget> Aimed;
	for (int32 i = 0; i < Rows.Num(); ++i)
	{
		const TSharedRef<SWidget> One = Row(i, Rows[i]);
		Aimed = i == Screen->Selected() ? One.ToSharedPtr() : Aimed;
		List->AddSlot()[One];
	}
	if (Aimed)
	{
		List->ScrollDescendantIntoView(Aimed, false);
	}

	const TSharedRef<SVerticalBox> Sheet = SNew(SVerticalBox);
	const TArray<FString> Details = Screen->Details();
	for (int32 i = 0; i < Details.Num(); ++i)
	{
		// Qui l'a signée vient toujours en premier, en gras.
		Sheet->AddSlot().AutoHeight().Padding(0, i ? PanelPadY : 0, 0, 0)[Text(Details[i], BodyText, T.Ink, i == 0, SheetWidth - 2 * PanelPadX)];
	}

	const TSharedRef<SHorizontalBox> Help = SNew(SHorizontalBox);
	for (const FDroneUiModel::FPair& Pair : Screen->Help())
	{
		Help->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 11, 0)[Text(Pair.Name, BodyText, T.Ink, true)];
		Help->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, HelpGap, 0)[Text(Pair.Detail, BodyText, T.Ink)];
	}

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()[SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Back))]
		+ SOverlay::Slot().Padding(Margin, HeadTop, Margin, Bottom)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight()[SNew(STextBlock).Text(FText::FromString(Screen->Title())).Font(Font(ValueText * 1.4, true)).ColorAndOpacity(FLinearColor(T.Ink)).AutoWrapText(true)]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, PanelGap)[Text(Screen->Subtitle(), BodyText, T.Ink, false, Width - 2 * Margin)]
			+ SVerticalBox::Slot().FillHeight(1)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, PanelGap, 0)[SNew(SBox).WidthOverride(ListWidth)[List]]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Top)
				[
					SNew(SBox).WidthOverride(SheetWidth).Visibility(Details.IsEmpty() ? EVisibility::Collapsed : EVisibility::Visible)
					[
						SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Panel)).Padding(FMargin(PanelPadX, PanelPadY))[Sheet]
					]
				]
			]
		]
		+ SOverlay::Slot().VAlign(VAlign_Bottom)
		[
			SNew(SBox).HeightOverride(HelpHeight)
			[
				SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Line)).Padding(FMargin(0, Stroke, 0, 0))
				[
					SNew(SBorder).BorderImage(Plain()).BorderBackgroundColor(FLinearColor(T.Panel)).Padding(FMargin(Margin, 0)).VAlign(VAlign_Center)[Help]
				]
			]
		]
	];
}

void SDroneUiExtensions::Tick(const FGeometry&, const double, const float)
{
	Screen->Tick();
	if (Shown != Screen->Revision())
	{
		Rebuild();
		SlatePrepass(GetTickSpaceGeometry().Scale);
	}
}

FReply SDroneUiExtensions::OnKeyDown(const FGeometry&, const FKeyEvent& Event)
{
	const FKey Key = Event.GetKey();
	const TOptional<EDroneUiAction> Action = DroneUiKeyAction(Key);
	const bool bOnce = Action == EDroneUiAction::Accept || Action == EDroneUiAction::Back;
	if (Action && !(bOnce && Event.IsRepeat()))
	{
		Do(*Action);
	}
	return Action || Key == EKeys::Tab || Key.IsGamepadKey() ? FReply::Handled() : FReply::Unhandled();
}
