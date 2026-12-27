// Copyright 2026 etherFPV contributors. Apache-2.0.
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

class FDroneSimModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
		FString Source = FPlatformMisc::GetEnvironmentVariable(TEXT("DRONE_SIM_LIB"));
		if (Source.IsEmpty())
		{
			Source = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("rust/target/release/libdrone_cabi.so"));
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
		auto Get = Handle ? reinterpret_cast<const DsApi* (*)(uint32)>(FPlatformProcess::GetDllExport(Handle, TEXT("ds_get_api"))) : nullptr;
		GApi = Get ? Get(DS_API_VERSION) : nullptr;
		if (!GApi || GApi->size != sizeof(DsApi))
		{
			GApi = nullptr;
			Fail(TEXT("Le simulateur et le plugin n'ont pas la même version. Lancer scripts/unreal.sh compiler"));
		}
	}

	virtual void ShutdownModule() override
	{
		GApi = nullptr;
		if (Handle)
		{
			FPlatformProcess::FreeDllHandle(Handle);
		}
		IFileManager::Get().Delete(*Copy, false, true, true);
	}

private:
	void Fail(const FString& Why)
	{
		GLoadError = Why;
		UE_LOG(LogDroneSim, Error, TEXT("%s"), *Why);
	}

	void* Handle = nullptr;
	FString Copy;
};

IMPLEMENT_MODULE(FDroneSimModule, DroneSim)
