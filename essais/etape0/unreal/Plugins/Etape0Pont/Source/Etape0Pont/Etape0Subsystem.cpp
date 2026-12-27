// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Etape0Subsystem.h"

#include "Engine/Engine.h"
#include "Etape0Api.h"

void UEtape0Subsystem::Initialize(FSubsystemCollectionBase& Collection)
{
	Super::Initialize(Collection);
	const FEtape0Api* Api = FEtape0Api::Get();
	if (!Api || !Api->StartFromEnvironment())
	{
		UE_LOG(LogEtape0, Error, TEXT("Essai non lancé"));
		return;
	}
	LastFrame = GFrameCounter;
	LastTime = FPlatformTime::Seconds();
	Ticker = FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateUObject(this, &UEtape0Subsystem::Report), 1.0f);
}

void UEtape0Subsystem::Deinitialize()
{
	FTSTicker::GetCoreTicker().RemoveTicker(Ticker);
	if (const FEtape0Api* Api = FEtape0Api::Get())
	{
		Api->Stop();
	}
	Super::Deinitialize();
}

bool UEtape0Subsystem::Report(float)
{
	const FEtape0Api* Api = FEtape0Api::Get();
	if (!Api)
	{
		return false;
	}
	const FE0Stats S = Api->GetStats();
	const double Now = FPlatformTime::Seconds();
	const double FrameMs = 1000.0 * (Now - LastTime) / FMath::Max<uint64>(GFrameCounter - LastFrame, 1);
	LastFrame = GFrameCounter;
	LastTime = Now;
	const FString Line = FString::Printf(
		TEXT("ETAPE0 state=%u priority=%u steps=%llu replies=%llu late_steps=%llu wake_p50_us=%.0f wake_p99_us=%.0f wake_max_us=%.0f max_gap_ms=%.2f frame_ms=%.2f"),
		S.State, S.Priority, S.Steps, S.Replies, S.LateSteps, S.WakeP50Us, S.WakeP99Us, S.WakeMaxUs, S.MaxGapMs, FrameMs);
	UE_LOG(LogEtape0, Display, TEXT("%s"), *Line);
	if (S.State == 3 && !bErrorShown)
	{
		bErrorShown = true;
		UE_LOG(LogEtape0, Error, TEXT("ETAPE0 erreur : %s"), *Api->GetError());
	}
	if (GEngine)
	{
		GEngine->AddOnScreenDebugMessage(1, 1.5f, S.State == 3 ? FColor::Red : FColor::Green, Line);
	}
	return true;
}
