// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiDisplay.h"

#include "Engine/Engine.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Misc/App.h"
#include "Scalability.h"
#include "UnrealEngine.h"

FDroneUiWindow DroneUiDisplay::Window()
{
	return { GSystemResolution.WindowMode != EWindowMode::Windowed, FIntPoint(GSystemResolution.ResX, GSystemResolution.ResY) };
}

TArray<FIntPoint> DroneUiDisplay::Sizes(bool bFullscreen)
{
	TArray<FIntPoint> Out;
	if (bFullscreen)
	{
		UKismetSystemLibrary::GetSupportedFullscreenResolutions(Out);
	}
	else
	{
		UKismetSystemLibrary::GetConvenientWindowedResolutions(Out);
	}
	Out.Sort([](const FIntPoint& A, const FIntPoint& B) { return A.X != B.X ? A.X < B.X : A.Y < B.Y; });
	return Out;
}

void DroneUiDisplay::SetWindow(const FDroneUiWindow& Wanted)
{
	FSystemResolution::RequestResolutionChange(Wanted.Size.X, Wanted.Size.Y, Wanted.bFullscreen ? EWindowMode::Fullscreen : EWindowMode::Windowed);
}

void DroneUiDisplay::Apply(const FDroneUiOptions& Options)
{
	const Scalability::FQualityLevels Now = Scalability::GetQualityLevels();
	Scalability::FQualityLevels Wanted = Now;
	Wanted.SetFromSingleQualityLevel(Options[EDroneUiOption::Quality]);
	// 0 : l'échelle automatique d'Unreal.
	Wanted.ResolutionQuality = (float)Options[EDroneUiOption::Scale];
	if (Wanted != Now)
	{
		Scalability::SetQualityLevels(Wanted);
	}
	// VSync reste éteint : son délai n'a pas pu être mesuré en entier.
	if (GEngine)
	{
		GEngine->SetMaxFPS((float)Options[EDroneUiOption::Fps]);
	}
	FApp::SetUnfocusedVolumeMultiplier(Options[EDroneUiOption::Away] ? 1.f : 0.f);
}
