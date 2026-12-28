// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRenderTest.h"

#include "DroneSimConvert.h"
#include "DroneSimLibrary.h"
#include "DroneTestOptions.h"
#include "GameFramework/Actor.h"
#include "HAL/PlatformTime.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "RHI.h"
#include "UnrealClient.h"

static FString Summary(TArray<double>& Values)
{
	if (Values.IsEmpty())
	{
		return TEXT("absent");
	}
	Values.Sort();
	auto At = [&Values](double Share) { return Values[FMath::Min(int32(Share * Values.Num()), Values.Num() - 1)]; };
	return FString::Printf(TEXT("%.2f/%.2f/%.2f"), At(0.5), At(0.99), Values.Last());
}

bool FDroneRenderTest::Tick(AActor& Eye, const FBox& Scenery, const TArray<FVector>& Route)
{
	constexpr double Warm = 10, Length = 60;
	const double Now = FPlatformTime::Seconds();
	if (Start == 0)
	{
		Start = Last = Now;
	}
	const double Elapsed = Now - Start;
	if (Elapsed > Warm)
	{
		Frames.Add(1000 * (Now - Last));
		Gpu.Add(FPlatformTime::ToMilliseconds(RHIGetGPUFrameCycles()));
	}
	Last = Now;
	// Le même trajet, en accéléré, sert à préparer les images et les matériaux.
	const double Share = Elapsed < Warm ? Elapsed / Warm : FMath::Min((Elapsed - Warm) / Length, 1.0);
	const FVector Middle = Scenery.GetCenter(), Half = Scenery.GetExtent();
	constexpr double Around = 0.65;
	if (Route.Num() > 1)
	{
		// Quatre tours du parcours, en regardant autour de soi.
		const double Turns = 4 * Share, Along = FMath::Frac(Turns) * Route.Num();
		const int32 k = FMath::Min(int32(Along), Route.Num() - 1);
		const FVector From = Route[k] + FVector(0, 0, k ? 0 : 1), To = Route[(k + 1) % Route.Num()] + FVector(0, 0, k + 1 < Route.Num() ? 0 : 1);
		const FVector At = FMath::Lerp(From, To, Along - k);
		Eye.SetActorLocationAndRotation(DroneSim::ToUnreal({ At.X, At.Y, At.Z }), FRotator(0, 360 * Turns, 0));
	}
	else if (Share < Around)
	{
		// Un tour du décor, de près, en montant.
		const double Turn = UE_DOUBLE_TWO_PI * Share / Around;
		const FVector At(Middle.X - (Half.X + 1000) * FMath::Cos(Turn), Middle.Y - (Half.Y + 1000) * FMath::Sin(Turn), Scenery.Min.Z + 300 + 2 * Half.Z * Share / Around);
		Eye.SetActorLocationAndRotation(At, (Middle - At).Rotation());
	}
	else
	{
		// Puis une traversée, à hauteur d'homme.
		const double Along = 2 * (Share - Around) / (1 - Around) - 1;
		Eye.SetActorLocationAndRotation(FVector(Middle.X + Half.X * Along, Middle.Y + 100, Scenery.Min.Z + 170), FRotator::ZeroRotator);
	}
	FString Capture;
	const double Moments[] = { 0.08, 0.76 };
	for (int32 i = 0; i < 2; ++i)
	{
		if (!bCaptured[i] && Elapsed < Warm && Share > Moments[i] && DRONE_TEST_VALUE("DroneCapture=", Capture))
		{
			bCaptured[i] = true;
			FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), i ? TEXT("-dedans.png") : TEXT("-dehors.png")), false, false);
		}
	}
	if (Elapsed < Warm + Length)
	{
		return false;
	}
	const int32 Count = Frames.Num();
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_RENDU images=%d image_ms=%s gpu_ms=%s (médiane/p99/max)"), Count, *Summary(Frames), *Summary(Gpu));
	return true;
}
