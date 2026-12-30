// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimWorkshop.h"

#include "DroneSimConvert.h"
#include "DroneSimLibrary.h"

static_assert((uint32)FDroneSimWorkshop::EAction::Keep == DS_WORKSHOP_KEEP && (uint32)FDroneSimWorkshop::EAction::Validate == DS_WORKSHOP_VALIDATE && (uint32)FDroneSimWorkshop::EAction::Stop == DS_WORKSHOP_STOP);
// DS_WORKSHOP_SAME devient INDEX_NONE, et l'inverse, par simple conversion.
static_assert((int32)DS_WORKSHOP_SAME == INDEX_NONE);
static_assert(UE_ARRAY_COUNT(DsWorkshopView::parts) == FDroneSimWorkshop::Slots && UE_ARRAY_COUNT(DsWorkshopReport::endurance_s) == FDroneSimWorkshop::Times);

static_assert(UE_ARRAY_COUNT(DsWorkshopView::shape_starts) == UE_ARRAY_COUNT(FDroneSimWorkshop::FView::Starts));

static FDroneSimWorkshop::FShape WorkshopShape(const DsWorkshopShape& In)
{
	return { (int32)In.layout, { In.front_m, In.rear_m, In.battery_m, In.camera_deg } };
}

static FVector WorkshopPoint(const float* Metres)
{
	return DroneSim::ToUnreal({ Metres[0], Metres[1], Metres[2] });
}

FVector FDroneSimPiece::At(int32 Vertex) const
{
	return WorkshopPoint(Vertices.GetData() + 3 * Vertex);
}

static FString WorkshopText(const uint8* Text)
{
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text));
}

static FDroneSimWorkshop::FReport WorkshopReport(const DsWorkshopReport& In)
{
	FDroneSimWorkshop::FReport Out;
	Out.Mass = In.mass_kg;
	Out.Thrust = In.thrust;
	Out.Current = In.max_current_a;
	Out.Hover = FVector2D(In.hover[0], In.hover[1]);
	for (int32 i = 0; i < FDroneSimWorkshop::Times; ++i)
	{
		Out.Endurance[i] = FVector2D(In.endurance_s[i][0], In.endurance_s[i][1]);
	}
	Out.Source = (int32)In.source;
	Out.FrontShare = In.front_share;
	Out.Agility = FVector2D(In.agility[0], In.agility[1]);
	return Out;
}

TUniquePtr<FDroneSimWorkshop> FDroneSimWorkshop::Open(const FString& Player, const FString& Headless, const FString& Betaflight, const FString& ModelTuning, FString& OutError)
{
	const DsApi* Api = DroneSim::Api();
	if (!Api)
	{
		OutError = DroneSim::LoadError();
		return nullptr;
	}
	DsWorkshop* Out = nullptr;
	char Error[256] = "";
	if (Api->open_workshop(TCHAR_TO_UTF8(*Player), TCHAR_TO_UTF8(*Headless), TCHAR_TO_UTF8(*Betaflight), TCHAR_TO_UTF8(*ModelTuning), &Out, Error, sizeof Error) != DS_OK)
	{
		OutError = UTF8_TO_TCHAR(Error);
		return nullptr;
	}
	return TUniquePtr<FDroneSimWorkshop>(new FDroneSimWorkshop(Out));
}

FDroneSimWorkshop::~FDroneSimWorkshop()
{
	Do(EAction::Stop);
	DroneSim::Api()->close_workshop(Workshop);
}

FDroneSimWorkshop::FView FDroneSimWorkshop::Read() const
{
	FView Out;
	DsWorkshopView View;
	if (DroneSim::Api()->workshop_view(Workshop, &View) != DS_OK)
	{
		return Out;
	}
	Out.bBusy = View.busy != 0;
	Out.bFlying = View.flying != 0;
	Out.bKept = View.kept != 0;
	Out.Elapsed = (int32)View.elapsed_s;
	Out.Done = (int32)View.done;
	Out.Problem = (int32)View.problem;
	Out.Failed = (int32)View.failed;
	Out.Drone = (int32)View.drone;
	for (int32 i = 0; i < Slots; ++i)
	{
		Out.Parts[i] = (int32)View.parts[i];
	}
	Out.Shape = WorkshopShape(View.shape);
	Out.Low = WorkshopShape(View.shape_low);
	Out.High = WorkshopShape(View.shape_high);
	for (int32 i = 0; i < UE_ARRAY_COUNT(Out.Starts); ++i)
	{
		Out.Starts[i] = WorkshopShape(View.shape_starts[i]);
	}
	Out.Origin = FVector2D(View.origin_agility[0], View.origin_agility[1]);
	if (View.has_before)
	{
		Out.Before = WorkshopReport(View.before);
	}
	if (View.has_after)
	{
		Out.After = WorkshopReport(View.after);
	}
	for (uint32 i = 0; i < View.finding_count; ++i)
	{
		const DsWorkshopFinding& One = View.findings[i];
		Out.Findings.Add({ (int32)One.code, One.refusal != 0, One.value, One.limit, (int32)One.try_slot, (int32)One.try_part });
	}
	return Out;
}

TArray<FDroneSimWorkshop::FDrone> FDroneSimWorkshop::Drones() const
{
	TArray<FDrone> Out;
	DsWorkshopDrone One;
	for (uint32 k = 0; DroneSim::Api()->workshop_drone(Workshop, k, &One) == DS_OK; ++k)
	{
		FDrone& New = Out.AddDefaulted_GetRef();
		New.Id = WorkshopText(One.id);
		New.Name = WorkshopText(One.name);
		for (int32 i = 0; i < Slots; ++i)
		{
			New.Parts[i] = (int32)One.parts[i];
		}
		New.bModel = One.model != 0;
		New.bReady = One.ready != 0;
		New.Check = (int32)One.check;
		New.Shape = WorkshopShape(One.shape);
	}
	return Out;
}

TArray<FDroneSimWorkshop::FPart> FDroneSimWorkshop::Parts(int32 Slot) const
{
	TArray<FPart> Out;
	DsWorkshopPart One;
	for (uint32 k = 0; DroneSim::Api()->workshop_part(Workshop, (uint32)Slot, k, &One) == DS_OK; ++k)
	{
		FPart& New = Out.AddDefaulted_GetRef();
		if (One.local)
		{
			// « local/ma-batterie » : seul son nom aide.
			New.Name = WorkshopText(One.id);
			New.Name.RightChopInline(New.Name.Find(TEXT("/")) + 1);
		}
		New.Mass = One.mass_kg;
		for (int32 i = 0; i < 3; ++i)
		{
			New.Values[i] = One.values[i];
		}
	}
	return Out;
}

void FDroneSimWorkshop::Try(int32 Drone, const int32 (&Wanted)[Slots], const FShape& Shape)
{
	const uint32 Ranks[Slots] = { (uint32)Wanted[0], (uint32)Wanted[1], (uint32)Wanted[2] };
	const DsWorkshopShape Form = { (uint32)Shape.Layout, 0, Shape.Sizes[0], Shape.Sizes[1], Shape.Sizes[2], Shape.Sizes[3] };
	DroneSim::Api()->workshop_try(Workshop, (uint32)Drone, &Ranks, &Form);
}

TSharedPtr<const FDroneSimModel> FDroneSimWorkshop::Model(bool bKept) const
{
	DsWorkshopModel In;
	if (DroneSim::Api()->workshop_model(Workshop, bKept, &In) != DS_OK || !In.count)
	{
		return {};
	}
	const TSharedRef<FDroneSimModel> Out = MakeShared<FDroneSimModel>();
	Out->Cg = DroneSim::ToUnreal(In.cg_m);
	for (const DsWorkshopPiece& One : MakeArrayView(In.pieces, In.count))
	{
		FDroneSimPiece& New = Out->Pieces.AddDefaulted_GetRef();
		New.Slot = UTF8_TO_TCHAR(One.mesh.name);
		New.Vertices.Append(One.mesh.vertices, 3 * One.mesh.vertex_count);
		New.Triangles.Append(One.mesh.triangles, 3 * One.mesh.triangle_count);
		New.Roles.Append(One.roles, One.mesh.triangle_count);
		New.Apart = WorkshopPoint(One.apart_m);
		New.Center = WorkshopPoint(One.center_m);
		New.Axis = WorkshopPoint(One.axis).GetSafeNormal(UE_SMALL_NUMBER, FVector::UpVector);
		// La réflexion retourne le sens d'une rotation.
		New.Spin = -One.spin;
	}
	return Out;
}

void FDroneSimWorkshop::Do(EAction Action)
{
	bWritten |= Action != EAction::Stop;
	DroneSim::Api()->workshop_do(Workshop, (uint32)Action);
}
