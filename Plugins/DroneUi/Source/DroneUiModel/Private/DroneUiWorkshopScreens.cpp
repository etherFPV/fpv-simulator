// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Atelier : pièces et forme d'un drone, et ce que cela change. Rien n'est écrit avant « Garder ». */
#include "DroneUiModel.h"

namespace
{
/** Les pièces suivent `EDroneUiSlot`, les mesures `EDroneUiSize`. */
enum EShopRow { ShopTabRow, ShopDroneRow, ShopPartRow, ShopLayoutRow = ShopPartRow + DroneUiSlots, ShopSizeRow, ShopKeepRow = ShopSizeRow + DroneUiSizes, ShopDetailsRow, ShopCheckRow, ShopFlyRow };
/** Lignes de chaque onglet : neuf au plus, la hauteur de l'écran. */
constexpr EShopRow PieceRows[] = { ShopTabRow, ShopDroneRow, ShopPartRow, EShopRow(ShopPartRow + 1), EShopRow(ShopPartRow + 2), ShopKeepRow, ShopDetailsRow, ShopCheckRow, ShopFlyRow };
constexpr EShopRow ShapeRows[] = { ShopTabRow, ShopLayoutRow, ShopSizeRow, EShopRow(ShopSizeRow + 1), EShopRow(ShopSizeRow + 2), EShopRow(ShopSizeRow + 3), ShopKeepRow, ShopDetailsRow, ShopFlyRow };
enum EShopDetail { MassDetail, ThrustDetail, HoverDetail, CurrentDetail, HoverTimeDetail, FreestyleDetail, RaceDetail, FindingsDetail, OriginDetail, ShopDetails };
/** `DS_WORKSHOP_IMPOSSIBLE` et `DS_WORKSHOP_FAILED`. */
constexpr int32 ShopImpossible = 1, ShopFailed = 4;
/** `DS_FINDING_*` : centre de gravité loin du milieu des moteurs. */
constexpr int32 ShopUnbalanced = 12;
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
	return Current != EDroneUiScreen::Workshop ? (int32)ShopDetails : bShapeTab ? UE_ARRAY_COUNT(ShapeRows) : UE_ARRAY_COUNT(PieceRows);
}

int32 FDroneUiModel::ShopRow(int32 Row) const
{
	return Current != EDroneUiScreen::Workshop ? Row : bShapeTab ? ShapeRows[Row] : PieceRows[Row];
}

TArray<FString> FDroneUiModel::ChosenPieces() const
{
	// Dans l'ordre de `EShopRow`, depuis la première pièce.
	static const TArray<FString> Slots[] = { { TEXT("prop.") }, { TEXT("motor.") }, { TEXT("battery") }, { TEXT("arm.") }, { TEXT("arm.front") }, { TEXT("arm.rear") }, { TEXT("battery") }, { TEXT("camera") } };
	const int32 Row = Current == EDroneUiScreen::Workshop ? ShopRow(Selected()) - ShopPartRow : INDEX_NONE;
	return Row >= 0 && Row < UE_ARRAY_COUNT(Slots) ? Slots[Row] : TArray<FString>();
}

TSharedPtr<const FDroneSimModel> FDroneUiModel::Drawing(bool bKept) const
{
	const bool bHangar = Current == EDroneUiScreen::Hangar;
	if (!bShop || !Shop.Drones.IsValidIndex(Shop.Draft.Drone) || (bHangar && !Shop.Drones[Shop.Draft.Drone].Id.Equals(Pilot.Choice.Drone, ESearchCase::CaseSensitive)))
	{
		return {};
	}
	return Backend->Drawing(bKept);
}

TArray<double> FDroneUiModel::SizeValues(EDroneUiSize Size) const
{
	const int32 i = (int32)Size;
	const FDroneUiShape& Own = Shop.Drones[Drawn.Drone].Shape;
	const bool bArm = Size == EDroneUiSize::Front || Size == EDroneUiSize::Rear;
	if (bArm && Drawn.Shape.Layout >= EDroneUiLayout::Other)
	{
		// Sans disposition connue, une longueur ne dit pas où va le moteur.
		return { Drawn.Shape.Sizes[i] };
	}
	// Les mêmes nombres que dans la bibliothèque : un entier divisé, jamais une somme.
	const double Unit = Size == EDroneUiSize::Camera ? 1 : 1000;
	const int32 Step = Size == EDroneUiSize::Camera ? 5 : 1;
	TArray<double> Out;
	for (int32 Value = FMath::RoundToInt32(Shop.Low.Sizes[i] * Unit); Value <= FMath::RoundToInt32(Shop.High.Sizes[i] * Unit); Value += Step)
	{
		Out.Add(Value / Unit);
	}
	// Une fiche a parfois un dixième de millimètre : sa valeur et le point de départ restent choisis.
	Out.AddUnique(Own.Sizes[i]);
	Out.AddUnique(Drawn.Shape.Sizes[i]);
	if (Drawn.Shape.Layout < EDroneUiLayout::Other && Size != EDroneUiSize::Camera)
	{
		Out.AddUnique(Shop.Starts[(int32)Drawn.Shape.Layout].Sizes[i]);
	}
	Out.Sort();
	return Out;
}

FString FDroneUiModel::SizeText(EDroneUiSize Size, double Value) const
{
	const double Shown = Size == EDroneUiSize::Camera ? Value : 1000 * Value;
	const FString N = Number(FMath::Abs(Shown), FMath::IsNearlyEqual(Shown, FMath::RoundToDouble(Shown), 0.01) ? 0 : 1);
	return Texts.Get(Size == EDroneUiSize::Camera ? TEXT("atelier.unite.5") : Size != EDroneUiSize::Battery ? TEXT("atelier.unite.1") : Shown < 0 ? TEXT("atelier.place.arriere") : Shown > 0 ? TEXT("atelier.place.avant") : TEXT("atelier.place.centre"), { { TEXT("n"), N } });
}

FString FDroneUiModel::ShopFigures() const
{
	if (IsShopLate() || !Shop.After)
	{
		return Texts.Get(IsShopLate() ? TEXT("atelier.calcul") : TEXT("atelier.effet.absent"));
	}
	const bool bUnbalanced = Shop.Findings.ContainsByPredicate([](const FDroneUiFinding& F) { return F.Code == ShopUnbalanced; });
	auto Against = [&](double After, double Before) { return Number(100 * After / Before, 0); };
	const FString Verdict = Texts.Get(ShopRefusal() ? TEXT("atelier.avis.impossible") : bUnbalanced ? TEXT("atelier.avis.desequilibre") : TEXT("atelier.avis.possible"));
	const FDroneUiReport& After = *Shop.After;
	const FString Balance = Texts.Get(TEXT("atelier.repartition"), { { TEXT("avant"), Number(100 * After.FrontShare, 0) }, { TEXT("arriere"), Number(100 - FMath::RoundToDouble(100 * After.FrontShare), 0) } });
	const FString Agility = Shop.Origin.GetMin() <= 0 ? FString() : TEXT(" ") + Texts.Get(TEXT("atelier.vivacite"), { { TEXT("roulis"), Against(After.Agility.X, Shop.Origin.X) }, { TEXT("tangage"), Against(After.Agility.Y, Shop.Origin.Y) } });
	return Verdict + TEXT(" ") + Balance + Agility + TEXT(" ") + Texts.Get(TEXT("atelier.calcule"));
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
	return !(Drawn.Shape == Shop.Drones[Drawn.Drone].Shape);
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
	Row = ShopRow(Row);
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
	else if (Row == ShopTabRow)
	{
		return { Texts.Get(TEXT("atelier.onglet.pieces")), Texts.Get(TEXT("atelier.onglet.forme")) };
	}
	else if (Row == ShopDroneRow)
	{
		for (const FDroneUiBuild& One : Shop.Drones)
		{
			Out.Add(DroneUiShortName(One.Name));
		}
	}
	else if (Row == ShopLayoutRow)
	{
		if (Shop.Drones.Num() && Shop.Drones[Drawn.Drone].Shape.Layout != EDroneUiLayout::Fixed)
		{
			return { Texts.Get(TEXT("atelier.chassis.0")), Texts.Get(TEXT("atelier.chassis.1")), Texts.Get(TEXT("atelier.chassis.2")) };
		}
	}
	else if (Row >= ShopSizeRow && Row < ShopKeepRow && Shop.Drones.Num())
	{
		const EDroneUiSize Size = EDroneUiSize(Row - ShopSizeRow);
		for (const double Value : SizeValues(Size))
		{
			Out.Add(SizeText(Size, Value));
		}
	}
	else if (Row < ShopLayoutRow && Shop.Drones.Num())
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
	Row = ShopRow(Row);
	if (Row == ShopTabRow)
	{
		return bShapeTab;
	}
	if (Row == ShopLayoutRow)
	{
		return Drawn.Shape.Layout < EDroneUiLayout::Other ? (int32)Drawn.Shape.Layout : INDEX_NONE;
	}
	if (Row >= ShopSizeRow && Row < ShopKeepRow)
	{
		return Shop.Drones.Num() ? SizeValues(EDroneUiSize(Row - ShopSizeRow)).Find(Drawn.Shape.Sizes[Row - ShopSizeRow]) : INDEX_NONE;
	}
	return Row == ShopDroneRow ? Drawn.Drone : Row < ShopLayoutRow ? Drawn.Parts[Row - ShopPartRow] : 0;
}

void FDroneUiModel::SetShopRank(int32 Row, int32 To)
{
	if (Current == EDroneUiScreen::Details)
	{
		ShopFinding = To;
		return;
	}
	Row = ShopRow(Row);
	if (Row == ShopTabRow)
	{
		bShapeTab = To == 1;
		return;
	}
	// Pendant un vol ou une écriture, le message à côté des lignes dit quoi faire.
	if (Shop.bFlying || ShopAsked)
	{
		return;
	}
	if (Row == ShopLayoutRow)
	{
		// Sa propre forme si le drone l'a déjà, sinon le point de départ. L'angle de la caméra ne dépend pas des bras.
		const FDroneUiShape& Own = Shop.Drones[Drawn.Drone].Shape;
		const double Camera = Drawn.Shape.Sizes[(int32)EDroneUiSize::Camera];
		Drawn.Shape = (int32)Own.Layout == To ? Own : Shop.Starts[To];
		Drawn.Shape.Sizes[(int32)EDroneUiSize::Camera] = Camera;
	}
	else if (Row >= ShopSizeRow)
	{
		Drawn.Shape.Sizes[Row - ShopSizeRow] = SizeValues(EDroneUiSize(Row - ShopSizeRow))[To];
	}
	else if (Row != ShopDroneRow)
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
	Drawn.Shape = Shop.Drones[Drone].Shape;
	bShopAsk = true;
}

FString FDroneUiModel::ShopLabel(int32 Row) const
{
	static const TCHAR* Main[] = { TEXT("atelier.onglet"), TEXT("vol.drone"), TEXT("atelier.helices"), TEXT("atelier.moteurs"), TEXT("atelier.batteries"), TEXT("atelier.chassis"), TEXT("atelier.bras.avant"), TEXT("atelier.bras.arriere"), TEXT("atelier.place"), TEXT("atelier.camera"), TEXT("atelier.garder"), TEXT("atelier.details"), TEXT("atelier.verifier"), TEXT("vol.voler") };
	static const TCHAR* Details[] = { TEXT("atelier.masse"), TEXT("atelier.poussee"), TEXT("atelier.gaz"), TEXT("atelier.courant"), TEXT("atelier.duree.0"), TEXT("atelier.duree.2"), TEXT("atelier.duree.3"), TEXT("atelier.controles"), TEXT("betaflight.origine") };
	static_assert(UE_ARRAY_COUNT(Main) == ShopFlyRow + 1 && UE_ARRAY_COUNT(Details) == ShopDetails);
	return Texts.Get(Current == EDroneUiScreen::Workshop ? Main[ShopRow(Row)] : Details[Row]);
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
		case OriginDetail:
			return !Shop.Drones.Num() ? Texts.Get(TEXT("commun.vide")) : Texts.Get(IsShopOriginal() ? TEXT("betaflight.rien") : TEXT("commun.maintenir"));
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
	switch (Row = ShopRow(Row))
	{
	case ShopKeepRow:
		return Texts.Get(bReady ? TEXT("atelier.garder.rien") : ShopRefusal() ? TEXT("atelier.garder.impossible") : TEXT("betaflight.a_faire"));
	case ShopLayoutRow:
		return Texts.Get(TEXT("atelier.chassis.fixe"));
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
	const int32 Row = ShopRow(Selected());
	const bool bDetails = Current == EDroneUiScreen::Details;
	TArray<FString> Out;
	auto Say = [&](const TCHAR* Key) { Out.Add(Texts.Get(Key)); };
	if (Notice)
	{
		Out.Add(Texts.Get(Notice->Key, Notice->Values));
	}
	if (bDetails && Row == FindingsDetail && !IsShopLate() && Shop.Findings.Num())
	{
		Out.Add(FindingText(Shop.Findings[ShopRank(Selected())]));
	}
	else if (Shop.bFlying)
	{
		Out.Add(Texts.Get(TEXT("atelier.vol"), { { TEXT("minutes"), LexToString(Shop.Elapsed / 60) }, { TEXT("secondes"), LexToString(Shop.Elapsed % 60) } }));
		Say(bDetails ? TEXT("atelier.vol.continue") : TEXT("atelier.vol.arreter"));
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
	else if (const FDroneUiFinding* Balance = bDetails || !bShapeTab || IsShopLate() ? nullptr : Shop.Findings.FindByPredicate([](const FDroneUiFinding& F) { return F.Code == ShopUnbalanced; }))
	{
		// La forme déplace le centre de gravité : le dire là où cela se corrige.
		Out.Add(FindingText(*Balance));
	}
	if (Shop.After && !Shop.Before && !IsShopLate())
	{
		Say(TEXT("atelier.sans_avant"));
	}
	if (const int32 Tilt = Pilot.Options[EDroneUiOption::Tilt]; !bDetails && Tilt >= 0 && Row == ShopSizeRow + (int32)EDroneUiSize::Camera)
	{
		Out.Add(Texts.Get(TEXT("atelier.camera.fixe"), { { TEXT("n"), LexToString(Tilt) } }));
	}
	if (Out.IsEmpty())
	{
		static const TCHAR* Keys[] = { TEXT("atelier.onglet.detail"), TEXT("atelier.drone.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.piece.detail"), TEXT("atelier.chassis.detail"), TEXT("atelier.bras.detail"), TEXT("atelier.bras.detail"), TEXT("atelier.place.detail"), TEXT("atelier.camera.detail"), TEXT("atelier.garder.detail"), TEXT("atelier.details.detail"), TEXT("atelier.verifier.detail"), TEXT("atelier.voler.detail") };
		static_assert(UE_ARRAY_COUNT(Keys) == ShopFlyRow + 1);
		Say(!bDetails ? Keys[Row] : Row == OriginDetail ? TEXT("atelier.origine.detail") : TEXT("atelier.details.limite"));
		if (bDetails && Row != OriginDetail)
		{
			Say(TEXT("atelier.details.absent"));
			Say(TEXT("atelier.details.pid"));
		}
	}
	return FString::Join(Out, TEXT("\n"));
}

void FDroneUiModel::ShopAccept()
{
	const int32 At = Selected(), Row = ShopRow(At);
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
	if (bWorkshop ? Row < ShopKeepRow : Row != OriginDetail)
	{
		if (bWorkshop && Row != ShopTabRow && (Shop.bFlying || ShopAsked))
		{
			return;
		}
		if (bWorkshop && Row == ShopDroneRow && IsShopDraft())
		{
			Notify({ TEXT("atelier.brouillon.drone"), {} });
		}
		else if (Options(At).Num() > (Rank(At) == INDEX_NONE ? 0 : 1))
		{
			BeforeEdit = Pilot;
			BeforeDrawn = Drawn;
			bBeforeTab = bShapeTab;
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
	if (!bWorkshop)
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
	bShapeTab = false;
	Shop = {};
	Drawn = {};
	bShopAsk = bLeaveDraft = bShopOpened = false;
	ShopAsked.Reset();
	Backend->KeepWorkshop(bKeep);
}

void FDroneUiModel::SyncShop()
{
	const bool bHangar = Current == EDroneUiScreen::Hangar;
	if (bHangar && !bShop && Pilot.Choice.Drone.StartsWith(TEXT("local/")))
	{
		// Seulement pour montrer ce drone ; les drones livrés n'ont pas de fiches de pièces.
		KeepShop(true);
	}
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
		// À l'ouverture, et dans « Ton drone » : celui que le pilote vole, s'il vient d'ici.
		int32 Own = Drawn.Drone;
		if (Shop.Drones.IsValidIndex(Own) && (bHangar || !bShopOpened))
		{
			const int32 Known = Shop.Drones.IndexOfByPredicate([&](const FDroneUiBuild& One) { return !One.Id.IsEmpty() && One.Id.Equals(Pilot.Choice.Drone, ESearchCase::CaseSensitive); });
			// Déjà ouvert dans « Ton drone » pour en montrer un autre : un drone livré repart du modèle.
			Own = Known != INDEX_NONE ? Known : bHangar ? Own : ShopModel();
			bShopOpened = !bHangar;
		}
		if (Own != Drawn.Drone)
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
	if (bHangar)
	{
		// Le dessin seul manque : rien à dire ici, l'atelier le dira.
		return;
	}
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
