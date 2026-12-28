// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimFlight.h"
#include "DroneSimLibrary.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Misc/Guid.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

DEFINE_LOG_CATEGORY(LogDroneSim);

static const DsApi* GApi = nullptr;
static FString GLoadError;

const DsApi* DroneSim::Api()
{
	return GApi;
}

const FString& DroneSim::LoadError()
{
	return GLoadError;
}

FString DroneSim::GameFile(EGameFile File)
{
#if WITH_EDITOR
	const TCHAR* const Paths[] = { TEXT("rust/target/release/libdrone_cabi.so"), TEXT("external/betaflight/obj/main/betaflight_SITL.elf"), TEXT("extensions/etherfpv.base"), TEXT("rust/target/release/drone-pilot"), TEXT("rust/target/release/drone-headless") };
#else
	const TCHAR* const Paths[] = { TEXT("Simulateur/libdrone_cabi.so"), TEXT("Betaflight/betaflight_SITL.elf"), TEXT("extensions/etherfpv.base"), TEXT("Simulateur/drone-pilot"), TEXT("Simulateur/drone-headless") };
#endif
	return FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / Paths[int32(File)]);
}

bool DroneSim::SaveFile(const FString& File, const FString& Text)
{
	const FTCHARToUTF8 Bytes(*Text);
	char Error[256] = "";
	if (GApi && GApi->save_file(TCHAR_TO_UTF8(*FPaths::ConvertRelativePathToFull(File)), reinterpret_cast<const uint8*>(Bytes.Get()), Bytes.Length(), Error, sizeof Error) == DS_OK)
	{
		return true;
	}
	UE_LOG(LogDroneSim, Warning, TEXT("DRONESIM_FICHIER %s"), GApi ? UTF8_TO_TCHAR(Error) : *GLoadError);
	return false;
}

class FDroneSimModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
#if WITH_EDITOR
		FString Source = FPlatformMisc::GetEnvironmentVariable(TEXT("DRONE_SIM_LIB"));
		if (Source.IsEmpty())
		{
			Source = DroneSim::GameFile(DroneSim::EGameFile::Library);
		}
		// Copie à nom unique : une bibliothèque recompilée pendant que l'éditeur est ouvert
		// n'abîme pas celle qui est chargée, et la suivante n'est pas confondue avec elle.
		const FString Folder = FPaths::ConvertRelativePathToFull(FPaths::ProjectSavedDir() / TEXT("DroneSim"));
		Copy = Folder / FString::Printf(TEXT("libdrone_cabi-%s.so"), *FGuid::NewGuid().ToString());
		if (IFileManager::Get().Copy(*Copy, *Source) != COPY_OK)
		{
			Fail(FString::Printf(TEXT("Simulateur absent : %s. Lancer scripts/unreal.sh compiler"), *Source));
			return;
		}
		Handle = FPlatformProcess::GetDllHandle(*Copy);
		// Linux garde la bibliothèque chargée sans son fichier, et Unreal ne décharge pas toujours
		// les plugins en quittant. Sous Windows, l'effacement attend ShutdownModule.
		IFileManager::Get().Delete(*Copy, false, true, true);
		const TCHAR* const Advice = TEXT("Lancer scripts/unreal.sh compiler");
#else
		const FString Source = DroneSim::GameFile(DroneSim::EGameFile::Library);
		if (!FPaths::FileExists(Source))
		{
			Fail(FString::Printf(TEXT("Le simulateur manque dans le dossier du jeu : %s. Réinstalle le jeu."), *FPaths::GetCleanFilename(Source)));
			return;
		}
		Handle = FPlatformProcess::GetDllHandle(*Source);
		const TCHAR* const Advice = TEXT("Réinstalle le jeu.");
#endif
		if (!Handle)
		{
			Fail(FString::Printf(TEXT("Le simulateur ne s'ouvre pas : %s est abîmé, ou ne convient pas à ce système. %s"), *FPaths::GetCleanFilename(Source), Advice));
			return;
		}
		auto Get = reinterpret_cast<const DsApi* (*)(uint32)>(FPlatformProcess::GetDllExport(Handle, TEXT("ds_get_api")));
		GApi = Get ? Get(DS_API_VERSION) : nullptr;
		if (!GApi || GApi->size != sizeof(DsApi))
		{
			GApi = nullptr;
			Fail(FString::Printf(TEXT("Le simulateur et le plugin n'ont pas la même version. %s"), Advice));
		}
	}

	virtual void ShutdownModule() override
	{
		GApi = nullptr;
		if (Handle)
		{
			FPlatformProcess::FreeDllHandle(Handle);
		}
#if WITH_EDITOR
		IFileManager::Get().Delete(*Copy, false, true, true);
#endif
	}

private:
	void Fail(const FString& Why)
	{
		GLoadError = Why;
		UE_LOG(LogDroneSim, Error, TEXT("%s"), *Why);
	}

	void* Handle = nullptr;
#if WITH_EDITOR
	FString Copy;
#endif
};

IMPLEMENT_MODULE(FDroneSimModule, DroneSim)
