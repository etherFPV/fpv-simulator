// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Betaflight, ses rates, son mode Angle et ses versions ; et l'écran « Problèmes ». */
#include "DroneUiModel.h"

using namespace DroneUiTune;

/** `DS_TUNING_DAMAGED` et `DS_TUNING_CHANGED`. */
static constexpr int32 Damaged = 6, ChangedOutside = 9;
/** Un geste risqué se tient, pour ne pas partir par erreur [supposé]. */
static constexpr double HoldSeconds = 1;

namespace
{
enum EBetaflightRow { RatesRow, AngleRow, SendRow, VersionsRow, RepairRow, ResetRow, ConfiguratorRow, BetaflightRows };
/** Aide de Betaflight Configurator : se connecter, réseau, ce qui agit, puis ce que le simulateur n'a pas. */
constexpr int32 ConfiguratorRows = 9;
enum ERatesRow { TypeRow, PresetRow, AxisRow, FirstNumberRow, RatesRows = FirstNumberRow + 4 };
enum EAngleRow { LimitRow, GainRow, SwitchRow, ThrottleRow, PercentRow, AngleRows };
/** Position haute d'un interrupteur, la plage des réglages d'origine. */
constexpr int32 HighMin = 1700, HighMax = 2100;

/** Le plus petit, le plus grand, un pas rond entre les deux ; et la valeur en place, même réglée hors du jeu. */
TArray<int32> Steps(int32 Low, int32 High, int32 Step, int32 Now)
{
	TArray<int32> Out = { Low };
	for (int32 i = (Low / Step + 1) * Step; i < High; i += Step)
	{
		Out.Add(i);
	}
	Out.AddUnique(High);
	Out.AddUnique(Now);
	Out.Sort();
	return Out;
}

/** Refus de Betaflight, avec la valeur et ses limites. */
FDroneUiMessage Refusal(const FDroneUiTuner& Tuner)
{
	return { FString::Printf(TEXT("betaflight.probleme.%d"), Tuner.Problem), { { TEXT("nom"), DroneUiShortName(Tuner.Name) }, { TEXT("valeur"), LexToString(Tuner.Value) }, { TEXT("min"), LexToString(Tuner.Min) }, { TEXT("max"), LexToString(Tuner.Max) } } };
}
}

int32 FDroneUiModel::Place(int32 Row) const
{
	if (Current == EDroneUiScreen::Rates)
	{
		return Row >= FirstNumberRow ? Axes + 4 * Axis + Row - FirstNumberRow : INDEX_NONE;
	}
	return Row == LimitRow ? AngleLimit : Row == GainRow ? AngleGain : Row == PercentRow ? ThrottlePercent : INDEX_NONE;
}

TArray<int32> FDroneUiModel::Numbers(int32 Row) const
{
	const int32 At = Place(Row);
	FDroneUiTuning Low, High;
	Backend->TuningBounds(Wanted[Type], Low, High);
	return Steps(Low[At], High[At], High[At] > 1000 ? 50 : 5, Wanted[At]);
}

int32 FDroneUiModel::DeepCount() const
{
	switch (Current)
	{
	case EDroneUiScreen::Betaflight:
		return BetaflightRows;
	case EDroneUiScreen::Rates:
		return RatesRows;
	case EDroneUiScreen::Angle:
		return AngleRows;
	case EDroneUiScreen::Versions:
		return FMath::Max(1, Tuner.Versions.Num());
	case EDroneUiScreen::Configurator:
		return ConfiguratorRows;
	default:
		return Problems().Num() + 1;
	}
}

TArray<int32> FDroneUiModel::Switches() const
{
	TArray<int32> Out = { 0, 2 };
	// Seule AUX2 s'apprend à l'étalonnage. Une autre voie, réglée hors du jeu, reste proposée.
	Out.AddUnique(Tuner.Now[AngleAux]);
	Out.Sort();
	return Out;
}

TArray<FString> FDroneUiModel::DeepOptions(int32 Row) const
{
	TArray<FString> Out;
	const bool bRates = Current == EDroneUiScreen::Rates;
	if (!Tuner.bHasTuning || (!bRates && Current != EDroneUiScreen::Angle))
	{
		return Out;
	}
	auto Named = [&](const TCHAR* Key, int32 Count)
	{
		for (int32 i = 0; i < Count; ++i)
		{
			Out.Add(Texts.Get(FString::Printf(TEXT("%s.%d"), Key, i)));
		}
	};
	if (bRates && Row < FirstNumberRow)
	{
		if (Row == TypeRow)
		{
			// Des noms propres, ceux de Betaflight Configurator.
			return { TEXT("Betaflight"), TEXT("Raceflight"), TEXT("Kiss"), TEXT("Actual"), TEXT("Quick") };
		}
		Named(Row == PresetRow ? TEXT("rates.force") : TEXT("rates.axe"), 3);
	}
	else if (!bRates && Row == ThrottleRow)
	{
		Named(TEXT("angle.gaz"), 3);
	}
	else if (!bRates && Row == SwitchRow)
	{
		for (const int32 Aux : Switches())
		{
			const bool bOwn = Aux == Tuner.Now[AngleAux] && (Tuner.Now[AngleMin] != HighMin || Tuner.Now[AngleMax] != HighMax);
			Out.Add(!Aux ? Texts.Get(TEXT("angle.jamais")) : bOwn ? FString::Printf(TEXT("AUX%d, %d-%d"), Aux, Tuner.Now[AngleMin], Tuner.Now[AngleMax]) : Texts.Get(TEXT("angle.haut"), { { TEXT("n"), LexToString(Aux) } }));
		}
	}
	else
	{
		if (bRates)
		{
			for (const int32 One : Numbers(Row))
			{
				Out.Add(RateText(Row - FirstNumberRow, One));
			}
			return Out;
		}
		const TCHAR* Unit = Row == LimitRow ? TEXT("commun.degres") : Row == PercentRow ? TEXT("commun.pourcent") : nullptr;
		for (const int32 One : Numbers(Row))
		{
			Out.Add(Unit ? Texts.Get(Unit, { { TEXT("n"), LexToString(One) } }) : LexToString(One));
		}
	}
	return Out;
}

FString FDroneUiModel::RateText(int32 Which, int32 Raw) const
{
	// Unités de Betaflight Configurator. Betaflight garde les vitesses par dizaines de °/s, le reste en centièmes.
	enum { Raceflight = 1, Actual = 3, Quick = 4 };
	const int32 Kind = Wanted[Type];
	const bool bTens = Which == 0 ? Kind == Raceflight || Kind == Actual : Which == 1 && (Kind == Actual || Kind == Quick);
	if (bTens || Which == 3)
	{
		return Texts.Get(TEXT("commun.degres_seconde"), { { TEXT("n"), LexToString(bTens ? 10 * Raw : Raw) } });
	}
	return Kind == Raceflight ? Texts.Get(TEXT("commun.pourcent"), { { TEXT("n"), LexToString(Raw) } }) : Number(Raw / 100.0, 2);
}

int32 FDroneUiModel::DeepRank(int32 Row) const
{
	if (!Tuner.bHasTuning || (Current != EDroneUiScreen::Rates && Current != EDroneUiScreen::Angle))
	{
		return 0;
	}
	if (Current == EDroneUiScreen::Rates && Row < FirstNumberRow)
	{
		if (Row != PresetRow)
		{
			return Row == TypeRow ? Wanted[Type] : Axis;
		}
		for (int32 i = 0; i < 3; ++i)
		{
			if (Backend->TuningPreset(Wanted[Type], i, Wanted) == Wanted)
			{
				return i;
			}
		}
		return INDEX_NONE;
	}
	if (Current == EDroneUiScreen::Angle && Row == ThrottleRow)
	{
		return Wanted[ThrottleType];
	}
	return Current == EDroneUiScreen::Angle && Row == SwitchRow ? Switches().IndexOfByKey(Wanted[AngleAux]) : Numbers(Row).IndexOfByKey(Wanted[Place(Row)]);
}

void FDroneUiModel::SetDeepRank(int32 Row, int32 To)
{
	if (Current == EDroneUiScreen::Rates && Row < FirstNumberRow)
	{
		if (Row == AxisRow)
		{
			Axis = To;
			return;
		}
		// Les nombres n'ont pas le même sens d'un type à l'autre : le type apporte un préréglage de même force.
		const int32 Force = DeepRank(PresetRow);
		Wanted = Row == TypeRow ? Backend->TuningPreset(To, Force == INDEX_NONE ? 1 : Force, Wanted) : Backend->TuningPreset(Wanted[Type], To, Wanted);
	}
	else if (Current == EDroneUiScreen::Angle && Row == ThrottleRow)
	{
		Wanted[ThrottleType] = To;
	}
	else if (Current == EDroneUiScreen::Angle && Row == SwitchRow)
	{
		const int32 Aux = Switches()[To];
		const bool bSame = Aux == Tuner.Now[AngleAux];
		Wanted[AngleAux] = Aux;
		Wanted[AngleMin] = bSame ? Tuner.Now[AngleMin] : Aux ? HighMin : 0;
		Wanted[AngleMax] = bSame ? Tuner.Now[AngleMax] : Aux ? HighMax : 0;
	}
	else
	{
		Wanted[Place(Row)] = Numbers(Row)[To];
	}
}

FString FDroneUiModel::DeepLabel(int32 Row) const
{
	static const TCHAR* Main[] = { TEXT("betaflight.rates"), TEXT("betaflight.angle"), TEXT("betaflight.appliquer"), TEXT("betaflight.versions"), TEXT("betaflight.reparer"), TEXT("betaflight.origine"), TEXT("betaflight.configurator") };
	static const TCHAR* Rates[] = { TEXT("rates.type"), TEXT("rates.force"), TEXT("rates.axe") };
	static const TCHAR* Angle[] = { TEXT("angle.limite"), TEXT("angle.gain"), TEXT("angle.interrupteur"), TEXT("angle.gaz"), TEXT("angle.pourcent") };
	switch (Current)
	{
	case EDroneUiScreen::Betaflight:
		return Texts.Get(Main[Row]);
	case EDroneUiScreen::Rates:
		// Les trois premiers nombres changent de sens avec le type.
		return Texts.Get(Row < FirstNumberRow ? FString(Rates[Row]) : Row == RatesRows - 1 ? FString(TEXT("rates.limite")) : FString::Printf(TEXT("rates.nombre.%d.%d"), Wanted[Type], Row - FirstNumberRow));
	case EDroneUiScreen::Angle:
		return Texts.Get(Angle[Row]);
	case EDroneUiScreen::Configurator:
		return Texts.Get(FString::Printf(TEXT("configurator.%d"), Row));
	case EDroneUiScreen::Versions:
	{
		if (!Tuner.Versions.IsValidIndex(Row))
		{
			return Texts.Get(TEXT("versions.aucune"));
		}
		const FDroneUiTuningVersion& One = Tuner.Versions[Row];
		// L'heure de la machine, comme l'horloge du pilote.
		const FDateTime When = FDateTime::FromUnixTimestamp(One.Unix) + (FDateTime::Now() - FDateTime::UtcNow());
		return One.Unix ? When.ToString(TEXT("%d/%m/%y %H:%M")) : Texts.Get(TEXT("versions.numero"), { { TEXT("n"), LexToString(One.Number) } });
	}
	default:
	{
		const TArray<FProblem> All = Problems();
		return Texts.Get(All.IsValidIndex(Row) ? TEXT("probleme.") + All[Row].Key : FString(TEXT("probleme.copier")));
	}
	}
}

FString FDroneUiModel::DeepValue(int32 Row) const
{
	if (Current == EDroneUiScreen::Betaflight)
	{
		return Texts.Get(Row == SendRow ? (IsDraft() ? TEXT("betaflight.a_faire") : TEXT("betaflight.rien"))
			: IsRisky(Row) ? TEXT("commun.maintenir")
			: Row < SendRow && !Tuner.bHasTuning ? TEXT("commun.vide")
														: TEXT("reglages.ouvrir"));
	}
	if (Current == EDroneUiScreen::Versions)
	{
		return Tuner.Versions.IsValidIndex(Row) ? Texts.Get(FString::Printf(TEXT("versions.raison.%d"), Tuner.Versions[Row].Reason)) : FString();
	}
	if (Current == EDroneUiScreen::Configurator)
	{
		return Texts.Get(Row == 0 ? TEXT("configurator.port") : Row == 1 ? TEXT("configurator.reseau") : Row == 2 ? TEXT("configurator.agit") : TEXT("configurator.absent"));
	}
	if (Current == EDroneUiScreen::Problems)
	{
		const TArray<FProblem> All = Problems();
		return Texts.Get(!All.IsValidIndex(Row) ? TEXT("probleme.resume") : All[Row].Go == EDroneUiScreen::Problems ? TEXT("probleme.a_lire") : TEXT("reglages.ouvrir"));
	}
	return Texts.Get(TEXT("commun.vide"));
}

FString FDroneUiModel::DeepTitle() const
{
	switch (Current)
	{
	case EDroneUiScreen::Rates:
		return Texts.Get(TEXT("betaflight.rates"));
	case EDroneUiScreen::Angle:
		return Texts.Get(TEXT("betaflight.angle"));
	case EDroneUiScreen::Versions:
		return Texts.Get(TEXT("betaflight.versions"));
	case EDroneUiScreen::Configurator:
		return Texts.Get(TEXT("betaflight.configurator"));
	case EDroneUiScreen::Problems:
		return Texts.Get(TEXT("accueil.problemes"));
	default:
		return Texts.Get(TEXT("betaflight.titre"));
	}
}

FString FDroneUiModel::DeepSubtitle() const
{
	if (Current == EDroneUiScreen::Problems)
	{
		const TArray<FProblem> All = Problems();
		return Texts.Get(All.IsValidIndex(Selected()) ? TEXT("probleme.") + All[Selected()].Key + TEXT(".detail") : FString(All.Num() ? TEXT("probleme.copier.detail") : TEXT("probleme.aucun")));
	}
	if (Current == EDroneUiScreen::Configurator)
	{
		return Texts.Get(FString::Printf(TEXT("configurator.%d.detail"), Selected()));
	}
	if (Tuner.bBusy)
	{
		return Texts.Get(Tuner.bOpenNetwork ? TEXT("betaflight.reseau") : TEXT("betaflight.travaille"));
	}
	if (IsRisky(Selected()))
	{
		return Texts.Get(Current == EDroneUiScreen::Versions ? TEXT("versions.detail") : Selected() == RepairRow ? TEXT("betaflight.reparer.detail") : Tuner.Problem == Damaged ? TEXT("betaflight.origine.abime") : TEXT("betaflight.origine.detail"));
	}
	if (Tuner.Problem)
	{
		const FDroneUiMessage Why = Refusal(Tuner);
		return Texts.Get(Why.Key, Why.Values);
	}
	if (Current == EDroneUiScreen::Rates && Tuner.bHasTuning)
	{
		return Texts.Get(TEXT("rates.sous_titre"), { { TEXT("axe"), Texts.Get(FString::Printf(TEXT("rates.axe.%d"), Axis)) }, { TEXT("n"), LexToString(FMath::RoundToInt(Backend->FullStick(Wanted, Axis))) } });
	}
	if (const FDroneUiWorld* World = OtherWorld(); World && Current == EDroneUiScreen::Betaflight)
	{
		return Texts.Get(TEXT("betaflight.sous_titre.monde"), { { TEXT("monde"), NameOf(*World) } });
	}
	return Texts.Get(Current == EDroneUiScreen::Angle ? TEXT("angle.sous_titre") : TEXT("betaflight.sous_titre"));
}

bool FDroneUiModel::IsRisky(int32 Row) const
{
	return Current == EDroneUiScreen::Pause ? PauseRow(Row) == EDroneUiPause::Preset : Current == EDroneUiScreen::Versions ? Tuner.Versions.IsValidIndex(Row) : Current == EDroneUiScreen::Betaflight && (Row == RepairRow || Row == ResetRow);
}

void FDroneUiModel::DeepAccept()
{
	const int32 Row = Selected();
	if (IsEditing())
	{
		BeforeEdit.Reset();
		return;
	}
	if (Current == EDroneUiScreen::Problems)
	{
		const TArray<FProblem> All = Problems();
		if (!All.IsValidIndex(Row))
		{
			Backend->Copy(Summary());
			Notify({ TEXT("probleme.copie"), {} });
		}
		else if (All[Row].Go == EDroneUiScreen::PreFlight)
		{
			Open(EDroneUiScreen::PreFlight);
		}
		// Rester ici : enregistrer de nouveau suit chaque geste.
		else if (All[Row].Go != EDroneUiScreen::Problems)
		{
			OpenMore(All[Row].Go);
		}
		return;
	}
	if (Current == EDroneUiScreen::Rates || Current == EDroneUiScreen::Angle)
	{
		if (Tuner.bHasTuning)
		{
			BeforeEdit = Pilot;
			BeforeWanted = Wanted;
			BeforeAxis = Axis;
		}
		return;
	}
	if (Current == EDroneUiScreen::Betaflight && Row == ConfiguratorRow)
	{
		OpenMore(EDroneUiScreen::Configurator);
		return;
	}
	if (Tuner.bBusy)
	{
		return;
	}
	if (IsRisky(Row))
	{
		HoldEnd = 0;
	}
	else if (Current == EDroneUiScreen::Betaflight && Row == VersionsRow)
	{
		OpenMore(EDroneUiScreen::Versions);
	}
	else if (Current == EDroneUiScreen::Betaflight && Tuner.bHasTuning)
	{
		if (Row != SendRow)
		{
			OpenMore(Row == RatesRow ? EDroneUiScreen::Rates : EDroneUiScreen::Angle);
		}
		else if (IsDraft())
		{
			Backend->ApplyTuning(Wanted);
		}
	}
}

void FDroneUiModel::DeepBack()
{
	if (Current == EDroneUiScreen::Problems)
	{
		Open(EDroneUiScreen::Home);
	}
	else if (Current != EDroneUiScreen::Betaflight)
	{
		Open(EDroneUiScreen::Betaflight);
	}
	else if (IsDraft() && !bLeaveDraft)
	{
		bLeaveDraft = true;
		Notify({ TEXT("betaflight.brouillon"), {} });
	}
	else
	{
		BackToSettings();
	}
}

void FDroneUiModel::Release()
{
	if (HoldEnd)
	{
		HoldEnd.Reset();
		bHoldStick = false;
		++Changes;
	}
}

void FDroneUiModel::TickHold(double Now)
{
	if (!HoldEnd)
	{
		return;
	}
	if (*HoldEnd == 0)
	{
		HoldEnd = Now + HoldSeconds;
	}
	else if (Now >= *HoldEnd)
	{
		const int32 Row = Selected();
		Release();
		if (Current == EDroneUiScreen::Pause)
		{
			Backend->ResetWorldSettings();
			Backend->EndFlight();
			Open(EDroneUiScreen::PreFlight);
		}
		else if (Current == EDroneUiScreen::Versions && Tuner.Versions.IsValidIndex(Row))
		{
			Backend->TunerDo(EDroneUiTunerAction::Restore, Tuner.Versions[Row].Number);
		}
		else if (Current == EDroneUiScreen::Betaflight)
		{
			Backend->TunerDo(Row == RepairRow ? EDroneUiTunerAction::Repair : EDroneUiTunerAction::Reset);
		}
		else if (Current == EDroneUiScreen::Workshop)
		{
			TakeDrone(ShopModel());
			SyncShop();
			Notify({ TEXT("atelier.origine.fait"), {} });
		}
		SyncTuner();
	}
}

void FDroneUiModel::KeepTuner(bool bKeep)
{
	if (bKeep == bTuner)
	{
		return;
	}
	bTuner = bKeep;
	Tuner = {};
	Wanted = {};
	Axis = 0;
	bLeaveDraft = false;
	// Un monde garde ses réglages à part, pour son seul drone.
	const FDroneUiWorld* World = OtherWorld();
	Backend->KeepTuner(bKeep, World ? World->Drone : Pilot.Choice.Drone, Pilot.Choice.World);
}

void FDroneUiModel::SyncTuner()
{
	if (!bTuner)
	{
		return;
	}
	FDroneUiTuner Now = Backend->Tuner();
	if (Now == Tuner)
	{
		return;
	}
	++Changes;
	// Un refus garde le brouillon ; un changement réussi le remplace par ce que Betaflight a relu.
	const bool bDone = Now.Done > Tuner.Done;
	// Changés hors du jeu : appliquer l'ancien brouillon effacerait ces changements.
	const bool bOutside = !Now.bBusy && Now.Problem == ChangedOutside && (Tuner.bBusy || Tuner.Problem != ChangedOutside);
	const bool bWarn = Now.bOpenNetwork && !Tuner.bOpenNetwork;
	const bool bFollow = bDone || bOutside || !IsDraft();
	Tuner = MoveTemp(Now);
	if (bFollow && Tuner.bHasTuning)
	{
		BeforeEdit.Reset();
		Wanted = Tuner.Now;
	}
	if (bDone)
	{
		Notify({ TEXT("betaflight.fait"), {} });
	}
	else if (!Tuner.bBusy && Tuner.Problem)
	{
		// Dit même sur la ligne d'un geste à tenir, qui a sa propre explication.
		Notify(Refusal(Tuner));
	}
	else if (bWarn)
	{
		// Reste écrit après la lecture, qui ne dure que quelques secondes.
		Notify({ TEXT("betaflight.reseau"), {} });
	}
	if (!Tuner.bBusy)
	{
		LastTuneProblem = Tuner.Problem;
		bFlightFailed &= !bDone;
	}
}

TArray<FDroneUiModel::FProblem> FDroneUiModel::Problems() const
{
	TArray<FProblem> Out;
	if (LastDevice == EDroneUiDevice::None || !bLastCalibrated)
	{
		Out.Add({ LastDevice == EDroneUiDevice::None ? TEXT("appareil") : TEXT("etalonnage"), EDroneUiScreen::Controls });
	}
	if (LastBetaflight == EDroneUiBetaflight::Missing)
	{
		Out.Add({ TEXT("absent"), EDroneUiScreen::Problems });
	}
	else if (LastBetaflight == EDroneUiBetaflight::Stopped || LastBetaflight == EDroneUiBetaflight::BadSetting)
	{
		Out.Add({ LastBetaflight == EDroneUiBetaflight::Stopped ? TEXT("arrete") : TEXT("reglage"), EDroneUiScreen::Betaflight });
	}
	bool bContent = false, bList = !Backend->Maps().Num() || !Backend->Drones().Num();
	for (const EDroneUiRow Row : { EDroneUiRow::World, EDroneUiRow::Map, EDroneUiRow::Drone, EDroneUiRow::Weather })
	{
		bContent |= Problem(Row).IsSet() || Contents(Row).ContainsByPredicate([](const FDroneUiContent* C) { return C->State != EDroneUiContent::Available; });
	}
	if (bList || bContent)
	{
		Out.Add({ bList ? TEXT("liste") : TEXT("contenu"), EDroneUiScreen::PreFlight });
	}
	if (LastTuneProblem)
	{
		Out.Add({ TEXT("betaflight"), EDroneUiScreen::Betaflight });
	}
	else if (bFlightFailed)
	{
		Out.Add({ TEXT("vol"), EDroneUiScreen::Betaflight });
	}
	if (bUnsaved)
	{
		Out.Add({ TEXT("ecriture"), EDroneUiScreen::Problems });
	}
	return Out;
}

/** Des phrases des fichiers de textes, sans rien y remplir : aucun nom, aucun chemin ne peut s'y glisser. */
FString FDroneUiModel::Summary() const
{
	FString Out = Texts.Get(TEXT("probleme.entete"));
	const TArray<FProblem> All = Problems();
	for (const FProblem& One : All)
	{
		Out += TEXT("\n- ") + Texts.Get(TEXT("probleme.") + One.Key) + TEXT(" : ") + Texts.Get(TEXT("probleme.") + One.Key + TEXT(".detail"));
	}
	if (LastTuneProblem)
	{
		Out += FString::Printf(TEXT("\n- Betaflight %d"), LastTuneProblem);
	}
	return All.Num() ? Out : Out + TEXT("\n") + Texts.Get(TEXT("probleme.aucun"));
}
