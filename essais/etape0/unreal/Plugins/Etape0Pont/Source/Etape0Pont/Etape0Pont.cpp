// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Modules/ModuleManager.h"

DEFINE_LOG_CATEGORY_STATIC(LogEtape0, Log, All);

class FEtape0PontModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
		const FString Path = FPlatformMisc::GetEnvironmentVariable(TEXT("ETAPE0_LIB"));
		Handle = Path.IsEmpty() ? nullptr : FPlatformProcess::GetDllHandle(*Path);
		if (!Handle)
		{
			UE_LOG(LogEtape0, Error, TEXT("Bibliothèque Rust introuvable : '%s' (variable ETAPE0_LIB)"), *Path);
		}
		else
		{
			Version = reinterpret_cast<uint32 (*)()>(FPlatformProcess::GetDllExport(Handle, TEXT("e0_version")));
		}
		Command = IConsoleManager::Get().RegisterConsoleCommand(
			TEXT("Etape0.Version"), TEXT("Affiche la version de la bibliothèque Rust"),
			FConsoleCommandDelegate::CreateLambda([this]()
			{
				if (Version)
				{
					UE_LOG(LogEtape0, Display, TEXT("Etape0 version=%u"), Version());
				}
				else
				{
					UE_LOG(LogEtape0, Error, TEXT("Etape0 : bibliothèque non chargée"));
				}
			}));
	}

	virtual void ShutdownModule() override
	{
		if (Command)
		{
			IConsoleManager::Get().UnregisterConsoleObject(Command);
		}
		Version = nullptr;
		if (Handle)
		{
			FPlatformProcess::FreeDllHandle(Handle);
			Handle = nullptr;
		}
	}

private:
	void* Handle = nullptr;
	uint32 (*Version)() = nullptr;
	IConsoleObject* Command = nullptr;
};

IMPLEMENT_MODULE(FEtape0PontModule, Etape0Pont)
