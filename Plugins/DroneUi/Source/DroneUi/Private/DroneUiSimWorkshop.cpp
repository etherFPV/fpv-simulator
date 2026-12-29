// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Atelier du vrai simulateur. */
#include "DroneSimWorkshop.h"
#include "DroneUiSimBackend.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiWorkshop, Log, All);

static_assert(DroneUiSlots == FDroneSimWorkshop::Slots && (int32)EDroneUiWorkshopAction::Stop == (int32)FDroneSimWorkshop::EAction::Stop);

static TOptional<FDroneUiReport> FromWorkshop(const TOptional<FDroneSimWorkshop::FReport>& In)
{
	if (!In)
	{
		return {};
	}
	FDroneUiReport Out;
	Out.Mass = In->Mass;
	Out.Thrust = In->Thrust;
	Out.Current = In->Current;
	Out.Hover = In->Hover;
	for (int32 i = 0; i < FDroneSimWorkshop::Times; ++i)
	{
		Out.Endurance[i] = In->Endurance[i];
	}
	Out.Source = (EDroneUiSource)In->Source;
	return Out;
}

EDroneUiPrepared FDroneUiSimBackend::Prepared(const FString& Drone, const FString& World) const
{
	// INDEX_NONE, puis DS_PREPARED_*.
	return EDroneUiPrepared(Sim.ReadPrepared(Drone, World) + 1);
}

void FDroneUiSimBackend::KeepWorkshop(bool bKeep)
{
	bShopCopying = false;
	if (Shop && ShopSeen.bKept && !ShopSeen.bBusy)
	{
		// La liste se relit hors du fil du jeu : montrer déjà le drone gardé, sans sa masse, qu'elle dira.
		const FDroneUiBuild& Kept = ShopSeen.Drones[ShopSeen.Draft.Drone];
		FDroneUiDrone* Known = SimDrones.FindByPredicate([&](const FDroneUiDrone& D) { return D.Id.Equals(Kept.Id, ESearchCase::CaseSensitive); });
		FDroneUiDrone& Drone = Known ? *Known : SimDrones.AddDefaulted_GetRef();
		Drone = {};
		Drone.Id = Kept.Id;
		Drone.Name = Drone.NameEn = Kept.Name;
		Drone.bCheckFailed = Kept.Check == EDroneUiCheck::Failed;
	}
	if (Shop)
	{
		Sim.CloseWorkshop(MoveTemp(Shop));
	}
	ShopSeen = {};
	// Ouvert à la première lecture : le précédent, ou un vol, se ferme peut-être encore.
	ShopSeen.bBusy = bKeep;
}

FDroneUiWorkshop FDroneUiSimBackend::Workshop()
{
	if (!Shop && ShopSeen.bBusy)
	{
		FString Error;
		Shop = Sim.OpenWorkshop(Error);
		if (!Error.IsEmpty())
		{
			// Ce texte peut porter un chemin de la machine : au journal seulement.
			UE_LOG(LogDroneUiWorkshop, Warning, TEXT("DRONEUI_ATELIER %s"), *Error);
			ShopSeen.bBusy = false;
			// DS_WORKSHOP_FILES
			ShopSeen.Problem = 12;
		}
	}
	if (!Shop)
	{
		return ShopSeen;
	}
	const FDroneSimWorkshop::FView View = Shop->Read();
	if (View.Done != ShopSeen.Done)
	{
		ShopSeen.Drones.Reset();
		for (const FDroneSimWorkshop::FDrone& One : Shop->Drones())
		{
			ShopSeen.Drones.Add({ One.Id, One.Name, One.bModel, (EDroneUiCheck)One.Check, { One.Parts[0], One.Parts[1], One.Parts[2] } });
		}
		for (int32 i = 0; i < DroneUiSlots; ++i)
		{
			ShopSeen.Parts[i].Reset();
			for (const FDroneSimWorkshop::FPart& One : Shop->Parts(i))
			{
				ShopSeen.Parts[i].Add({ One.Name, One.Mass, { One.Values[0], One.Values[1], One.Values[2] } });
			}
		}
	}
	ShopSeen.bBusy = View.bBusy;
	ShopSeen.bFlying = View.bFlying;
	ShopSeen.bKept = View.bKept;
	ShopSeen.Elapsed = View.Elapsed;
	ShopSeen.Done = View.Done;
	ShopSeen.Problem = View.Problem;
	ShopSeen.Failed = View.Failed;
	ShopSeen.Draft = { View.Drone, { View.Parts[0], View.Parts[1], View.Parts[2] } };
	if (bShopCopying && !View.bBusy)
	{
		bShopCopying = false;
		if (View.bKept && ShopSeen.Drones.IsValidIndex(View.Drone) && !ShopSeen.Drones[View.Drone].bModel)
		{
			Sim.CopySettings(ShopSeen.Drones[View.Drone].Id);
		}
	}
	ShopSeen.Before = FromWorkshop(View.Before);
	ShopSeen.After = FromWorkshop(View.After);
	ShopSeen.Findings.Reset();
	for (const FDroneSimWorkshop::FFinding& One : View.Findings)
	{
		ShopSeen.Findings.Add({ One.Code, One.bRefusal, One.Value, One.Limit, One.TrySlot, One.TryPart });
	}
	return ShopSeen;
}

void FDroneUiSimBackend::TryParts(const FDroneUiDraft& Wanted)
{
	if (Shop)
	{
		Shop->Try(Wanted.Drone, Wanted.Parts);
	}
}

void FDroneUiSimBackend::WorkshopDo(EDroneUiWorkshopAction Action)
{
	if (Shop)
	{
		bShopCopying |= Action == EDroneUiWorkshopAction::Keep && ShopSeen.Drones.IsValidIndex(ShopSeen.Draft.Drone) && ShopSeen.Drones[ShopSeen.Draft.Drone].bModel;
		Shop->Do((FDroneSimWorkshop::EAction)Action);
	}
}
