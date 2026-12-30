// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Faux atelier : répond aussitôt. Nombres inventés, mais mêmes codes que `DS_WORKSHOP_*` et `DS_FINDING_*`. */
#include "DroneUiFakeBackend.h"

void FDroneUiFakeBackend::KeepWorkshop(bool bKeep)
{
	if (bKeep && FakeWorkshop.Drones.IsEmpty() && !FakeWorkshop.Problem)
	{
		FakeWorkshop.Parts[0] = { { {}, 0.0042, { 0.127, 0.109, 3 } }, { {}, 0.0036, { 0.122, 0.102, 3 } }, { TEXT("Grande hélice d'atelier au nom très long"), 0.006, { 0.152, 0.114, 2 } } };
		FakeWorkshop.Parts[1] = { { {}, 0.032, { 1900 } }, { {}, 0.034, { 1700 } } };
		FakeWorkshop.Parts[2] = { { {}, 0.21, { 6, 1.3 } }, { {}, 0.236, { 6, 1.48 } }, { {}, 0.34, { 6, 2.2 } } };
		FakeWorkshop.Drones.Add({ {}, TEXT("5 pouces générique"), true, EDroneUiCheck::Never, { 0, 0, 0 }, { EDroneUiLayout::X, { 0.1103, 0.1103, -0.018, 25 } } });
		FakeWorkshop.Low = { EDroneUiLayout::X, { 0.088, 0.088, -0.06, 0 } };
		FakeWorkshop.High = { EDroneUiLayout::X, { 0.123, 0.123, 0.02, 60 } };
		FakeWorkshop.Starts[0] = FakeWorkshop.Drones[0].Shape;
		FakeWorkshop.Starts[1] = { EDroneUiLayout::StretchedX, { 0.1103, 0.1103, -0.018, 25 } };
		FakeWorkshop.Starts[2] = { EDroneUiLayout::DeadCat, { 0.115, 0.115, -0.037, 25 } };
	}
	bWorkshopKept = bKeep;
	FakeWorkshop.bBusy = FakeWorkshop.bFlying = false;
	if (FakeWorkshop.Drones.Num())
	{
		FakeWorkshop.Problem = 0;
		Judge({ 0, { INDEX_NONE, INDEX_NONE, INDEX_NONE }, FakeWorkshop.Drones[0].Shape });
	}
	FakeWorkshop.Done = 0;
}

void FDroneUiFakeBackend::Judge(const FDroneUiDraft& Wanted)
{
	FDroneUiWorkshop& W = FakeWorkshop;
	const FDroneUiBuild& Drone = W.Drones[Wanted.Drone];
	W.Draft = Wanted;
	bool bSame = Wanted.Shape == Drone.Shape;
	for (int32 i = 0; i < DroneUiSlots; ++i)
	{
		W.Draft.Parts[i] = Wanted.Parts[i] == INDEX_NONE ? Drone.Parts[i] : Wanted.Parts[i];
		bSame &= W.Draft.Parts[i] == Drone.Parts[i];
	}
	W.bKept = bSame && !Drone.bModel;
	W.Findings.Reset();
	auto Report = [&](const int32 (&Parts)[DroneUiSlots], const FDroneUiShape& Shape) -> TOptional<FDroneUiReport>
	{
		for (const int32 Part : Parts)
		{
			if (Part == INDEX_NONE)
			{
				return {};
			}
		}
		const FDroneUiPart &Prop = W.Parts[0][Parts[0]], &Motor = W.Parts[1][Parts[1]], &Battery = W.Parts[2][Parts[2]];
		FDroneUiReport Out;
		Out.Mass = 0.35 + 4 * Prop.Mass + 4 * Motor.Mass + Battery.Mass;
		Out.Thrust = 5.7 / Out.Mass;
		Out.Current = 109;
		Out.FrontShare = 0.54 + 4 * (Shape.Sizes[2] + 0.018);
		Out.Agility = FVector2D(162 / Shape.Sizes[0], 106 / Shape.Sizes[1]);
		Out.Hover = FVector2D(0.34, 0.41) * Out.Mass;
		for (int32 i = 0; i < 4; ++i)
		{
			Out.Endurance[i] = FVector2D(230, 420) * Battery.Values[1] / Out.Mass / (1 + i);
		}
		return Out;
	};
	W.Before = Report(Drone.Parts, Drone.Shape);
	W.After = Report(W.Draft.Parts, W.Draft.Shape);
	const TOptional<FDroneUiReport> Origin = Report(W.Drones[0].Parts, W.Drones[0].Shape);
	W.Origin = Origin ? Origin->Agility : FVector2D::ZeroVector;
	W.Problem = W.After ? 0 : 11;
	if (W.Draft.Parts[0] == 2)
	{
		// Des hélices de 152 mm se touchent.
		W.Findings.Add({ 1, true, -12.4, 0, 0, 0 });
	}
	if (FMath::Min(W.Draft.Shape.Sizes[0], W.Draft.Shape.Sizes[1]) < 0.09)
	{
		W.Findings.Add({ 1, true, -1.5, 0 });
	}
	if (W.Draft.Shape.Layout == EDroneUiLayout::DeadCat && W.Draft.Shape.Sizes[2] > -0.035)
	{
		W.Findings.Add({ 12, false, 15.3, 10 });
	}
	if (W.Draft.Parts[2] == 2)
	{
		W.Findings.Add({ 12, false, 6.2, 5 });
	}
}

void FDroneUiFakeBackend::TryParts(const FDroneUiDraft& Wanted)
{
	if (!FakeWorkshop.bBusy)
	{
		++Tries;
		Judge(Wanted);
		++FakeWorkshop.Done;
	}
}

void FDroneUiFakeBackend::WorkshopDo(EDroneUiWorkshopAction Action)
{
	FDroneUiWorkshop& W = FakeWorkshop;
	if (Action == EDroneUiWorkshopAction::Stop)
	{
		if (W.bFlying)
		{
			W.bBusy = W.bFlying = false;
			W.Problem = 7;
			++W.Done;
		}
		return;
	}
	if (W.bBusy)
	{
		return;
	}
	if (Action == EDroneUiWorkshopAction::Validate)
	{
		W.bBusy = W.bFlying = true;
		W.Elapsed = 0;
		if (!bLongCheck)
		{
			EndCheck();
		}
		return;
	}
	++W.Done;
	W.Problem = W.Findings.ContainsByPredicate([](const FDroneUiFinding& F) { return F.bRefusal; });
	if (W.Problem || !W.After)
	{
		return;
	}
	++Keeps;
	int32 Rank = W.Draft.Drone;
	if (W.Drones[Rank].bModel)
	{
		const int32 Copy = W.Drones.Num() + 1;
		FDroneUiBuild New = W.Drones[Rank];
		New.Id = FString::Printf(TEXT("local/essai-%d"), Copy);
		New.Name += FString::Printf(TEXT(" %d"), Copy);
		New.bModel = false;
		Rank = W.Drones.Add(New);
		FDroneUiDrone& Listed = FakeDrones.AddDefaulted_GetRef();
		Listed.Id = New.Id;
		Listed.Name = New.Name;
		Listed.Cells = 6;
	}
	FDroneUiBuild& Drone = W.Drones[Rank];
	Drone.Check = EDroneUiCheck::Never;
	for (int32 i = 0; i < DroneUiSlots; ++i)
	{
		Drone.Parts[i] = W.Draft.Parts[i];
	}
	Drone.Shape = W.Draft.Shape;
	Judge({ Rank, { INDEX_NONE, INDEX_NONE, INDEX_NONE }, Drone.Shape });
	FDroneUiDrone* Listed = FakeDrones.FindByPredicate([&](const FDroneUiDrone& D) { return D.Id == Drone.Id; });
	Listed->Mass = W.After->Mass;
	Listed->bCheckFailed = false;
}

void FDroneUiFakeBackend::EndCheck()
{
	FDroneUiWorkshop& W = FakeWorkshop;
	W.bBusy = W.bFlying = false;
	++W.Done;
	W.Problem = CheckFails ? 4 : 0;
	W.Failed = CheckFails;
	FDroneUiBuild& Drone = W.Drones[W.Draft.Drone];
	Drone.Check = CheckFails ? EDroneUiCheck::Failed : EDroneUiCheck::Flown;
	FakeDrones.FindByPredicate([&](const FDroneUiDrone& D) { return D.Id == Drone.Id; })->bCheckFailed = CheckFails != 0;
}
