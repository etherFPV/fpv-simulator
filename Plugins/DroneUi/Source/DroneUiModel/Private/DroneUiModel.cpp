// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiModel.h"

static const TCHAR* EntryKey(EDroneUiEntry Entry)
{
	static const TCHAR* Keys[] = { TEXT("accueil.voler"), TEXT("accueil.lecons"), TEXT("accueil.atelier"), TEXT("accueil.formation"), TEXT("accueil.reglages"), TEXT("accueil.quitter") };
	return Keys[(int32)Entry];
}

/** Un nom vient d'un fichier : une seule ligne, coupée à une longueur fixe. */
static FString ShortName(const FString& Name)
{
	constexpr int32 Max = 28;
	FString Out;
	for (const TCHAR C : Name)
	{
		Out += FChar::IsControl(C) ? TEXT(' ') : C;
	}
	return Out.Len() > Max ? Out.Left(Max - 1) + TEXT("…") : Out;
}

FDroneUiModel::FDroneUiModel(TSharedRef<IDroneUiBackend> InBackend, FDroneUiTexts InTexts)
	: Backend(InBackend), Texts(MoveTemp(InTexts)), Entries(InBackend->Entries())
{
	Refresh();
	if (LastDevice != EDroneUiDevice::None)
	{
		LastInput = LastDevice == EDroneUiDevice::Radio ? EDroneUiInput::Radio : EDroneUiInput::Gamepad;
	}
}

void FDroneUiModel::Refresh()
{
	const EDroneUiDevice Device = Backend->Device();
	const bool bCalibrated = Backend->IsCalibrated();
	const EDroneUiBetaflight Betaflight = Backend->Betaflight();
	if (Device != LastDevice || bCalibrated != bLastCalibrated || Betaflight != LastBetaflight)
	{
		LastDevice = Device;
		bLastCalibrated = bCalibrated;
		LastBetaflight = Betaflight;
		++Changes;
	}
	auto Clamp = [this](EDroneUiRow Row, int32 Count)
	{
		if (Chosen[Row] > 0 && Chosen[Row] >= Count)
		{
			Chosen[Row] = 0;
			++Changes;
		}
	};
	Clamp(EDroneUiRow::Map, Backend->Maps().Num());
	Clamp(EDroneUiRow::Drone, Backend->Drones().Num());
}

const FDroneUiMap& FDroneUiModel::Map() const
{
	static const FDroneUiMap None{};
	const int32 Index = Chosen[EDroneUiRow::Map];
	return Backend->Maps().IsValidIndex(Index) ? Backend->Maps()[Index] : None;
}

const FDroneUiDrone& FDroneUiModel::Drone() const
{
	static const FDroneUiDrone None{};
	const int32 Index = Chosen[EDroneUiRow::Drone];
	return Backend->Drones().IsValidIndex(Index) ? Backend->Drones()[Index] : None;
}

int32 FDroneUiModel::RowCount() const
{
	return Current == EDroneUiScreen::Home ? Entries.Num() : DroneUiChoiceRows + 1;
}

TArray<FString> FDroneUiModel::Options(EDroneUiRow Row) const
{
	TArray<FString> Out;
	switch (Row)
	{
	case EDroneUiRow::World:
		return { Texts.Get(TEXT("vol.monde.terre")) };
	case EDroneUiRow::Map:
		for (const FDroneUiMap& M : Backend->Maps())
		{
			Out.Add(ShortName(M.Name));
		}
		return Out;
	case EDroneUiRow::Drone:
		for (const FDroneUiDrone& D : Backend->Drones())
		{
			Out.Add(ShortName(D.Name));
		}
		return Out;
	case EDroneUiRow::Weather:
		return { Texts.Get(TEXT("vol.meteo.calme")) };
	case EDroneUiRow::Mode:
		return { Texts.Get(TEXT("vol.mode.chrono")), Texts.Get(TEXT("vol.mode.libre")) };
	case EDroneUiRow::Damage:
		return { Texts.Get(TEXT("vol.degats.non")), Texts.Get(TEXT("vol.degats.simples")) };
	default:
		return Out;
	}
}

void FDroneUiModel::Do(EDroneUiAction Action, EDroneUiInput From)
{
	++Changes;
	LastInput = From;
	Notice.Reset();
	if (bLoading && Action != EDroneUiAction::Back)
	{
		return;
	}
	const int32 Step = Action == EDroneUiAction::Up || Action == EDroneUiAction::Left ? -1 : 1;
	switch (Action)
	{
	case EDroneUiAction::Up:
	case EDroneUiAction::Down:
		if (IsEditing())
		{
			ChangeValue(Step);
		}
		else
		{
			int32& Row = Current == EDroneUiScreen::Home ? HomeRow : FlightRow;
			Row = FMath::Clamp(Row + Step, 0, RowCount() - 1);
		}
		break;
	case EDroneUiAction::Left:
	case EDroneUiAction::Right:
		ChangeValue(Step);
		break;
	case EDroneUiAction::Accept:
		Accept();
		break;
	case EDroneUiAction::Back:
		Back();
		break;
	}
	Refresh();
}

void FDroneUiModel::ChangeValue(int32 Step)
{
	const EDroneUiRow Row = (EDroneUiRow)FlightRow;
	const int32 Count = Current == EDroneUiScreen::PreFlight ? Options(Row).Num() : 0;
	if (Count < 2)
	{
		return;
	}
	Chosen[Row] = (Chosen[Row] + Step + Count) % Count;
	bDamageChosen |= Row == EDroneUiRow::Damage;
	if (!bDamageChosen)
	{
		Chosen[EDroneUiRow::Damage] = (int32)(Chosen.Mode() == EDroneUiMode::Free ? EDroneUiDamage::Simplified : EDroneUiDamage::Off);
	}
}

void FDroneUiModel::Accept()
{
	if (Current == EDroneUiScreen::Home)
	{
		switch (Entries[HomeRow])
		{
		case EDroneUiEntry::Fly:
			Open(EDroneUiScreen::PreFlight);
			break;
		case EDroneUiEntry::Quit:
			Backend->Quit();
			break;
		default:
			Notice = FDroneUiMessage{ TEXT("accueil.absent"), {} };
		}
	}
	else if (IsEditing())
	{
		BeforeEdit.Reset();
	}
	else if ((EDroneUiRow)FlightRow != EDroneUiRow::Go)
	{
		if (Options((EDroneUiRow)FlightRow).Num() > 1)
		{
			BeforeEdit = FChoiceState{ Chosen, bDamageChosen };
		}
	}
	else if (Backend->Check(Chosen).Kind != FDroneUiVerdict::EKind::Refused)
	{
		bLoading = true;
		Progress = 0;
		Backend->StartFlight(Chosen);
	}
}

void FDroneUiModel::Back()
{
	if (bLoading)
	{
		bLoading = false;
		Backend->CancelFlight();
	}
	else if (IsEditing())
	{
		Chosen = BeforeEdit->Choice;
		bDamageChosen = BeforeEdit->bDamageChosen;
		BeforeEdit.Reset();
	}
	else if (Current == EDroneUiScreen::PreFlight)
	{
		Open(EDroneUiScreen::Home);
	}
}

void FDroneUiModel::Open(EDroneUiScreen Screen)
{
	Current = Screen;
	// Le geste qui a ouvert l'écran ne doit pas agir dessus.
	Radio.Reset();
	Pad.Reset();
}

void FDroneUiModel::Hover(int32 Row)
{
	if (bLoading || Row == Selected() || Row < 0 || Row >= RowCount())
	{
		return;
	}
	++Changes;
	LastInput = EDroneUiInput::Mouse;
	Notice.Reset();
	BeforeEdit.Reset();
	(Current == EDroneUiScreen::Home ? HomeRow : FlightRow) = Row;
}

void FDroneUiModel::Click(int32 Row)
{
	Hover(Row);
	const bool bValue = Current == EDroneUiScreen::PreFlight && (EDroneUiRow)FlightRow != EDroneUiRow::Go;
	Do(bValue ? EDroneUiAction::Right : EDroneUiAction::Accept, EDroneUiInput::Mouse);
}

void FDroneUiModel::PadStick(const FVector2D& Stick, double Now)
{
	if (const TOptional<EDroneUiAction> Action = Pad.Update(Stick, Now))
	{
		Do(*Action, EDroneUiInput::Gamepad);
	}
}

void FDroneUiModel::Tick(double Now)
{
	if (const TOptional<FVector2D> Stick = Backend->Stick())
	{
		if (const TOptional<EDroneUiAction> Action = Radio.Update(*Stick, Now))
		{
			Do(*Action, EDroneUiInput::Radio);
		}
	}
	else
	{
		Radio.Reset();
	}
	Refresh();
	if (bLoading)
	{
		if (const TOptional<FDroneUiFlightEvent> Event = Backend->Poll())
		{
			Progress = Event->Progress;
			if (Event->bEnded)
			{
				++Changes;
				bLoading = false;
				if (!Event->Message.Key.IsEmpty())
				{
					Notice = Event->Message;
				}
			}
		}
	}
}

FString FDroneUiModel::Number(double Value, int32 Decimals) const
{
	return FString::Printf(TEXT("%.*f"), Decimals, Value).Replace(TEXT("."), *Texts.Get(TEXT("nombre.virgule")));
}

FString FDroneUiModel::Title() const
{
	return Texts.Get(Current == EDroneUiScreen::PreFlight ? TEXT("vol.titre") : IsReady() ? TEXT("accueil.titre") : TEXT("accueil.titre.attente"));
}

FString FDroneUiModel::Banner() const
{
	return Backend->IsDemo() ? Texts.Get(TEXT("commun.demo")) : FString();
}

FString FDroneUiModel::Subtitle() const
{
	if (Current == EDroneUiScreen::PreFlight)
	{
		return Texts.Get(TEXT("vol.sous_titre"));
	}
	if (Notice)
	{
		return Texts.Get(Notice->Key, Notice->Values);
	}
	const FString Key = FString(EntryKey(Entries[HomeRow])) + TEXT(".detail");
	auto NameOr = [this](const FString& Name) { return Name.IsEmpty() ? Texts.Get(TEXT("commun.vide")) : ShortName(Name); };
	if (Entries[HomeRow] != EDroneUiEntry::Fly)
	{
		return Texts.Get(Key);
	}
	return Texts.Get(Key, { { TEXT("carte"), NameOr(Map().Description) }, { TEXT("drone"), NameOr(Drone().Name) },
								{ TEXT("meteo"), Texts.Get(TEXT("vol.meteo.phrase")) } });
}

TArray<FDroneUiModel::FRow> FDroneUiModel::Rows() const
{
	TArray<FRow> Out;
	if (Current == EDroneUiScreen::Home)
	{
		for (const EDroneUiEntry Entry : Entries)
		{
			Out.Add({ Texts.Get(EntryKey(Entry)) });
		}
		return Out;
	}
	static const TCHAR* Labels[] = { TEXT("vol.monde"), TEXT("vol.carte"), TEXT("vol.drone"), TEXT("vol.meteo"), TEXT("vol.mode"), TEXT("vol.degats") };
	for (int32 i = 0; i < DroneUiChoiceRows; ++i)
	{
		const TArray<FString> All = Options((EDroneUiRow)i);
		const FString Count = IsEditing() && i == FlightRow ? FString(TEXT("↑ ↓"))
			: All.Num() < 2									? FString()
															: Texts.Get(TEXT("vol.position"), { { TEXT("n"), LexToString(Chosen.Value[i] + 1) }, { TEXT("total"), LexToString(All.Num()) } });
		Out.Add({ Texts.Get(Labels[i]), All.IsValidIndex(Chosen.Value[i]) ? All[Chosen.Value[i]] : Texts.Get(TEXT("commun.vide")), Count });
	}
	Out.Add({ Texts.Get(TEXT("vol.voler")) });
	return Out;
}

TArray<FDroneUiModel::FPair> FDroneUiModel::Status() const
{
	static const TCHAR* Devices[] = { TEXT("etat.appareil"), TEXT("etat.radio"), TEXT("etat.manette") };
	const FString Device = Devices[(int32)LastDevice];
	static const TCHAR* Betaflight[] = { TEXT("etat.betaflight.detail"), TEXT("etat.betaflight.arrete"), TEXT("etat.betaflight.reglage") };
	const bool bCalibrate = LastDevice != EDroneUiDevice::None && !bLastCalibrated;
	return { { Texts.Get(Device), Texts.Get(bCalibrate ? FString(TEXT("etat.appareil.non_etalonne")) : Device + TEXT(".detail")) }, { Texts.Get(TEXT("etat.betaflight")), Texts.Get(Betaflight[(int32)LastBetaflight]) } };
}

FString FDroneUiModel::Effect() const
{
	if (Current == EDroneUiScreen::Home)
	{
		return {};
	}
	switch ((EDroneUiRow)FlightRow)
	{
	case EDroneUiRow::World:
		return Texts.Get(TEXT("effet.monde"));
	case EDroneUiRow::Map:
	{
		if (!Backend->Maps().Num())
		{
			return Texts.Get(TEXT("commun.vide"));
		}
		const FString Gates = LexToString(Map().Gates.Num());
		return Map().LapLength > 0
			? Texts.Get(TEXT("effet.carte.tour"), { { TEXT("longueur"), Number(Map().LapLength, 0) }, { TEXT("portiques"), Gates } })
			: Texts.Get(TEXT("effet.carte.taille"), { { TEXT("x"), Number(Map().Size.X, 0) }, { TEXT("y"), Number(Map().Size.Y, 0) }, { TEXT("portiques"), Gates } });
	}
	case EDroneUiRow::Drone:
	{
		if (!Backend->Drones().Num())
		{
			return Texts.Get(TEXT("commun.vide"));
		}
		return Texts.Get(Drone().bCalibrated ? TEXT("effet.drone") : TEXT("effet.drone.non_cale"), { { TEXT("masse"), Number(Drone().Mass * 1000, 0) }, { TEXT("elements"), LexToString(Drone().Cells) } });
	}
	case EDroneUiRow::Weather:
		return Texts.Get(TEXT("effet.meteo"));
	case EDroneUiRow::Mode:
	{
		const FString Mode = Chosen.Mode() == EDroneUiMode::Free ? Texts.Get(TEXT("effet.mode.libre"))
			: !Map().Gates.Num()														? Texts.Get(TEXT("refus.portiques"))
																						: Texts.Get(TEXT("effet.mode.chrono"), { { TEXT("tours"), LexToString(Map().Laps) } });
		// Changer de mode a aussi changé les dégâts : l'écrire.
		return bDamageChosen || (Chosen.Mode() == EDroneUiMode::TimeTrial && !Map().Gates.Num()) ? Mode : Texts.Get(TEXT("effet.mode.degats"), { { TEXT("effet"), Mode }, { TEXT("degats"), Options(EDroneUiRow::Damage)[Chosen[EDroneUiRow::Damage]].ToLower() } });
	}
	case EDroneUiRow::Damage:
		return Texts.Get(Chosen.Damage() == EDroneUiDamage::Off ? TEXT("effet.degats.non") : TEXT("effet.degats.simples"));
	default:
		return Texts.Get(TEXT("effet.voler"));
	}
}

FDroneUiModel::FPair FDroneUiModel::Verdict() const
{
	if (Current == EDroneUiScreen::Home)
	{
		return {};
	}
	if (bLoading)
	{
		return { Texts.Get(TEXT("verdict.chargement")), Texts.Get(TEXT("verdict.chargement.detail"), { { TEXT("pourcent"), Number(Progress * 100, 0) } }) };
	}
	if (Notice)
	{
		return { Texts.Get(TEXT("verdict.refus")), Texts.Get(Notice->Key, Notice->Values) };
	}
	const FDroneUiVerdict Verdict = Backend->Check(Chosen);
	switch (Verdict.Kind)
	{
	case FDroneUiVerdict::EKind::Refused:
		return { Texts.Get(TEXT("verdict.refus")), Texts.Get(Verdict.Reason.Key, Verdict.Reason.Values) };
	case FDroneUiVerdict::EKind::Free:
		return { Texts.Get(TEXT("verdict.libre")), Texts.Get(TEXT("verdict.libre.detail")) };
	case FDroneUiVerdict::EKind::Unranked:
		return { Texts.Get(TEXT("verdict.non_classe")), Texts.Get(TEXT("verdict.non_classe.detail")) };
	default:
		return { Texts.Get(TEXT("verdict.classe")), Verdict.Record > 0 ? Texts.Get(TEXT("verdict.classe.record"), { { TEXT("record"), Number(Verdict.Record, 3) } }) : Texts.Get(TEXT("verdict.classe.sans_record")) };
	}
}

TArray<FDroneUiModel::FPair> FDroneUiModel::Help() const
{
	static const TCHAR* Devices[] = { TEXT("aide.radio."), TEXT("aide.manette."), TEXT("aide.clavier."), TEXT("aide.souris.") };
	const FString Device = Devices[(int32)LastInput];
	auto Gesture = [&](const TCHAR* Name, const TCHAR* Meaning) { return FPair{ Texts.Get(Device + Name), Texts.Get(FString(TEXT("aide.")) + Meaning) }; };
	const bool bEdit = IsEditing();
	TArray<FPair> Out = { Gesture(TEXT("choisir"), bEdit ? TEXT("changer") : TEXT("choisir")), Gesture(TEXT("valider"), bEdit ? TEXT("garder") : TEXT("valider")) };
	if (LastInput == EDroneUiInput::Mouse && Current == EDroneUiScreen::PreFlight)
	{
		Out.Add(Gesture(TEXT("changer"), TEXT("changer")));
	}
	Out.Add(Gesture(TEXT("retour"), bEdit ? TEXT("annuler") : TEXT("retour")));
	return Out;
}
