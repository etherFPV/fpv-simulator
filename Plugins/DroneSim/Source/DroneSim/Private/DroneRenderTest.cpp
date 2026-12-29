// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneRenderTest.h"

#include "Camera/CameraComponent.h"
#include "DroneGhost.h"
#include "DroneRivals.h"
#include "DroneSimConvert.h"
#include "Engine/World.h"
#include "DroneSimLibrary.h"
#include "DroneTestOptions.h"
#include "GameFramework/Actor.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformTime.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "RHI.h"
#include "RenderTimer.h"
#include "UObject/UObjectGlobals.h"
#include "UnrealClient.h"

#if PLATFORM_LINUX
#include <fcntl.h>
#include <unistd.h>
#endif

FDroneRenderTest::FDroneRenderTest()
{
	GarbageBefore = FCoreUObjectDelegates::GetPreGarbageCollectDelegate().AddLambda([this] { GarbageStart = FPlatformTime::Seconds(); });
	GarbageAfter = FCoreUObjectDelegates::GetPostGarbageCollect().AddLambda([this] { GarbageMs += 1000 * (FPlatformTime::Seconds() - GarbageStart); });
}

FDroneRenderTest::~FDroneRenderTest()
{
	FCoreUObjectDelegates::GetPreGarbageCollectDelegate().Remove(GarbageBefore);
	FCoreUObjectDelegates::GetPostGarbageCollect().Remove(GarbageAfter);
#if PLATFORM_LINUX
	for (const FThread& One : Threads)
	{
		close(One.File);
	}
#endif
}

void FDroneRenderTest::ReadQueues(double (&Out)[3])
{
	Out[0] = Out[1] = Out[2] = 0;
#if PLATFORM_LINUX
	auto Read = [](int File, char (&Text)[64])
	{
		const ssize_t Size = pread(File, Text, sizeof(Text) - 1, 0);
		Text[FMath::Max<ssize_t>(Size, 0)] = 0;
		return Size > 0;
	};
	if (Threads.IsEmpty())
	{
		// Le dossier porte le numéro du fil ; le premier, celui du programme, est le fil du jeu.
		IFileManager::Get().IterateDirectory(TEXT("/proc/self/task"), [&](const TCHAR* Path, bool)
			{
				char Name[64] = {};
				if (const int File = open(TCHAR_TO_UTF8(*(FString(Path) / TEXT("comm"))), O_RDONLY); File >= 0)
				{
					Read(File, Name);
					close(File);
				}
				if (const int File = open(TCHAR_TO_UTF8(*(FString(Path) / TEXT("schedstat"))), O_RDONLY); File >= 0)
				{
					const bool bShows = FCStringAnsi::Strstr(Name, "Render") || FCStringAnsi::Strstr(Name, "RHI");
					Threads.Add({ File, FCString::Atoi(*FPaths::GetCleanFilename(Path)) == getpid() ? 0 : bShows ? 1 : 2, 0 });
				}
				return true;
			});
	}
	for (FThread& One : Threads)
	{
		char Text[64];
		unsigned long long Ran = 0, Waited = 0;
		if (Read(One.File, Text) && sscanf(Text, "%llu %llu", &Ran, &Waited) == 2)
		{
			Out[One.Kind] += One.Waited ? 1e-6 * (Waited - One.Waited) : 0;
			One.Waited = Waited;
		}
	}
#endif
}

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

void FDroneRenderTest::ShowGhosts(AActor& Eye, const UCameraComponent& Camera)
{
	FString Theme;
	if (!DRONE_TEST_VALUE("DroneFantomes=", Theme))
	{
		return;
	}
	// Mêmes couleurs que « ligne choisie » dans DroneUiStyle.
	const FColor Color = Theme == TEXT("jour") ? FColor(0xb8, 0x00, 0x6e) : FColor(0xff, 0x4f, 0xb0);
	const double Metres[] = { 5, 20, 60 };
	const bool bRace = Theme == TEXT("adversaires");
	DsRace Race = {};
	Race.seat_count = 4;
	const double Before = FPlatformTime::Seconds();
	for (int32 i = 0; i < 3; ++i)
	{
		if (!bRace && Ghosts.Num() <= i)
		{
			Ghosts.Add(Eye.GetWorld()->SpawnActor<ADroneGhost>());
		}
		// Côte à côte et un peu haut, penchés comme en vol.
		const FRotator Way(2, Eye.GetActorRotation().Yaw + 14 * (i - 1), 0);
		DsGameState Game = {};
		Game.has_ghost = 1;
		DroneSim::ToMetres(Camera.GetComponentLocation() + 100 * Metres[i] * Way.Vector(), Game.ghost_position_m);
		DroneSim::ToWxyz(FRotator(-25, Way.Yaw + 30, 10).Quaternion(), Game.ghost_attitude_wxyz);
		if (bRace)
		{
			DsRaceSeat& Seat = Race.seats[i + 1];
			Seat.shown = 1;
			FMemory::Memcpy(Seat.position_m, Game.ghost_position_m, sizeof(Seat.position_m));
			FMemory::Memcpy(Seat.attitude_wxyz, Game.ghost_attitude_wxyz, sizeof(Seat.attitude_wxyz));
			continue;
		}
		// Taille d'un 5 pouces [supposé] : aucun drone n'est choisi ici.
		Ghosts[i]->Follow(Game, 35, Color, Camera.GetComponentLocation(), DroneSim::CmPerPixel(Camera));
	}
	if (bRace)
	{
		if (!Rivals.IsValid())
		{
			Rivals = Eye.GetWorld()->SpawnActor<ADroneRivals>();
		}
		Rivals->Follow(Race, 35, Camera.GetComponentLocation(), DroneSim::CmPerPixel(Camera));
	}
	GhostTimes.Add(1e6 * (FPlatformTime::Seconds() - Before));
}

bool FDroneRenderTest::TakeViews(AActor& Eye, const FString& Views)
{
	constexpr int32 Early[] = { 2, 5, 15, 60 }, Settled = 240, Length = 250;
	TArray<FString> All;
	Views.ParseIntoArray(All, TEXT("/"));
	const int32 k = Image / Length, At = Image % Length;
	++Image;
	FString Capture;
	if (!All.IsValidIndex(k) || !DRONE_TEST_VALUE("DroneCapture=", Capture))
	{
		return true;
	}
	TArray<FString> N;
	All[k].ParseIntoArray(N, TEXT("_"));
	if (N.Num() != 5)
	{
		UE_LOG(LogDroneSim, Error, TEXT("DRONESIM_VUE %s : x_y_z_cap_tangage attendu"), *All[k]);
		return true;
	}
	const FRotator Way(FCString::Atod(*N[4]), -FCString::Atod(*N[3]), 0);
	Eye.SetActorLocationAndRotation(DroneSim::ToUnreal({ FCString::Atod(*N[0]), FCString::Atod(*N[1]), FCString::Atod(*N[2]) }), Way);
	const bool bEarly = k == 0 && MakeArrayView(Early).Contains(At);
	if (bEarly || At == Settled)
	{
		const FString Name = bEarly ? FString::Printf(TEXT("-image%d.png"), At) : FString::Printf(TEXT("-vue%d.png"), k);
		FScreenshotRequest::RequestScreenshot(Capture.Replace(TEXT(".png"), *Name), false, false);
	}
	return false;
}

bool FDroneRenderTest::Tick(AActor& Eye, const UCameraComponent& Camera, const FBox& Scenery, const TArray<FVector>& Route)
{
	FString Views;
	if (DRONE_TEST_VALUE("DroneVues=", Views))
	{
		return TakeViews(Eye, Views);
	}
	constexpr double Warm = 10, Length = 60;
	const double Now = FPlatformTime::Seconds();
	if (Start == 0)
	{
		Start = Last = Now;
	}
	const double Elapsed = Now - Start;
	double Queue[3] = {};
	if (Elapsed > Warm)
	{
		ReadQueues(Queue);
		Frames.Add(1000 * (Now - Last));
		Gpu.Add(FPlatformTime::ToMilliseconds(RHIGetGPUFrameCycles()));
		if (Frames.Last() > 20)
		{
			auto Ms = [](uint32 Cycles) { return double(FPlatformTime::ToMilliseconds(Cycles)); };
			Long.Add({ Elapsed, Frames.Last(), Ms(GGameThreadTime), Ms(GGameThreadWaitTime), Ms(GRenderThreadTime), Ms(GRHIThreadTime), Ms(GSwapBufferTime), GarbageMs, { Queue[0], Queue[1], Queue[2] } });
		}
	}
	GarbageMs = 0;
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
	ShowGhosts(Eye, Camera);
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
	UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_RENDU images=%d image_ms=%s gpu_ms=%s (médiane/p99/max) longues=%d"), Count, *Summary(Frames), *Summary(Gpu), Long.Num());
	for (const FLong& One : MakeArrayView(Long).Left(40))
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_IMAGE_LONGUE t=%.2f ms=%.1f jeu=%.1f attente=%.1f rendu=%.1f rhi=%.1f echange=%.1f ramassage=%.1f coeur_jeu=%.1f coeur_rendu=%.1f coeur_autres=%.1f"), One.At, One.Ms, One.Game, One.GameWait, One.Render, One.Rhi, One.Swap, One.Garbage, One.Queue[0], One.Queue[1], One.Queue[2]);
	}
	if (!GhostTimes.IsEmpty())
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_RENDU_FANTOMES trois_us=%s (médiane/p99/max)"), *Summary(GhostTimes));
	}
	return true;
}
