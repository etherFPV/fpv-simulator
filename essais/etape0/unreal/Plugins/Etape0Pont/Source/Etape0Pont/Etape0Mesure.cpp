// Copyright 2026 etherFPV contributors. Apache-2.0.
// Scène construite par le code (aucun asset) et mesures d'affichage.
#include "Camera/CameraActor.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Containers/Ticker.h"
#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"
#include "Etape0Api.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"

namespace
{
/** Un cas change les réglages du précédent : on voit le coût de chacun. */
struct FCase
{
	const TCHAR* Name;
	const TCHAR* Resolution;
	TArray<TPair<const TCHAR*, int32>> Settings;
};
const TArray<FCase>& Cases()
{
	static const TArray<FCase> List = {
		{ TEXT("1080p_defaut"), TEXT("1920x1080w"), { { TEXT("r.ScreenPercentage"), 100 } } },
		{ TEXT("1080p_sans_nuages"), TEXT("1920x1080w"), { { TEXT("r.VolumetricCloud"), 0 } } },
		{ TEXT("1080p_taa"), TEXT("1920x1080w"), { { TEXT("r.AntiAliasingMethod"), 2 } } },
		{ TEXT("1080p_taa_lumen"), TEXT("1920x1080w"), { { TEXT("r.DynamicGlobalIlluminationMethod"), 1 }, { TEXT("r.ReflectionMethod"), 1 } } },
		{ TEXT("4k_moitie_taa"), TEXT("3840x2160wf"), { { TEXT("r.DynamicGlobalIlluminationMethod"), 0 }, { TEXT("r.ReflectionMethod"), 0 }, { TEXT("r.ScreenPercentage"), 50 } } },
		{ TEXT("4k_complet_taa"), TEXT("3840x2160wf"), { { TEXT("r.ScreenPercentage"), 100 } } },
	};
	return List;
}
constexpr double WarmSeconds = 3;
constexpr double MeasureSeconds = 4;

ACameraActor* BuildScene(UWorld* World)
{
	auto* Sun = World->SpawnActor<ADirectionalLight>(FVector::ZeroVector, FRotator(-45, 30, 0));
	Sun->SetMobility(EComponentMobility::Movable);
	Cast<UDirectionalLightComponent>(Sun->GetLightComponent())->SetAtmosphereSunLight(true);
	World->SpawnActor<ASkyAtmosphere>();
	auto* Sky = World->SpawnActor<ASkyLight>();
	Sky->GetLightComponent()->SetMobility(EComponentMobility::Movable);
	Sky->GetLightComponent()->SetRealTimeCapture(true);

	UStaticMesh* Cube = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube"));
	auto Add = [World, Cube](const FVector& Location, const FVector& Scale)
	{
		auto* Actor = World->SpawnActor<AStaticMeshActor>(Location, FRotator::ZeroRotator);
		Actor->SetMobility(EComponentMobility::Movable);
		Actor->GetStaticMeshComponent()->SetStaticMesh(Cube);
		Actor->SetActorScale3D(Scale);
	};
	Add(FVector(0, 0, -50), FVector(400, 400, 1));
	FRandomStream Random(1);
	for (int32 i = 0; i < 200; ++i)
	{
		const double Height = Random.FRandRange(1, 12);
		Add(FVector(Random.FRandRange(-15000, 15000), Random.FRandRange(-15000, 15000), Height * 50),
			FVector(Random.FRandRange(1, 5), Random.FRandRange(1, 5), Height));
	}
	auto* Camera = World->SpawnActor<ACameraActor>();
	if (APlayerController* Player = World->GetFirstPlayerController())
	{
		Player->SetViewTarget(Camera);
	}
	return Camera;
}

void Set(const TCHAR* Name, int32 Value)
{
	if (IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name))
	{
		Variable->Set(Value, ECVF_SetByConsole);
	}
	else
	{
		UE_LOG(LogEtape0, Error, TEXT("Réglage inconnu : %s"), Name);
	}
}

void Measure(const TArray<FString>&, UWorld* World)
{
	TWeakObjectPtr<ACameraActor> Camera = BuildScene(World);
	TWeakObjectPtr<UWorld> WeakWorld = World;
	Set(TEXT("r.VSync"), 0);
	Set(TEXT("t.MaxFPS"), 0);
	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda(
		[Camera, WeakWorld, Index = -1, Begin = 0.0, Last = 0.0, Angle = 0.0, Frames = TArray<double>()](float) mutable
		{
			const double Now = FPlatformTime::Seconds();
			if (!Camera.IsValid() || !WeakWorld.IsValid())
			{
				return false;
			}
			Angle += (Now - Last) * 0.3 * (Last > 0);
			const FVector Eye(9000 * FMath::Cos(Angle), 9000 * FMath::Sin(Angle), 900);
			Camera->SetActorLocationAndRotation(Eye, (-Eye).Rotation());
			if (Index >= 0 && Now - Begin > WarmSeconds)
			{
				Frames.Add(1000 * (Now - Last));
			}
			Last = Now;
			if (Index >= 0 && Now - Begin < WarmSeconds + MeasureSeconds)
			{
				return true;
			}
			if (Frames.Num())
			{
				double Sum = 0;
				for (double Frame : Frames)
				{
					Sum += Frame;
				}
				Frames.Sort();
				UE_LOG(LogEtape0, Display, TEXT("ETAPE0_IMAGE cas=%s images=%d moyenne_ms=%.2f p99_ms=%.2f taille=%s"),
					Cases()[Index].Name, Frames.Num(), Sum / Frames.Num(), Frames[Frames.Num() * 99 / 100],
					*GEngine->GameViewport->Viewport->GetSizeXY().ToString());
				Frames.Reset();
			}
			if (++Index == Cases().Num())
			{
				UE_LOG(LogEtape0, Display, TEXT("ETAPE0_IMAGE fin"));
				return false;
			}
			const FCase& Case = Cases()[Index];
			GEngine->Exec(WeakWorld.Get(), *FString::Printf(TEXT("r.SetRes %s"), Case.Resolution));
			for (const auto& Setting : Case.Settings)
			{
				Set(Setting.Key, Setting.Value);
			}
			Begin = Now;
			return true;
		}));
}
FAutoConsoleCommandWithWorldAndArgs MeasureCommand(TEXT("Etape0.Mesure"),
	TEXT("Construit la scène et mesure l'affichage"), FConsoleCommandWithWorldAndArgsDelegate::CreateStatic(&Measure));

/** Détail du temps graphique par étape de rendu, écrit au journal par Unreal. */
void Profile(const TArray<FString>&, UWorld* World)
{
	ACameraActor* Camera = BuildScene(World);
	const FVector Eye(9000, 0, 900);
	Camera->SetActorLocationAndRotation(Eye, (-Eye).Rotation());
	Set(TEXT("r.VSync"), 0);
	Set(TEXT("t.MaxFPS"), 0);
	Set(TEXT("r.ProfileGPU.ShowUI"), 0);
	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda(
		[Weak = TWeakObjectPtr<UWorld>(World), Step = 0](float) mutable
		{
			if (Weak.IsValid() && Step++ == 0)
			{
				GEngine->Exec(Weak.Get(), TEXT("ProfileGPU"));
				return true;
			}
			UE_LOG(LogEtape0, Display, TEXT("ETAPE0_PROFIL fin"));
			return false;
		}), 5.0f);
}
FAutoConsoleCommandWithWorldAndArgs ProfileCommand(TEXT("Etape0.Profil"),
	TEXT("Détaille le temps graphique"), FConsoleCommandWithWorldAndArgsDelegate::CreateStatic(&Profile));

/** Recompile les shaders globaux pendant que Betaflight tourne, puis écrit les mesures. */
void Shaders(const TArray<FString>&, UWorld* World)
{
	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda(
		[Weak = TWeakObjectPtr<UWorld>(World)](float)
		{
			const FEtape0Api* Api = FEtape0Api::Get();
			if (!Api || !Weak.IsValid() || Api->GetStats().Steps < 3000)
			{
				return Api != nullptr;
			}
			// Seule la compilation est mesurée, pas le calme qui précède.
			const FE0Stats Before = Api->GetStats();
			const double Begin = FPlatformTime::Seconds();
			GEngine->Exec(Weak.Get(), TEXT("RecompileShaders Global"));
			const FE0Stats S = Api->GetStats();
			UE_LOG(LogEtape0, Display,
				TEXT("ETAPE0_SHADERS duree_s=%.1f state=%u priority=%u ratio=%.4f late_steps=%llu steps=%llu wake_p99_us=%.0f max_gap_ms=%.2f"),
				FPlatformTime::Seconds() - Begin, S.State, S.Priority, double(S.Replies - Before.Replies) / FMath::Max<uint64>(S.Steps - Before.Steps, 1),
				S.LateSteps - Before.LateSteps, S.Steps - Before.Steps, S.WakeP99Us, S.MaxGapMs);
			return false;
		}), 0.1f);
}
FAutoConsoleCommandWithWorldAndArgs ShadersCommand(TEXT("Etape0.Shaders"),
	TEXT("Mesure la cadence pendant une compilation de shaders"), FConsoleCommandWithWorldAndArgsDelegate::CreateStatic(&Shaders));
}
