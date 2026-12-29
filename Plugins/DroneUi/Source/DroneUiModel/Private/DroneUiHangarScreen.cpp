// Copyright 2026 etherFPV contributors. Apache-2.0.
/** « Ton drone » : le choisir, voler tout de suite, ou le préparer. Chaque ligne dit où en est la préparation. */
#include "DroneUiModel.h"
#include "DroneUiWorlds.h"

FString FDroneUiModel::HangarLabel(int32 Row) const
{
	static const TCHAR* Labels[] = { TEXT("vol.drone"), TEXT("hangar.voler"), TEXT("hangar.materiel"), TEXT("etat.betaflight"), TEXT("reglages.commandes") };
	static_assert(UE_ARRAY_COUNT(Labels) == DroneUiHangarRows);
	return Texts.Get(Labels[Row]);
}

FString FDroneUiModel::HangarValue(int32 Row) const
{
	switch ((EDroneUiHangar)Row)
	{
	case EDroneUiHangar::Hardware:
		return Texts.Get(Pilot.Choice.Drone.StartsWith(TEXT("local/")) ? TEXT("hangar.materiel.tien") : TEXT("hangar.materiel.livre"));
	case EDroneUiHangar::Betaflight:
	{
		static const TCHAR* States[] = { TEXT("commun.vide"), TEXT("hangar.jamais"), TEXT("hangar.pret"), TEXT("hangar.change"), TEXT("hangar.abime"), TEXT("hangar.controler") };
		return Texts.Get(LastBetaflight == EDroneUiBetaflight::Missing ? TEXT("hangar.absent") : States[(int32)Prepared]);
	}
	case EDroneUiHangar::Controls:
	{
		static const TCHAR* Devices[] = { TEXT("etat.appareil"), TEXT("etat.radio"), TEXT("etat.manette"), TEXT("etat.au_vol") };
		return Texts.Get(LastDevice != EDroneUiDevice::None && !bLastCalibrated ? TEXT("hangar.etalonner") : Devices[(int32)LastDevice]);
	}
	default:
		return {};
	}
}

FString FDroneUiModel::HangarSubtitle() const
{
	if (Notice)
	{
		return Texts.Get(Notice->Key, Notice->Values);
	}
	switch ((EDroneUiHangar)Selected())
	{
	case EDroneUiHangar::Drone:
	{
		const TOptional<FDroneUiMessage> Why = Problem(EDroneUiRow::Drone);
		return Why ? Texts.Get(Why->Key, Why->Values) : Texts.Get(TEXT("hangar.sous_titre"));
	}
	case EDroneUiHangar::Fly:
		return Texts.Get(TEXT("hangar.voler.detail"));
	case EDroneUiHangar::Hardware:
		return Texts.Get(Pilot.Choice.Drone.StartsWith(TEXT("local/")) ? TEXT("hangar.materiel.tien.detail") : TEXT("hangar.materiel.livre.detail"));
	case EDroneUiHangar::Betaflight:
	{
		static const TCHAR* States[] = { TEXT("hangar.betaflight.detail"), TEXT("hangar.jamais.detail"), TEXT("hangar.betaflight.detail"), TEXT("hangar.change.detail"), TEXT("hangar.abime.detail"), TEXT("hangar.controler.detail") };
		return Texts.Get(States[(int32)Prepared]);
	}
	default:
		return Texts.Get(TEXT("hangar.commandes.detail"));
	}
}

TArray<FDroneUiModel::FPair> FDroneUiModel::Sheet() const
{
	const FDroneUiDrone& One = Drone();
	auto Line = [&](const TCHAR* Name, const FString& Value) { return FPair{ Texts.Get(Name), Value.IsEmpty() ? Texts.Get(TEXT("commun.vide")) : Value }; };
	const FString Mass = One.Mass <= 0 ? FString() : Texts.Get(TEXT("atelier.grammes"), { { TEXT("n"), Number(1000 * One.Mass, 0) } });
	const FString Width = One.Width <= 0 ? FString() : Texts.Get(TEXT("hangar.cm"), { { TEXT("n"), Number(100 * One.Width, One.Width < 0.1 ? 1 : 0) } });
	return { Line(TEXT("atelier.masse"), Mass), Line(TEXT("hangar.batterie"), One.Cells > 0 ? LexToString(One.Cells) + TEXT("S") : FString()), Line(TEXT("hangar.largeur"), Width),
		Line(TEXT("hangar.realisme"), Texts.Get(One.bCalibrated ? TEXT("effet.drone.cale_seul") : TEXT("effet.drone.non_cale_seul"))) };
}

FString FDroneUiModel::WorldFor(const FDroneUiDrone& One) const
{
	const FDroneUiWorld* World = OtherWorld();
	if (DroneUiWorlds::Allows(World, One) || (!World && !Pilot.Choice.World.IsEmpty()))
	{
		return Pilot.Choice.World;
	}
	if (DroneUiWorlds::Allows(nullptr, One))
	{
		return {};
	}
	const FDroneUiWorld* Fit = Backend->Worlds().FindByPredicate([&](const FDroneUiWorld& W) { return W.State == EDroneUiContent::Available && DroneUiWorlds::Allows(&W, One); });
	return Fit ? Fit->Id : Pilot.Choice.World;
}

void FDroneUiModel::FollowDrone()
{
	if (!Problem(EDroneUiRow::Drone))
	{
		Pilot.Choice.World = WorldFor(Drone());
	}
}

void FDroneUiModel::SyncHangar(bool bAgain)
{
	if (Current != EDroneUiScreen::Hangar)
	{
		return;
	}
	const FString World = WorldFor(Drone()), Now = Pilot.Choice.Drone + TEXT("|") + World;
	if (!bAgain && Now == PreparedFor)
	{
		return;
	}
	PreparedFor = Now;
	const EDroneUiPrepared Before = Prepared;
	Prepared = Problem(EDroneUiRow::Drone) ? EDroneUiPrepared::Unknown : Backend->Prepared(Pilot.Choice.Drone, World);
	Changes += Prepared != Before;
}

void FDroneUiModel::HangarAccept()
{
	const EDroneUiHangar Row = (EDroneUiHangar)Selected();
	const bool bPilot = LastDevice == EDroneUiDevice::AtFlight || (LastDevice != EDroneUiDevice::None && bLastCalibrated);
	const TOptional<FDroneUiMessage> Why = Problem(EDroneUiRow::Drone);
	// Un montage refusé se répare à l'atelier.
	const bool bRepair = Row == EDroneUiHangar::Hardware && Pilot.Choice.Drone.StartsWith(TEXT("local/"));
	if (Why && Row != EDroneUiHangar::Controls && !bRepair)
	{
		Notify(*Why);
		return;
	}
	FollowDrone();
	auto Go = [this](EDroneUiScreen Screen)
	{
		OpenMore(Screen);
		bFromHangar = true;
	};
	switch (Row)
	{
	case EDroneUiHangar::Fly:
		// Un contrôle raté ouvre l'étape où agir.
		if (!bPilot)
		{
			Go(EDroneUiScreen::Controls);
			Notify({ LastDevice == EDroneUiDevice::None ? TEXT("refus.appareil") : TEXT("refus.etalonnage"), {} });
		}
		else if (LastBetaflight == EDroneUiBetaflight::BadSetting || Prepared == EDroneUiPrepared::Damaged)
		{
			const bool bDamaged = Prepared == EDroneUiPrepared::Damaged;
			Go(EDroneUiScreen::Betaflight);
			Notify({ bDamaged ? TEXT("hangar.abime.detail") : TEXT("refus.reglage"), {} });
		}
		else
		{
			Open(EDroneUiScreen::PreFlight);
		}
		break;
	case EDroneUiHangar::Hardware:
		Go(EDroneUiScreen::Workshop);
		break;
	case EDroneUiHangar::Betaflight:
		if (const TOptional<FDroneUiMessage> Lost = Problem(EDroneUiRow::World))
		{
			// Monde retiré avec son extension : ses réglages aussi. Un autre se choisit avant le vol.
			Notify(*Lost);
			break;
		}
		// Rien à brancher : cet écran dit pourquoi, et répare.
		Go(LastBetaflight == EDroneUiBetaflight::Missing || LastBetaflight == EDroneUiBetaflight::BadSetting || Prepared == EDroneUiPrepared::Damaged ? EDroneUiScreen::Betaflight : EDroneUiScreen::Bench);
		break;
	default:
		Go(EDroneUiScreen::Controls);
	}
}
