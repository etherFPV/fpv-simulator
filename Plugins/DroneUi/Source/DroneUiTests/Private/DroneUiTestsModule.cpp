// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTestTools.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformMisc.h"
#include "Misc/CommandLine.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

bool DroneUiIsIsolated()
{
	const FString Project = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
	auto Inside = [&](const TCHAR* Name) { return FPaths::ConvertRelativePathToFull(FPlatformMisc::GetEnvironmentVariable(Name)).StartsWith(Project, ESearchCase::CaseSensitive); };
	return Inside(TEXT("XDG_CONFIG_HOME")) && Inside(TEXT("XDG_DATA_HOME"));
}

/** Les essais du vrai jeu changent des réglages et volent : jamais ceux du joueur, même lancés sans script. */
class FDroneUiTestsModule : public IModuleInterface
{
	/** Avant l'ouverture des menus, qui lisent les réglages une fois pour toutes. */
	virtual void StartupModule() override
	{
		if (!FString(FCommandLine::Get()).Contains(TEXT("DroneUiJeu")) || DroneUiIsIsolated())
		{
			return;
		}
		const FString Own = FPaths::ConvertRelativePathToFull(FPaths::ProjectSavedDir() / TEXT("DroneUiJeu"));
		const FString Project = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
		IFileManager::Get().DeleteDirectory(*Own, false, true);
		for (const auto& [Name, Folder] : { TPair<const TCHAR*, const TCHAR*>(TEXT("XDG_CONFIG_HOME"), TEXT("reglages")), { TEXT("XDG_DATA_HOME"), TEXT("donnees") } })
		{
			// Un script peut n'avoir donné que l'un des deux.
			if (!FPaths::ConvertRelativePathToFull(FPlatformMisc::GetEnvironmentVariable(Name)).StartsWith(Project, ESearchCase::CaseSensitive))
			{
				FPlatformMisc::SetEnvironmentVar(Name, *(Own / Folder));
			}
		}
	}
};

IMPLEMENT_MODULE(FDroneUiTestsModule, DroneUiTests);
