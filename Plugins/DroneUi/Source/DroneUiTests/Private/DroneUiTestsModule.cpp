// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTestTools.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformMisc.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

#include <filesystem>

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiTests, Log, All);

/** Dans le dossier du projet, liens et « .. » suivis, même si la fin du chemin n'existe pas encore. */
static bool IsInProject(const FString& Folder)
{
	auto Real = [](const FString& Path)
	{
		std::error_code Error;
		const std::filesystem::path Out = std::filesystem::weakly_canonical(TCHAR_TO_UTF8(*FPaths::ConvertRelativePathToFull(Path)), Error);
		return Error ? FString() : FString(UTF8_TO_TCHAR(Out.c_str()));
	};
	const FString Project = Real(FPaths::ProjectDir() / TEXT("."));
	return !Folder.IsEmpty() && !Project.IsEmpty() && Real(Folder).StartsWith(Project.EndsWith(TEXT("/")) ? Project : Project + TEXT("/"), ESearchCase::CaseSensitive);
}

/**
 * Dans le projet, ou dossier vide préparé par un script, qui y pose cette marque : l'atelier refuse un
 * dossier de travail pris dans un dépôt relié à un serveur. Un dossier de joueur n'a jamais la marque.
 */
static bool IsForTests(const FString& Folder)
{
	return IsInProject(Folder) || (!Folder.IsEmpty() && FPaths::FileExists(Folder / TEXT(".essai-drone-simul")));
}

/** `-DroneProfil=` passe devant XDG_DATA_HOME. Absent ou vide, il ne mène nulle part. */
static bool IsProfileSafe(const TCHAR* Line)
{
	FString Profile;
	return !FParse::Value(Line, TEXT("DroneProfil="), Profile) || Profile.IsEmpty() || IsForTests(Profile);
}

bool DroneUiIsIsolated(const TCHAR* Line)
{
	return IsProfileSafe(Line) && IsForTests(FPlatformMisc::GetEnvironmentVariable(TEXT("XDG_CONFIG_HOME"))) && IsForTests(FPlatformMisc::GetEnvironmentVariable(TEXT("XDG_DATA_HOME")));
}

/** Les essais du vrai jeu changent des réglages et volent : jamais ceux du joueur, même lancés sans script. */
class FDroneUiTestsModule : public IModuleInterface
{
	/** Avant l'ouverture des menus, qui lisent les réglages une fois pour toutes. */
	virtual void StartupModule() override
	{
		const TCHAR* Line = FCommandLine::Get();
		if (!FString(Line).Contains(TEXT("DroneUiJeu")))
		{
			return;
		}
		if (!IsProfileSafe(Line))
		{
			// Avant que le jeu n'ouvre ce dossier : il y ferait déjà le ménage des extensions.
			UE_LOG(LogDroneUiTests, Error, TEXT("DRONEUI_ISOLEMENT refusé : -DroneProfil= n'est pas un dossier d'essai"));
			GLog->Flush();
			FPlatformMisc::RequestExitWithStatus(true, 1);
			return;
		}
		if (DroneUiIsIsolated(Line))
		{
			return;
		}
		const FString Own = FPaths::ConvertRelativePathToFull(FPaths::ProjectSavedDir() / TEXT("DroneUiJeu"));
		IFileManager::Get().DeleteDirectory(*Own, false, true);
		for (const auto& [Name, Folder] : { TPair<const TCHAR*, const TCHAR*>(TEXT("XDG_CONFIG_HOME"), TEXT("reglages")), { TEXT("XDG_DATA_HOME"), TEXT("donnees") } })
		{
			// Un script peut n'avoir donné que l'un des deux.
			if (!IsForTests(FPlatformMisc::GetEnvironmentVariable(Name)))
			{
				FPlatformMisc::SetEnvironmentVar(Name, *(Own / Folder));
			}
		}
	}
};

IMPLEMENT_MODULE(FDroneUiTestsModule, DroneUiTests);
