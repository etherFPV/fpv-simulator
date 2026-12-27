// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Etape0Api.h"

#include "Containers/Ticker.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

DEFINE_LOG_CATEGORY(LogEtape0);

static FEtape0Api GApi;

const FEtape0Api* FEtape0Api::Get()
{
	return GApi.Handle ? &GApi : nullptr;
}

bool FEtape0Api::Load(const FString& Path)
{
	Handle = Path.IsEmpty() ? nullptr : FPlatformProcess::GetDllHandle(*Path);
	if (!Handle)
	{
		return false;
	}
	auto Find = [this](auto& Function, const TCHAR* Name)
	{
		Function = reinterpret_cast<std::decay_t<decltype(Function)>>(FPlatformProcess::GetDllExport(Handle, Name));
		return Function != nullptr;
	};
	const bool bComplete = Find(Version, TEXT("e0_version")) && Find(Start, TEXT("e0_start"))
		&& Find(Stats, TEXT("e0_stats")) && Find(LastError, TEXT("e0_last_error")) && Find(Stop, TEXT("e0_stop"));
	if (!bComplete || Version() != 1)
	{
		Unload();
		return false;
	}
	return true;
}

void FEtape0Api::Unload()
{
	if (Handle)
	{
		if (Stop)
		{
			Stop();
		}
		FPlatformProcess::FreeDllHandle(Handle);
	}
	*this = FEtape0Api();
}

bool FEtape0Api::StartFromEnvironment() const
{
	auto Env = [](const TCHAR* Name) { return FPlatformMisc::GetEnvironmentVariable(Name); };
	return Start(TCHAR_TO_UTF8(*Env(TEXT("ETAPE0_ELF"))), TCHAR_TO_UTF8(*Env(TEXT("ETAPE0_CONFIG"))),
		TCHAR_TO_UTF8(*Env(TEXT("ETAPE0_TRAVAIL")))) == 0;
}

FE0Stats FEtape0Api::GetStats() const
{
	FE0Stats Result;
	Stats(&Result);
	return Result;
}

FString FEtape0Api::GetError() const
{
	char Buffer[512] = {};
	LastError(Buffer, sizeof(Buffer));
	return UTF8_TO_TCHAR(Buffer);
}

/** Nombre de Betaflight de l'essai encore en marche, reconnus par leur exécutable. */
static int32 CountBetaflight()
{
	const FString Elf = FPaths::ConvertRelativePathToFull(FPlatformMisc::GetEnvironmentVariable(TEXT("ETAPE0_ELF")));
	int32 Count = 0;
	FPlatformProcess::FProcEnumerator Processes;
	while (Processes.MoveNext())
	{
		Count += Processes.GetCurrent().GetFullPath() == Elf;
	}
	return Count;
}

/** Alterne lancement, marche et arrêt, sans bloquer l'affichage. */
static void RunCycles(const TArray<FString>& Args)
{
	const FEtape0Api* Api = FEtape0Api::Get();
	if (!Api)
	{
		UE_LOG(LogEtape0, Error, TEXT("Etape0 : bibliothèque non chargée"));
		return;
	}
	Api->Stop();
	const int32 Total = Args.Num() ? FCString::Atoi(*Args[0]) : 20;
	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda(
		[Total, Done = 0, Failures = 0, bStarted = false](float) mutable
		{
			const FEtape0Api* Api = FEtape0Api::Get();
			if (!Api)
			{
				return false;
			}
			if (Done == Total)
			{
				UE_LOG(LogEtape0, Display, TEXT("ETAPE0_CYCLES cycles=%d echecs=%d restants=%d"), Done, Failures, CountBetaflight());
				return false;
			}
			const FE0Stats S = Api->GetStats();
			if (!bStarted)
			{
				bStarted = Api->StartFromEnvironment();
				Failures += !bStarted;
				Done += !bStarted;
			}
			else if (S.State == 3 || S.Steps > 500)
			{
				Failures += S.State == 3;
				Api->Stop();
				bStarted = false;
				++Done;
			}
			return true;
		}), 0.05f);
}

class FEtape0PontModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
		const FString Path = FPlatformMisc::GetEnvironmentVariable(TEXT("ETAPE0_LIB"));
		if (!GApi.Load(Path))
		{
			UE_LOG(LogEtape0, Error, TEXT("Bibliothèque Rust introuvable ou incomplète : '%s' (variable ETAPE0_LIB)"), *Path);
		}
		IConsoleManager& Console = IConsoleManager::Get();
		Commands.Add(Console.RegisterConsoleCommand(TEXT("Etape0.Version"), TEXT("Version de la bibliothèque Rust"),
			FConsoleCommandDelegate::CreateLambda([]()
			{
				if (const FEtape0Api* Api = FEtape0Api::Get())
				{
					UE_LOG(LogEtape0, Display, TEXT("Etape0 version=%u"), Api->Version());
				}
				else
				{
					UE_LOG(LogEtape0, Error, TEXT("Etape0 : bibliothèque non chargée"));
				}
			})));
		Commands.Add(Console.RegisterConsoleCommand(TEXT("Etape0.Cycles"), TEXT("Lance et arrête Betaflight N fois"),
			FConsoleCommandWithArgsDelegate::CreateStatic(&RunCycles)));
	}

	virtual void ShutdownModule() override
	{
		for (IConsoleObject* Command : Commands)
		{
			IConsoleManager::Get().UnregisterConsoleObject(Command);
		}
		GApi.Unload();
	}

private:
	TArray<IConsoleObject*> Commands;
};

IMPLEMENT_MODULE(FEtape0PontModule, Etape0Pont)
