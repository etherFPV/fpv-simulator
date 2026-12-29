// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Atelier : hélices, moteurs et batterie d'un drone, et ce que cela change. Rien n'est écrit avant « Garder ». */
#include "DroneUiModel.h"

namespace
{
/** Les pièces suivent `EDroneUiSlot`. */
enum EShopRow { ShopDroneRow, ShopPartRow, ShopKeepRow = ShopPartRow + DroneUiSlots, ShopOriginRow, ShopDetailsRow, ShopCheckRow, ShopFlyRow, ShopRows };
enum EShopDetail { MassDetail, ThrustDetail, HoverDetail, CurrentDetail, HoverTimeDetail, FreestyleDetail, RaceDetail, FindingsDetail, ShopDetails };
/** `DS_WORKSHOP_IMPOSSIBLE` et `DS_WORKSHOP_FAILED`. */
constexpr int32 ShopImpossible = 1, ShopFailed = 4;
/** Rang dans `Endurance` : la promenade n'est pas montrée. */
constexpr int32 ShopTimes[] = { 0, 2, 3 };

/** Décimales de la valeur d'un refus, selon `DS_FINDING_*`. */
int32 ShopDecimals(int32 Code)
{
	switch (Code)
	{
	case 4:
	case 7:
	case 9:
	case 10:
	case 11:
		return 0;
	case 13:
		return 2;
	default:
		return 1;
	}
}
}

int32 FDroneUiModel::ShopCount() const
{
	return Current == EDroneUiScreen::Workshop ? (int32)ShopRows : (int32)ShopDetails;
}

bool FDroneUiModel::IsShopDraft() const
{
	if (!Shop.Drones.IsValidIndex(Drawn.Drone))
	{
		return false;
	}
	for (int32 i = 0; i < DroneUiSlots; ++i)
	{
		if (Drawn.Parts[i] != INDEX_NONE && Drawn.Parts[i] != Shop.Drones[Drawn.Drone].Parts[i])
		{
			return true;
		}
	}
	return false;
}

int32 FDroneUiModel::ShopModel() const
{
	return Shop.Drones.IsValidIndex(Drawn.Drone) && Shop.Drones[Drawn.Drone].bModel ? Drawn.Drone : 0;
}

bool FDroneUiModel::IsShopOriginal() const
{
	return Drawn.Drone == ShopModel() && !IsShopDraft();
}

const FDroneUiFinding* FDroneUiModel::ShopRefusal() const
{
	// Ceux d'un autre montage ne disent rien de celui-ci.
	return IsShopLate() ? nullptr : Shop.Findings.FindByPredicate([](const FDroneUiFinding& F) { return F.bRefusal; });
}

FString FDroneUiModel::ShopPair(TFunctionRef<FString(const FDroneUiReport&)> Text) const
{
	const FString Before = Shop.Before ? Text(*Shop.Before) : FString(TEXT("?"));
	const FString After = IsShopLate() ? FString(TEXT("…")) : Shop.After ? Text(*Shop.After) : FString(TEXT("?"));
	return IsShopDraft() ? Before + TEXT(" → ") + After : After;
}

FString FDroneUiModel::ShopRange(const FVector2D& Range, double Factor) const
{
	// Vers l'extérieur : l'arrondi ne rend jamais l'estimation plus sûre qu'elle n'est.
	const int32 Low = FMath::FloorToInt32(Range.X * Factor), High = FMath::CeilToInt32(Range.Y * Factor);
	return High <= 0 ? FString(TEXT("0")) : Texts.Get(TEXT("atelier.fourchette"), { { TEXT("bas"), LexToString(Low) }, { TEXT("haut"), LexToString(FMath::Max(High, Low + 1)) } });
}

FString FDroneUiModel::ShopSource() const
{
	const TOptional<FDroneUiReport>& Any = Shop.After ? Shop.After : Shop.Before;
	if (!Any)
	{
		return {};
	}
	// La plus faible des deux colonnes.
	const EDroneUiSource Weakest = Shop.Before && IsShopDraft() ? FMath::Min(Any->Source, Shop.Before->Source) : Any->Source;
	return Texts.Get(FString::Printf(TEXT("atelier.source.%d"), (int32)Weakest));
}

FString FDroneUiModel::PartText(int32 Slot, int32 Part) const
{
	if (Slot < 0 || Slot >= DroneUiSlots || !Shop.Parts[Slot].IsValidIndex(Part))
	{
		return Texts.Get(TEXT("atelier.piece.inconnue"));
	}
	const FDroneUiPart& One = Shop.Parts[Slot][Part];
	auto Known = [this](double Value) { return Value > 0 ? Number(Value, 0) : FString(TEXT("?")); };
	const FString Mass = Known(1000 * One.Mass), First = Known(One.Values[0]);
	FString Out;
	switch ((EDroneUiSlot)Slot)
	{
	case EDroneUiSlot::Prop:
		Out = Texts.Get(TEXT("atelier.helice"), { { TEXT("diametre"), Known(1000 * One.Values[0]) }, { TEXT("pas"), Known(1000 * One.Values[1]) }, { TEXT("pales"), Known(One.Values[2]) } });
		break;
	case EDroneUiSlot::Motor:
		Out = Texts.Get(TEXT("atelier.moteur"), { { TEXT("kv"), First }, { TEXT("masse"), Mass } });
		break;
	default:
		Out = Texts.Get(TEXT("atelier.batterie"), { { TEXT("elements"), First }, { TEXT("mah"), Known(1000 * One.Values[1]) }, { TEXT("masse"), Mass } });
	}
	return One.Name.IsEmpty() ? Out : Out + TEXT(", ") + DroneUiShortName(One.Name);
}

FString FDroneUiModel::FindingText(const FDroneUiFinding& Finding) const
{
	FString Why = Texts.Get(FString::Printf(TEXT("atelier.raison.%d"), Finding.Code));
	// Une hélice sans essai et un drone caréné n'ont pas de valeur.
	if (const FString Unit = FString::Printf(TEXT("atelier.unite.%d"), Finding.Code); Texts.Table.Contains(Unit))
	{
		int32 Decimals = ShopDecimals(Finding.Code);
		while (Decimals < 3 && Number(Finding.Value, Decimals) == Number(Finding.Limit, Decimals))
		{
			++Decimals;
		}
		Why = Texts.Get(TEXT("atelier.mesure"), { { TEXT("raison"), Why }, { TEXT("valeur"), Texts.Get(Unit, { { TEXT("n"), Number(Finding.Value, Decimals) } }) }, { TEXT("limite"), Texts.Get(Unit, { { TEXT("n"), Number(Finding.Limit, Decimals) } }) } });
	}
	Why = Texts.Get(Finding.bRefusal ? TEXT("atelier.refus") : TEXT("atelier.avertissement"), { { TEXT("raison"), Why } });
	return Finding.TryPart == INDEX_NONE ? Why : Why + TEXT(" ") + Texts.Get(TEXT("atelier.essaie"), { { TEXT("piece"), PartText(Finding.TrySlot, Finding.TryPart) } });
}

TArray<FString> FDroneUiModel::ShopOptions(int32 Row) const
{
	TArray<FString> Out;
	if (Current == EDroneUiScreen::Details)
	{
		if (Row == FindingsDetail && !IsShopLate())
		{
			for (const FDroneUiFinding& One : Shop.Findings)
			{
				Out.Add(Texts.Get(FString::Printf(TEXT("atelier.raison.%d"), One.Code)));
			}
		}
	}
	else if (Row == ShopDroneRow)
	{
		for (const FDroneUiBuild& One : Shop.Drones)
		{
			Out.Add(DroneUiShortName(One.Name));
		}
	}
	else if (Row < ShopKeepRow && Shop.Drones.Num())
	{
		for (int32 i = 0; i < Shop.Parts[Row - ShopPartRow].Num(); ++i)
		{
			Out.Add(PartText(Row - ShopPartRow, i));
		}
	}
	return Out;
}

int32 FDroneUiModel::ShopRank(int32 Row) const
{
	if (Current == EDroneUiScreen::Details)
	{
		return Shop.Findings.IsValidIndex(ShopFinding) ? ShopFinding : 0;
	}
	return Row == ShopDroneRow ? Drawn.Drone : Row < ShopKeepRow ? Drawn.Parts[Row - ShopPartRow] : 0;
}

void FDroneUiModel::SetShopRank(int32 Row, int32 To)
{
	if (Current == EDroneUiScreen::Details)
	{
		ShopFinding = To;
		return;
	}
	// Pendant un vol ou une écriture, le message à côté des lignes dit quoi faire.
	if (Shop.bFlying || ShopAsked)
	{
		return;
	}
	if (Row != ShopDroneRow)
	{
		Drawn.Parts[Row - ShopPartRow] = To;
	}
	else if (IsShopDraft())
	{
		Notify({ TEXT("atelier.brouillon.drone"), {} });
		return;
	}
	else
	{
		TakeDrone(To);
	}
	bShopAsk = true;
}

void FDroneUiModel::TakeDrone(int32 Drone)
{
	Drawn.Drone = Drone;
	for (int32 i = 0; i < DroneUiSlots; ++i)
	{
		Drawn.Parts[i] = Shop.Drones[Drone].Parts[i];
	}
	bShopAsk = true;
}

FString FDroneUiModel::ShopLabel(int32 Row) const
{
	static const TCHAR* Main[] = { TEXT("vol.drone"), TEXT("atelier.helices"), TEXT("atelier.moteurs"), TEXT("atelier.batteries"), TEXT("atelier.garder"), TEXT("betaflight.origine"), TEXT("atelier.details"), TEXT("atelier.verifier"), TEXT("vol.voler") };
	static const TCHAR* Details[] = { TEXT("atelier.masse"), TEXT("atelier.poussee"), TEXT("atelier.gaz"), TEXT("atelier.courant"), TEXT("atelier.duree.0"), TEXT("atelier.duree.2"), TEXT("atelier.duree.3"), TEXT("atelier.controles") };
	static_assert(UE_ARRAY_COUNT(Main) == ShopRows && UE_ARRAY_COUNT(Details) == ShopDetails);
	return Texts.Get(Current == EDroneUiScreen::Workshop ? Main[Row] : Details[Row]);
}

FString FDroneUiModel::ShopValue(int32 Row) const
{
	if (Current == EDroneUiScreen::Details)
	{
		switch (Row)
		{
		case MassDetail:
			return Texts.Get(TEXT("atelier.grammes"), { { TEXT("n"), ShopPair([this](const FDroneUiReport& R) { return Number(1000 * R.Mass, 0); }) } });
		case ThrustDetail:
			return ShopPair([this](const FDroneUiReport& R) { return Number(R.Thrust, 1); });
		case HoverDetail:
			return Texts.Get(TEXT("commun.pourcent"), { { TEXT("n"), ShopPair([this](const FDroneUiReport& R) { return ShopRange(R.Hover, 100); }) } });
		case CurrentDetail:
			return Texts.Get(TEXT("atelier.unite.9"), { { TEXT("n"), ShopPair([this](const FDroneUiReport& R) { return Number(R.Current, 0); }) } });
		case FindingsDetail:
			return Texts.Get(IsShopLate() ? TEXT("atelier.calcul") : Shop.After ? TEXT("atelier.controles.rien") : TEXT("commun.vide"));
		default:
			return Texts.Get(TEXT("atelier.minutes"), { { TEXT("n"), ShopPair([this, Time = ShopTimes[Row - HoverTimeDetail]](const FDroneUiReport& R) { return ShopRange(R.Endurance[Time], 1.0 / 60); }) } });
		}
	}
	if (!Shop.Drones.IsValidIndex(Drawn.Drone))
	{
		return Texts.Get(TEXT("commun.vide"));
	}
	const bool bReady = Shop.bKept && !IsShopLate() && !IsShopDraft();
	switch (Row)
	{
	case ShopKeepRow:
		return Texts.Get(bReady ? TEXT("atelier.garder.rien") : ShopRefusal() ? TEXT("atelier.garder.impossible") : TEXT("betaflight.a_faire"));
	case ShopOriginRow:
		return Texts.Get(IsShopOriginal() ? TEXT("betaflight.rien") : TEXT("commun.maintenir"));
	case ShopDetailsRow:
	{
		int32 Refusals = 0;
		for (const FDroneUiFinding& One : Shop.Findings)
		{
			Refusals += One.bRefusal;
		}
		const int32 Shown = Refusals ? Refusals : Shop.Findings.Num();
		return IsShopLate() || !Shown ? Texts.Get(TEXT("reglages.ouvrir")) : Texts.Get(FString(Refusals ? TEXT("atelier.compte.refus") : TEXT("atelier.compte.avertissement")) + (Shown > 1 ? TEXT(".n") : TEXT(".1")), { { TEXT("n"), LexToString(Shown) } });
	}
	case ShopCheckRow:
		return Texts.Get(Shop.bFlying ? FString(TEXT("atelier.verifier.vol")) : FString::Printf(TEXT("atelier.verifier.%d"), bReady ? (int32)Shop.Drones[Drawn.Drone].Check : 0));
	case ShopFlyRow:
		return Texts.Get(bReady ? TEXT("atelier.voler.pret") : TEXT("atelier.voler.garder"));
	default:
		return Texts.Get(TEXT("atelier.piece.inconnue"));
	}
}

FString FDroneUiModel::ShopSubtitle() const
{
	if (!Shop.Before && !Shop.After)
	{
		return Texts.Get(IsShopLate() ? TEXT("atelier.calcul") : TEXT("atelier.effet.absent"));
	}
	return Texts.Get(TEXT("atelier.effet"), { { TEXT("masse"), ShopPair([this](const FDroneUiReport& R) { return Number(1000 * R.Mass, 0); }) },
												{ TEXT("poussee"), ShopPair([this](const FDroneUiReport& R) { return Number(R.Thrust, 1); }) },
												{ TEXT("duree"), ShopPair([this](const FDroneUiReport& R) { return ShopRange(R.Endurance[0], 1.0 / 60); }) },
												{ TEXT("source"), ShopSource() } });
}

FString FDroneUiModel::ShopEffect() const
{
	const int32 Row = Selected();
	TArray<FString> Out;
	auto Say = [&](const TCHAR* Key) { Out.Add(Texts.Get(Key)); };
	if (Notice)
	{
		Out.Add(Texts.Get(Notice->Key, Notice->Values));
	}
	if (Current == EDroneUiScreen::Details && Row == FindingsDetail && !IsShopLate() && Shop.Findings.Num())
	{
		Out.Add(FindingText(Shop.Findings[ShopRank(Row)]));
	}
	else if (Shop.bFlying)
	{
		Out.Add(Texts.Get(TEXT("atelier.vol"), { { TEXT("minutes"), LexToString(Shop.Elapsed / 60) }, { TEXT("secondes"), LexToString(Shop.Elapsed % 60) } }));
		Say(Current == EDroneUiScreen::Workshop ? TEXT("atelier.vol.arreter") : TEXT("atelier.vol.continue"));
	}
	else if (const FDroneUiFinding* Refusal = ShopRefusal())
	{
		// Reste à l'écran avec tout autre message : c'est ce qu'il faut corriger.
		Out.Add(FindingText(*Refusal));
	}
	else if (!Shop.Drones.Num() && Shop.Problem && !Notice)
	{
		Out.Add(Texts.Get(FString::Printf(TEXT("atelier.probleme.%d"), Shop.Problem)));
	}
	if (Shop.After && !Shop.Before && !IsShopLate())
	{
		Say(TEXT("atelier.sans_avant"));
	}
	if (Out.IsEmpty())
	{
		static const TCHAR* Keys[] = { TEXT("atelier.drone.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.garder.detail"), TEXT("atelier.origine.detail"), TEXT("atelier.details.detail"), TEXT("atelier.verifier.detail"), TEXT("atelier.voler.detail") };
		static_assert(UE_ARRAY_COUNT(Keys) == ShopRows);
		Say(Current == EDroneUiScreen::Workshop ? Keys[Row] : TEXT("atelier.details.limite"));
	}
	return FString::Join(Out, TEXT("\n"));
}

void FDroneUiModel::ShopAccept()
{
	const int32 Row = Selected();
	if (IsEditing())
	{
		BeforeEdit.Reset();
		return;
	}
	const bool bWorkshop = Current == EDroneUiScreen::Workshop;
	if (bWorkshop && Row == ShopDetailsRow)
	{
		ShopFinding = 0;
		OpenMore(EDroneUiScreen::Details);
		return;
	}
	if (!bWorkshop || Row < ShopKeepRow)
	{
		if (bWorkshop && (Shop.bFlying || ShopAsked))
		{
			return;
		}
		if (bWorkshop && Row == ShopDroneRow && IsShopDraft())
		{
			Notify({ TEXT("atelier.brouillon.drone"), {} });
		}
		else if (Options(Row).Num() > (Rank(Row) == INDEX_NONE ? 0 : 1))
		{
			BeforeEdit = Pilot;
			BeforeDrawn = Drawn;
		}
		return;
	}
	if (Shop.bFlying || !Shop.Drones.IsValidIndex(Drawn.Drone))
	{
		return;
	}
	if (IsShopLate())
	{
		Notify({ TEXT("atelier.calcul"), {} });
		return;
	}
	if (Row == ShopOriginRow)
	{
		if (!IsShopOriginal())
		{
			HoldEnd = 0;
		}
		return;
	}
	if (!Shop.bKept && ShopRefusal())
	{
		Notify({ TEXT("atelier.garder.refus"), {} });
	}
	else if (Row == ShopKeepRow)
	{
		if (!Shop.bKept)
		{
			bShopCopy = Shop.Drones[Drawn.Drone].bModel;
			ShopAsked = EDroneUiWorkshopAction::Keep;
			Backend->WorkshopDo(*ShopAsked);
		}
	}
	else if (!Shop.bKept)
	{
		Notify({ TEXT("atelier.probleme.3"), {} });
	}
	else if (Row == ShopCheckRow)
	{
		ShopAsked = EDroneUiWorkshopAction::Validate;
		Backend->WorkshopDo(*ShopAsked);
	}
	else
	{
		// La vérification n'est pas obligatoire : l'écran dit « Jamais vérifié » et laisse voler.
		Pilot.Choice.Drone = Shop.Drones[Drawn.Drone].Id;
		Open(EDroneUiScreen::PreFlight);
		// L'atelier fermé, ce drone est dans la liste.
		FollowDrone();
	}
}

void FDroneUiModel::ShopBack()
{
	if (Current == EDroneUiScreen::Details)
	{
		Open(EDroneUiScreen::Workshop);
	}
	else if (Shop.bFlying)
	{
		Backend->WorkshopDo(EDroneUiWorkshopAction::Stop);
	}
	else if (IsShopDraft() && !bLeaveDraft)
	{
		bLeaveDraft = true;
		Notify({ TEXT("atelier.brouillon"), {} });
	}
	else
	{
		Open(bFromHangar ? EDroneUiScreen::Hangar : EDroneUiScreen::Home);
	}
}

void FDroneUiModel::KeepShop(bool bKeep)
{
	if (bKeep == bShop)
	{
		return;
	}
	bShop = bKeep;
	Shop = {};
	Drawn = {};
	bShopAsk = bLeaveDraft = bShopOpened = false;
	ShopAsked.Reset();
	Backend->KeepWorkshop(bKeep);
}

void FDroneUiModel::SyncShop()
{
	if (!bShop)
	{
		return;
	}
	const FDroneUiDraft Shown = Drawn;
	FDroneUiWorkshop Now = Backend->Workshop();
	// Un joueur rapide change trois fois de pièce pendant un calcul : seul le dernier montage part.
	const bool bSent = bShopAsk && !Now.bBusy;
	const int32 Done = Shop.Done;
	bool bFinished = Now.Done != Done && !Now.bBusy;
	if (bSent)
	{
		bShopAsk = false;
		Backend->TryParts(Drawn);
		Now = Backend->Workshop();
		bFinished = Now.Done != Done && !Now.bBusy;
	}
	if (!(Now == Shop) || bSent)
	{
		++Changes;
		Shop = MoveTemp(Now);
	}
	if (!Shop.bBusy && !bShopAsk)
	{
		Drawn = Shop.Draft;
		// À l'ouverture : le drone que le pilote vole, s'il vient d'ici.
		const int32 Own = bShopOpened ? INDEX_NONE : Shop.Drones.IndexOfByPredicate([&](const FDroneUiBuild& One) { return !One.Id.IsEmpty() && One.Id.Equals(Pilot.Choice.Drone, ESearchCase::CaseSensitive); });
		bShopOpened = bShopOpened || Shop.Drones.Num() > 0;
		if (Own != INDEX_NONE)
		{
			TakeDrone(Own);
		}
	}
	if (!(Drawn == Shown))
	{
		++Changes;
	}
	if (!bFinished)
	{
		// Demande refusée par l'atelier : ne pas l'attendre toujours.
		if (!Shop.bBusy)
		{
			ShopAsked.Reset();
		}
		return;
	}
	const TOptional<EDroneUiWorkshopAction> Asked = ShopAsked;
	ShopAsked.Reset();
	if (Shop.Problem == ShopFailed)
	{
		Notify({ FString::Printf(TEXT("atelier.rate.%d"), Shop.Failed), {} });
	}
	else if (Shop.Problem && Shop.Problem != ShopImpossible)
	{
		BeforeEdit.Reset();
		Notify({ FString::Printf(TEXT("atelier.probleme.%d"), Shop.Problem), {} });
	}
	else if (!Shop.Problem && Asked == EDroneUiWorkshopAction::Validate)
	{
		Notify({ TEXT("atelier.verifie"), {} });
	}
	else if (!Shop.Problem && Asked == EDroneUiWorkshopAction::Keep)
	{
		if (bFromHangar && Shop.Drones.IsValidIndex(Shop.Draft.Drone))
		{
			// Le pilote prépare ce drone : c'est lui qu'il retrouve, copie comprise.
			Pilot.Choice.Drone = Shop.Drones[Shop.Draft.Drone].Id;
		}
		// Un drone déjà volé garde ses réglages : ceux de la nouvelle pièce ne s'y mettent pas seuls.
		Notify({ bShopCopy ? TEXT("atelier.garde.copie") : TEXT("atelier.garde"), {} });
	}
}
