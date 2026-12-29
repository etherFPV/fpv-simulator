// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimTuner.h"

#include "Async/Async.h"
#include "DroneSimLibrary.h"

static_assert(sizeof(DsTuning) == sizeof(FDroneSimTuner::FNumbers) && offsetof(DsTuning, axes) == 4 && offsetof(DsTuning, angle_limit) == 13 * 4 && offsetof(DsTuning, angle_max_us) == 19 * 4);
static_assert((uint32)FDroneSimTuner::EAction::Reset == DS_TUNER_RESET && (uint32)FDroneSimTuner::EAction::Repair == DS_TUNER_REPAIR);

static DsTuning ToRust(const FDroneSimTuner::FNumbers& In)
{
	DsTuning Out;
	FMemory::Memcpy(&Out, &In, sizeof Out);
	return Out;
}

static FDroneSimTuner::FNumbers FromRust(const DsTuning& In)
{
	FDroneSimTuner::FNumbers Out;
	FMemory::Memcpy(&Out, &In, sizeof Out);
	return Out;
}

TUniquePtr<FDroneSimTuner> FDroneSimTuner::Open(const DsCatalog* Catalog, const FString& Drone, const FString& World, const FString& Betaflight, const FString& Workdir, const TSharedFuture<void>& Before, TFunction<void(const TSharedFuture<void>&)> OnClose)
{
	TUniquePtr<FDroneSimTuner> Out(new FDroneSimTuner);
	Out->OnClose = MoveTemp(OnClose);
	Out->Opening = Async(EAsyncExecution::Thread, [=]() -> DsTuner*
		{
			if (Before.IsValid())
			{
				Before.Wait();
			}
			DsTuner* Opened = nullptr;
			char Error[256] = "";
			if (DroneSim::Api()->open_tuner(Catalog, TCHAR_TO_UTF8(*Drone), World.IsEmpty() ? nullptr : (const char*)FTCHARToUTF8(*World).Get(), TCHAR_TO_UTF8(*Betaflight), TCHAR_TO_UTF8(*Workdir), &Opened, Error, sizeof Error) != DS_OK)
			{
				// Ce texte peut porter un chemin de la machine : au journal seulement.
				UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_BETAFLIGHT %s"), UTF8_TO_TCHAR(Error));
				return nullptr;
			}
			return Opened;
		}).Share();
	return Out;
}

FDroneSimTuner::~FDroneSimTuner()
{
	// Arrêter Betaflight peut prendre 3 s.
	OnClose(Async(EAsyncExecution::Thread, [Opened = Opening]
		{
			if (DsTuner* Old = Opened.Get())
			{
				DroneSim::Api()->close_tuner(Old);
			}
		}).Share());
}

FDroneSimTuner::FView FDroneSimTuner::Read() const
{
	FView Out;
	Out.bBusy = !Opening.IsReady();
	Out.bFailed = !Out.bBusy && !Tuner();
	DsTunerView View;
	if (!Tuner() || DroneSim::Api()->tuner_view(Tuner(), &View) != DS_OK)
	{
		return Out;
	}
	Out.bBusy = View.busy != 0;
	Out.bHasTuning = View.has_tuning != 0;
	Out.Now = FromRust(View.tuning);
	Out.Problem = (int32)View.problem;
	Out.Value = (int32)View.value;
	Out.Min = (int32)View.min;
	Out.Max = (int32)View.max;
	Out.Name = UTF8_TO_TCHAR(reinterpret_cast<const char*>(View.name));
	Out.Done = (int32)View.done;
	Out.bOpenNetwork = View.open_network != 0;
	for (uint32 i = 0; i < View.version_count; ++i)
	{
		const DsTuningVersion& One = View.versions[i];
		Out.Versions.Add({ (int32)One.number, (int32)One.reason, (int64)One.unix_s });
	}
	return Out;
}

void FDroneSimTuner::Apply(const FNumbers& Wanted)
{
	if (Tuner())
	{
		const DsTuning Numbers = ToRust(Wanted);
		DroneSim::Api()->tuner_apply(Tuner(), &Numbers);
	}
}

void FDroneSimTuner::Do(EAction Action, int32 Value)
{
	if (Tuner())
	{
		DroneSim::Api()->tuner_do(Tuner(), (uint32)Action, (uint32)Value);
	}
}

FDroneSimTuner::FNumbers FDroneSimTuner::Preset(int32 Type, int32 Preset, const FNumbers& From)
{
	DsTuning Out = ToRust(From);
	const DsApi* Api = DroneSim::Api();
	return Api && Api->tuning_preset((uint32)Type, (uint32)Preset, &Out) == DS_OK ? FromRust(Out) : From;
}

double FDroneSimTuner::FullStick(const FNumbers& Tuning, int32 Axis)
{
	const DsTuning Numbers = ToRust(Tuning);
	double Speeds[3] = {};
	if (const DsApi* Api = DroneSim::Api())
	{
		Api->tuning_full_stick(&Numbers, &Speeds);
	}
	return Speeds[Axis];
}

void FDroneSimTuner::Bounds(int32 Type, FNumbers& OutLow, FNumbers& OutHigh)
{
	DsTuning Low = {}, High = {};
	if (const DsApi* Api = DroneSim::Api())
	{
		Api->tuning_bounds((uint32)Type, &Low, &High);
	}
	OutLow = FromRust(Low);
	OutHigh = FromRust(High);
}
