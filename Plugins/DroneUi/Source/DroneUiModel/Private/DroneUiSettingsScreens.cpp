// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Écrans ouverts depuis les réglages : commandes, étalonnage, image, son, affichage en vol et accessibilité. */
#include "DroneUiModel.h"

/** Une image qui ne s'affiche pas ne peut pas être validée : l'ancienne revient seule. */
static constexpr double TrialSeconds = 15;

namespace
{
enum EControlsRow { DeviceRow, WizardRow, ModeRow, FirstStickRow, DeadZoneRow = FirstStickRow + 4 };
enum EImageRow { WindowRow, SizeRow, ApplyRow, FirstImageOption };
constexpr int32 ImageOptions = (int32)EDroneUiOption::General;

/** Le fantôme, gardé à part dans les réglages, vient avant les éléments. */
constexpr int32 GhostRow = 0;

/** Sans mode de manches à choisir, sa ligne n'existe pas. */
int32 ControlsRow(const FDroneUiControls& Live, int32 Row)
{
	return !Live.Mode && Row >= ModeRow ? Row + 1 : Row;
}

EDroneUiOption OptionOf(EDroneUiScreen Screen, int32 Row)
{
	return Screen == EDroneUiScreen::Sound ? EDroneUiOption(ImageOptions + Row)
		: Screen == EDroneUiScreen::Osd	   ? EDroneUiOption((int32)EDroneUiOption::Osd + Row - 1)
		: Screen == EDroneUiScreen::Access ? EDroneUiOption((int32)EDroneUiOption::TextSize + Row)
										   : EDroneUiOption(Row - FirstImageOption);
}
}

int32 FDroneUiControls::Face(int32 Button) const
{
	// Le noyau Linux nomme les boutons par leur place, sauf pour les manettes de type Xbox, où haut et gauche sont échangés.
	// Marques autres que Sony et Nintendo : prises pour ce type [supposé].
	const bool bByPlace = Device() && (Device()->Key.StartsWith(TEXT("054c:")) || Device()->Key.StartsWith(TEXT("057e:")));
	switch (Button)
	{
	case 0x130:
		return 2;
	case 0x131:
		return 1;
	case 0x133:
		return bByPlace ? 0 : 3;
	case 0x134:
		return bByPlace ? 3 : 0;
	default:
		return INDEX_NONE;
	}
}

int32 FDroneUiModel::ControlsFocus() const
{
	const int32 Row = ControlsRow(Live, Selected());
	return Row == ModeRow || Row == DeadZoneRow ? FDroneUiControls::Both : Row >= FirstStickRow ? Row - FirstStickRow : INDEX_NONE;
}

int32 FDroneUiModel::MoreCount() const
{
	if (IsDeep())
	{
		return DeepCount();
	}
	if (IsShop())
	{
		return ShopCount();
	}
	switch (Current)
	{
	case EDroneUiScreen::Controls:
		return (Live.Device() && Live.Device()->bGamepad ? DeadZoneRow + 1 : DeadZoneRow) - !Live.Mode;
	case EDroneUiScreen::Wizard:
		return Live.bOptional ? 3 : 2;
	case EDroneUiScreen::Image:
		return Trial ? 2 : FirstImageOption + ImageOptions;
	case EDroneUiScreen::Sound:
		return (int32)EDroneUiOption::Osd - ImageOptions;
	case EDroneUiScreen::Osd:
		return 1 + (int32)EDroneUiOption::TextSize - (int32)EDroneUiOption::Osd;
	default:
		return DroneUiOptionCount - (int32)EDroneUiOption::TextSize;
	}
}

TArray<FIntPoint> FDroneUiModel::Sizes() const
{
	TArray<FIntPoint> Out = Backend->WindowSizes(Draft.bFullscreen);
	Out.AddUnique(Draft.Size);
	Out.Sort([](const FIntPoint& A, const FIntPoint& B) { return A.X != B.X ? A.X < B.X : A.Y < B.Y; });
	return Out;
}

TArray<FString> FDroneUiModel::MoreOptions(int32 Row) const
{
	if (IsDeep())
	{
		return DeepOptions(Row);
	}
	if (IsShop())
	{
		return ShopOptions(Row);
	}
	TArray<FString> Out;
	if (Current == EDroneUiScreen::Osd && Row == GhostRow)
	{
		return { Texts.Get(TEXT("reglages.fantome.oui")), Texts.Get(TEXT("reglages.fantome.non")) };
	}
	if (Current == EDroneUiScreen::Controls)
	{
		Row = ControlsRow(Live, Row);
		if (Row == ModeRow)
		{
			for (int32 i = 1; i <= 4; ++i)
			{
				Out.Add(Texts.Get(FString::Printf(TEXT("commandes.mode.%d"), i)));
			}
		}
		else if (Row == DeviceRow)
		{
			for (const FDroneUiPilotDevice& One : Live.Devices)
			{
				Out.Add(DroneUiShortName(One.Name));
			}
		}
		else if (Row >= FirstStickRow && Live.Device())
		{
			if (Row != DeadZoneRow)
			{
				return { Texts.Get(TEXT("commandes.normal")), Texts.Get(TEXT("commandes.inverse")) };
			}
			for (int32 i = 0; i <= 20; ++i)
			{
				Out.Add(Texts.Get(TEXT("commun.pourcent"), { { TEXT("n"), LexToString(i) } }));
			}
		}
		return Out;
	}
	if (Current == EDroneUiScreen::Wizard || (Current == EDroneUiScreen::Image && (Trial || Row == ApplyRow)))
	{
		return Out;
	}
	if (Current == EDroneUiScreen::Image && Row == WindowRow)
	{
		return { Texts.Get(TEXT("image.fenetre.non")), Texts.Get(TEXT("image.fenetre.plein")) };
	}
	if (Current == EDroneUiScreen::Image && Row == SizeRow)
	{
		for (const FIntPoint& One : Sizes())
		{
			Out.Add(FString::Printf(TEXT("%d × %d"), One.X, One.Y));
		}
		return Out;
	}
	const FDroneUiOptionInfo& Info = DroneUiOption(OptionOf(Current, Row));
	for (const int32 Value : Info.Values)
	{
		const FString N = LexToString(Value);
		Out.Add(Info.Named.Contains(Value) ? Texts.Get(FString(Info.Text) + TEXT(".") + N) : Texts.Get(Info.Unit, { { TEXT("n"), N } }));
	}
	return Out;
}

int32 FDroneUiModel::MoreRank(int32 Row) const
{
	if (IsDeep())
	{
		return DeepRank(Row);
	}
	if (IsShop())
	{
		return ShopRank(Row);
	}
	if (Current == EDroneUiScreen::Osd && Row == GhostRow)
	{
		return !Pilot.bGhost;
	}
	if (Current == EDroneUiScreen::Controls)
	{
		Row = ControlsRow(Live, Row);
		return Row == ModeRow ? Live.Mode - 1
			: Row == DeviceRow ? (Pilot.Device.IsEmpty() ? Live.Used : Live.Devices.IndexOfByPredicate([&](const FDroneUiPilotDevice& D) { return D.Key.Equals(Pilot.Device, ESearchCase::CaseSensitive); }))
			: Row == DeadZoneRow ? Live.DeadZone
			: Row >= FirstStickRow ? Live.bInverted[Row - FirstStickRow]
									: 0;
	}
	if (Current == EDroneUiScreen::Wizard)
	{
		return 0;
	}
	if (Current == EDroneUiScreen::Image && Row < FirstImageOption)
	{
		return Row == WindowRow ? Draft.bFullscreen : Row == SizeRow ? Sizes().IndexOfByKey(Draft.Size) : 0;
	}
	const EDroneUiOption Option = OptionOf(Current, Row);
	return DroneUiOption(Option).Values.IndexOfByKey(Pilot.Options[Option]);
}

void FDroneUiModel::SetMoreRank(int32 Row, int32 To)
{
	if (IsDeep())
	{
		SetDeepRank(Row, To);
	}
	else if (IsShop())
	{
		SetShopRank(Row, To);
	}
	else if (Current == EDroneUiScreen::Osd && Row == GhostRow)
	{
		Pilot.bGhost = To == 0;
	}
	else if (Current == EDroneUiScreen::Controls)
	{
		Row = ControlsRow(Live, Row);
		if (Row == ModeRow)
		{
			Backend->Control(EDroneUiControl::Mode, To + 1);
		}
		else if (Row == DeviceRow)
		{
			Pilot.Device = Live.Devices[To].Key;
		}
		else if (Row == DeadZoneRow)
		{
			Backend->Control(EDroneUiControl::DeadZone, To);
		}
		else
		{
			Backend->Control(EDroneUiControl::Invert, Row - FirstStickRow);
		}
	}
	else if (Current == EDroneUiScreen::Image && Row == WindowRow)
	{
		Draft.bFullscreen = To == 1;
		// Une taille de fenêtre n'existe pas forcément en plein écran, ni l'inverse.
		const TArray<FIntPoint> All = Backend->WindowSizes(Draft.bFullscreen);
		if (All.Num() && !All.Contains(Draft.Size))
		{
			Draft.Size = All.Last();
		}
	}
	else if (Current == EDroneUiScreen::Image && Row == SizeRow)
	{
		Draft.Size = Sizes()[To];
	}
	else
	{
		const EDroneUiOption Option = OptionOf(Current, Row);
		Pilot.Options[Option] = DroneUiOption(Option).Values[To];
	}
}

void FDroneUiModel::OpenMore(EDroneUiScreen Screen)
{
	Open(Screen);
	Chosen[(int32)Screen] = 0;
	Draft = Backend->Window();
}

void FDroneUiModel::MoreAccept()
{
	const int32 Row = Selected();
	if (IsDeep())
	{
		DeepAccept();
	}
	else if (IsShop())
	{
		ShopAccept();
	}
	else if (IsEditing())
	{
		BeforeEdit.Reset();
	}
	else if (Current == EDroneUiScreen::Wizard)
	{
		const bool bDone = Live.Step == EDroneUiStep::Done;
		if (Row == MoreCount() - 1)
		{
			Backend->Control(EDroneUiControl::Cancel);
		}
		else
		{
			Backend->Control(Row == 1 ? EDroneUiControl::Skip : bDone ? EDroneUiControl::Save : EDroneUiControl::Confirm);
		}
	}
	else if (Trial)
	{
		if (Row == 0)
		{
			Pilot.Window = Draft;
			Trial.Reset();
			Chosen[(int32)Current] = ApplyRow;
		}
		else
		{
			EndTrial();
		}
	}
	else if (Current == EDroneUiScreen::Controls && Row == WizardRow)
	{
		if (Live.Device())
		{
			Backend->Control(EDroneUiControl::Start);
		}
		else
		{
			Notify({ TEXT("refus.appareil"), {} });
		}
	}
	else if (Current == EDroneUiScreen::Controls && Row >= ModeRow)
	{
		// Enregistré aussitôt avec l'étalonnage : rien à garder ou à annuler.
		ChangeValue(1);
	}
	else if (Current == EDroneUiScreen::Image && Row == ApplyRow)
	{
		if (Draft == Backend->Window())
		{
			Notify({ TEXT("image.inchangee"), {} });
		}
		else
		{
			Trial = FDroneUiTrial{ Backend->Window() };
			if (!Pilot.Window.IsChosen())
			{
				// Jeu quitté pendant l'essai : Unreal garde la taille essayée, et seule celle d'interface.toml passe devant au lancement.
				Pilot.Window = Trial->Before;
			}
			Chosen[(int32)Current] = 0;
			Backend->SetWindow(Draft);
		}
	}
	else if (Options(Row).Num() > (Rank(Row) == INDEX_NONE ? 0 : 1))
	{
		BeforeEdit = Pilot;
		BeforeDraft = Draft;
	}
}

void FDroneUiModel::MoreBack()
{
	if (IsDeep())
	{
		DeepBack();
	}
	else if (IsShop())
	{
		ShopBack();
	}
	else if (Current == EDroneUiScreen::Wizard)
	{
		Backend->Control(EDroneUiControl::Cancel);
	}
	else if (Trial)
	{
		EndTrial();
	}
	else
	{
		BackToSettings();
	}
}

void FDroneUiModel::BackToSettings()
{
	if (bFromHangar)
	{
		Open(EDroneUiScreen::Hangar);
		return;
	}
	const int32 Row = DroneUiSettings + (int32)Current - (int32)EDroneUiScreen::Controls;
	Open(EDroneUiScreen::Settings);
	Chosen[(int32)EDroneUiScreen::Settings] = Row;
}

void FDroneUiModel::EndTrial()
{
	Draft = Trial->Before;
	Trial.Reset();
	Chosen[(int32)EDroneUiScreen::Image] = ApplyRow;
	Backend->SetWindow(Draft);
}

bool FDroneUiModel::CancelWizard()
{
	if (Current != EDroneUiScreen::Wizard)
	{
		return false;
	}
	Backend->Control(EDroneUiControl::Cancel);
	SyncMore();
	return true;
}

void FDroneUiModel::SyncMore()
{
	if (!(Pilot.Options == Applied))
	{
		Applied = Pilot.Options;
		Backend->ApplyOptions(Applied);
	}
	SyncTuner();
	SyncBench();
	SyncShop();
	if (Current != EDroneUiScreen::Controls && Current != EDroneUiScreen::Wizard)
	{
		return;
	}
	if (!Pilot.Device.Equals(ChosenDevice, ESearchCase::CaseSensitive))
	{
		ChosenDevice = Pilot.Device;
		Backend->ChooseDevice(ChosenDevice);
	}
	FDroneUiControls Now = Backend->Controls();
	if (Now == Live)
	{
		return;
	}
	++Changes;
	const bool bStep = Now.Step != Live.Step || Now.bWizard != Live.bWizard, bSaved = Now.Saves > Live.Saves && Live.bWizard && !Now.bWizard;
	const int32 Line = ControlsRow(Live, Chosen[(int32)EDroneUiScreen::Controls]);
	Live = MoveTemp(Now);
	// Manette débranchée ou rebranchée : la ligne du mode va et vient, le choix reste sur la même voie.
	Chosen[(int32)EDroneUiScreen::Controls] = Live.Mode || Line <= ModeRow ? Line : Line - 1;
	const EDroneUiScreen Next = Live.bWizard ? EDroneUiScreen::Wizard : EDroneUiScreen::Controls;
	if (Current != Next)
	{
		BeforeEdit.Reset();
		Open(Next);
	}
	if (Current == EDroneUiScreen::Wizard && bStep)
	{
		Chosen[(int32)Current] = 0;
	}
	if (bSaved)
	{
		Notify({ TEXT("commandes.enregistre"), {} });
	}
	int32& Row = Chosen[(int32)Current];
	Row = FMath::Min(Row, MoreCount() - 1);
}

void FDroneUiModel::TickTrial(double Now)
{
	if (!Trial)
	{
		return;
	}
	if (Trial->End == 0)
	{
		Trial->End = Now + TrialSeconds;
	}
	const int32 Left = FMath::CeilToInt32(Trial->End - Now);
	if (Left <= 0)
	{
		EndTrial();
		Notify({ TEXT("image.revenue"), {} });
	}
	else if (Left != Trial->Left)
	{
		Trial->Left = Left;
		++Changes;
	}
}

FString FDroneUiModel::MoreLabel(int32 Row) const
{
	static const TCHAR* Controls[] = { TEXT("commandes.appareil"), TEXT("commandes.etalonner"), TEXT("commandes.disposition"), TEXT("commandes.roulis"), TEXT("commandes.tangage"), TEXT("commandes.gaz"), TEXT("commandes.lacet"), TEXT("commandes.zone_morte") };
	static const TCHAR* Image[] = { TEXT("image.fenetre"), TEXT("image.definition"), TEXT("image.essayer") };
	if (IsDeep())
	{
		return DeepLabel(Row);
	}
	if (IsShop())
	{
		return ShopLabel(Row);
	}
	switch (Current)
	{
	case EDroneUiScreen::Osd:
		return Texts.Get(Row == GhostRow ? TEXT("reglages.fantome") : DroneUiOption(OptionOf(Current, Row)).Text);
	case EDroneUiScreen::Controls:
		return Texts.Get(Controls[ControlsRow(Live, Row)]);
	case EDroneUiScreen::Wizard:
		return Texts.Get(Row == MoreCount() - 1 ? TEXT("etalonnage.abandonner") : Row == 1 ? TEXT("etalonnage.passer") : Live.Step == EDroneUiStep::Done ? TEXT("etalonnage.enregistrer") : TEXT("etalonnage.valider"));
	case EDroneUiScreen::Image:
		if (Trial)
		{
			return Texts.Get(Row == 0 ? TEXT("image.garder") : TEXT("image.revenir"));
		}
		if (Row < FirstImageOption)
		{
			return Texts.Get(Image[Row]);
		}
		[[fallthrough]];
	default:
		return Texts.Get(DroneUiOption(OptionOf(Current, Row)).Text);
	}
}

FString FDroneUiModel::MoreValue(int32 Row) const
{
	if (IsDeep())
	{
		return DeepValue(Row);
	}
	if (IsShop())
	{
		return ShopValue(Row);
	}
	if (Current == EDroneUiScreen::Settings)
	{
		return Texts.Get(TEXT("reglages.ouvrir"));
	}
	if (Current == EDroneUiScreen::Controls)
	{
		const FDroneUiPilotDevice* Device = Live.Device();
		if (Row == DeviceRow)
		{
			return Texts.Get(TEXT("commandes.aucun"));
		}
		if (Row != WizardRow || !Device)
		{
			return Texts.Get(TEXT("commun.vide"));
		}
		return Texts.Get(Device->State == EDroneUiCalibration::Calibrated ? TEXT("commandes.etat.etalonne") : Device->bGamepad ? TEXT("commandes.etat.manette") : TEXT("commandes.etat.radio"));
	}
	return Current == EDroneUiScreen::Image && !Trial ? Texts.Get(Draft == Backend->Window() ? TEXT("image.essayer.non") : TEXT("image.essayer.oui")) : FString();
}

FString FDroneUiModel::StickText(int32 Row) const
{
	const int32 Stick = ControlsRow(Live, Row) - FirstStickRow;
	return Current == EDroneUiScreen::Controls && Stick >= 0 && Stick < 4 && Live.bHasSticks ? Texts.Get(TEXT("commun.pourcent"), { { TEXT("n"), FString::Printf(TEXT("%+d"), Live.Sticks[Stick]) } }) : FString();
}

FString FDroneUiModel::MoreTitle() const
{
	if (IsDeep())
	{
		return DeepTitle();
	}
	if (IsShop())
	{
		return Texts.Get(Current == EDroneUiScreen::Workshop ? TEXT("accueil.atelier") : TEXT("atelier.details"));
	}
	switch (Current)
	{
	case EDroneUiScreen::Controls:
		return Texts.Get(TEXT("reglages.commandes"));
	case EDroneUiScreen::Wizard:
		return Texts.Get(FString::Printf(TEXT("etape.%d"), (int32)Live.Step));
	case EDroneUiScreen::Image:
		return Texts.Get(TEXT("reglages.image"));
	case EDroneUiScreen::Osd:
		return Texts.Get(TEXT("osd.titre"));
	case EDroneUiScreen::Access:
		return Texts.Get(TEXT("acces.titre"));
	default:
		return Texts.Get(TEXT("reglages.son"));
	}
}

FString FDroneUiModel::MoreSubtitle() const
{
	// Avant et après restent lisibles : un message se met à côté des lignes.
	if (IsShop())
	{
		return ShopSubtitle();
	}
	if (Notice)
	{
		return Texts.Get(Notice->Key, Notice->Values);
	}
	if (IsDeep())
	{
		return DeepSubtitle();
	}
	switch (Current)
	{
	case EDroneUiScreen::Controls:
		return Texts.Get(Live.Note ? FString::Printf(TEXT("commandes.note.%d"), Live.Note) : FString(TEXT("commandes.sous_titre")));
	case EDroneUiScreen::Wizard:
		return Live.Note			? Texts.Get(FString::Printf(TEXT("commandes.note.%d"), Live.Note))
			: Live.Gesture			? Texts.Get(FString::Printf(TEXT("geste.%d"), Live.Gesture))
									: Texts.Get(FString::Printf(TEXT("etape.%d.detail"), (int32)Live.Step));
	case EDroneUiScreen::Image:
		return Trial ? Texts.Get(TEXT("image.essai"), { { TEXT("secondes"), LexToString(Trial->Left) } }) : Texts.Get(TEXT("image.sous_titre"));
	case EDroneUiScreen::Osd:
		return Texts.Get(TEXT("osd.sous_titre"));
	case EDroneUiScreen::Access:
		return Texts.Get(TEXT("acces.sous_titre"));
	default:
		return Texts.Get(TEXT("son.sous_titre"));
	}
}
