// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLatency.h"

#include "DroneSimLibrary.h"
#include "DynamicRHI.h"
#include "Framework/Application/SlateApplication.h"
#include "HAL/IConsoleManager.h"
#include "RHICommandList.h"
#include "Rendering/SlateRenderer.h"

namespace
{
constexpr double SettleSeconds = 0.7;
constexpr double MeasureSeconds = 2.3;

struct FSetting
{
	int32 MaxFps, ThreadLag, SyncType;
};
/** Les valeurs d'origine d'Unreal d'abord. */
constexpr FSetting Settings[] = {
	{ 0, 1, 0 }, { 0, 0, 0 }, { 0, 1, 1 }, { 0, 0, 1 },
	{ 60, 1, 0 }, { 60, 0, 0 }, { 60, 1, 1 }, { 60, 0, 1 },
};

int32 Read(const TCHAR* Name)
{
	const IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name);
	return Variable ? Variable->GetInt() : -1;
}

void Write(const TCHAR* Name, int32 Value)
{
	if (IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name))
	{
		Variable->Set(Value, ECVF_SetByCode);
	}
}
}

FDroneLatency::~FDroneLatency()
{
	if (Handle.IsValid() && FSlateApplication::IsInitialized())
	{
		FSlateApplication::Get().GetRenderer()->OnBackBufferReadyToPresent().Remove(Handle);
	}
}

void FDroneLatency::OnPose()
{
	if (!Handle.IsValid())
	{
		Shared = MakeShared<FShared, ESPMode::ThreadSafe>();
		// Appelé par le rendu ; l'heure est prise quand la carte graphique reçoit l'image.
		Handle = FSlateApplication::Get().GetRenderer()->OnBackBufferReadyToPresent().AddLambda([Data = Shared](SWindow&, ISlateViewportProvider&)
		{
			const double Pose = Data->PoseAt[GFrameCounterRenderThread % 64].load();
			FRHICommandListExecutor::GetImmediateCommandList().EnqueueLambda([Data, Pose](FRHICommandListImmediate&)
			{
				const double Delay = FPlatformTime::Seconds() - Pose;
				if (Pose > 0 && Delay < 1)
				{
					FScopeLock Guard(&Data->Lock);
					Data->Delays.Add(Delay);
				}
			});
		});
	}
	Shared->PoseAt[GFrameCounter % 64] = FPlatformTime::Seconds();
}

bool FDroneLatency::Compare()
{
	const double Now = FPlatformTime::Seconds();
	if (Now < StepEnd)
	{
		if (Now < StepStart)
		{
			// Le temps que le réglage s'établisse.
			FScopeLock Guard(&Shared->Lock);
			Shared->Delays.Reset();
			FirstFrame = GFrameCounter;
			GpuSeconds = 0;
		}
		GpuSeconds += FPlatformTime::ToSeconds(RHIGetGPUFrameCycles());
		return false;
	}
	if (Step >= 0)
	{
		const FSetting& S = Settings[Step];
		Report(FString::Printf(TEXT("vsync=%d images_max=%d OneFrameThreadLag=%d GTSyncType=%d"), Read(TEXT("r.VSync")), S.MaxFps, S.ThreadLag, S.SyncType));
	}
	if (++Step >= UE_ARRAY_COUNT(Settings))
	{
		return true;
	}
	Write(TEXT("t.MaxFPS"), Settings[Step].MaxFps);
	Write(TEXT("r.OneFrameThreadLag"), Settings[Step].ThreadLag);
	Write(TEXT("r.GTSyncType"), Settings[Step].SyncType);
	StepStart = Now + SettleSeconds;
	StepEnd = StepStart + MeasureSeconds;
	return false;
}

void FDroneLatency::Report(const FString& Name)
{
	TArray<double> Delays;
	{
		FScopeLock Guard(&Shared->Lock);
		Delays = MoveTemp(Shared->Delays);
	}
	const uint64 Frames = GFrameCounter - FirstFrame;
	if (Delays.IsEmpty() || Frames == 0)
	{
		UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_LATENCE %s aucune mesure"), *Name);
		return;
	}
	Delays.Sort();
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_LATENCE %s images_s=%.0f pose_a_remise_ms median=%.1f p99=%.1f carte_ms=%.1f"),
		*Name, Frames / MeasureSeconds, 1000 * Delays[Delays.Num() / 2], 1000 * Delays[Delays.Num() * 99 / 100], 1000 * GpuSeconds / Frames);
}
