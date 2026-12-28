// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiPrefs.h"

#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

/** Le seul TOML que ce fichier contient : `clé = "texte"`, sans échappement. */
static bool Unquote(const FString& Raw, FString& Out)
{
	if (Raw.Len() < 2 || !Raw.StartsWith(TEXT("\"")) || !Raw.EndsWith(TEXT("\"")))
	{
		return false;
	}
	Out = Raw.Mid(1, Raw.Len() - 2);
	for (const TCHAR C : Out)
	{
		if (C == TEXT('"') || C == TEXT('\\') || FChar::IsControl(C))
		{
			return false;
		}
	}
	return Out.Len() <= 200;
}

bool FDroneUiPrefs::Read(const FString& Text)
{
	TArray<FString> Lines;
	Text.ParseIntoArrayLines(Lines);
	for (const FString& Line : Lines)
	{
		const FString Trimmed = Line.TrimStartAndEnd();
		if (Trimmed.IsEmpty() || Trimmed.StartsWith(TEXT("#")))
		{
			continue;
		}
		FString Key, Raw, Value;
		if (!Trimmed.Split(TEXT("="), &Key, &Raw) || !Unquote(Raw.TrimStart(), Value))
		{
			return false;
		}
		Key.TrimEndInline();
		if (Key == TEXT("language"))
		{
			if (Value != TEXT("fr") && Value != TEXT("en"))
			{
				return false;
			}
			Language = Value;
		}
		else if (Key == TEXT("theme"))
		{
			if (Value != TEXT("night") && Value != TEXT("day"))
			{
				return false;
			}
			bNight = Value == TEXT("night");
		}
		else if (Key == TEXT("ghost"))
		{
			if (Value != TEXT("on") && Value != TEXT("off"))
			{
				return false;
			}
			bGhost = Value == TEXT("on");
		}
		else if (Key == TEXT("style"))
		{
			// Un style que ce jeu ne connaît pas : réaliste, sans erreur.
			bManga = Value == TEXT("manga");
		}
		else if (FString Map; Key.StartsWith(TEXT("look.")) && Unquote(Key.Mid(5), Map))
		{
			Looks.Add(Map, Value);
		}
		else if (Key == TEXT("mode"))
		{
			if (Value != TEXT("time_trial") && Value != TEXT("free"))
			{
				return false;
			}
			Choice.Mode = Value == TEXT("free") ? EDroneUiMode::Free : EDroneUiMode::TimeTrial;
		}
		else if (Key == TEXT("damage"))
		{
			if (Value != TEXT("off") && Value != TEXT("simplified") && Value != TEXT("realistic"))
			{
				return false;
			}
			bDamageChosen = true;
			Choice.Damage = Value == TEXT("off") ? EDroneUiDamage::Off : Value == TEXT("simplified") ? EDroneUiDamage::Simplified : EDroneUiDamage::Realistic;
		}
		else if (Key == TEXT("map"))
		{
			Choice.Map = Value;
		}
		else if (Key == TEXT("drone"))
		{
			Choice.Drone = Value;
		}
		else if (Key == TEXT("weather"))
		{
			Choice.Weather = Value;
		}
		else if (!ReadMore(Key, Value))
		{
			return false;
		}
	}
	return true;
}

FString FDroneUiPrefs::Write() const
{
	FString Out = TEXT("# Réglages des menus, écrits par le jeu.\n");
	auto Add = [&](const TCHAR* Key, const FString& Value)
	{
		const FString Quoted = TEXT("\"") + Value + TEXT("\"");
		FString Back;
		if (!Value.IsEmpty() && Unquote(Quoted, Back))
		{
			Out += FString::Printf(TEXT("%s = %s\n"), Key, *Quoted);
		}
	};
	Add(TEXT("language"), Language);
	Add(TEXT("theme"), bNight ? TEXT("night") : TEXT("day"));
	Add(TEXT("ghost"), bGhost ? TEXT("on") : TEXT("off"));
	Add(TEXT("map"), Choice.Map);
	Add(TEXT("drone"), Choice.Drone);
	Add(TEXT("weather"), Choice.Weather);
	Add(TEXT("mode"), Choice.Mode == EDroneUiMode::Free ? TEXT("free") : TEXT("time_trial"));
	Add(TEXT("style"), bManga ? TEXT("manga") : TEXT("realistic"));
	TMap<FString, FString> Sorted = Looks;
	Sorted.KeySort(TLess<FString>());
	for (const auto& [Map, Look] : Sorted)
	{
		const FString Quoted = TEXT("\"") + Map + TEXT("\"");
		if (FString Back; !Map.Contains(TEXT("=")) && Unquote(Quoted, Back))
		{
			Add(*(TEXT("look.") + Quoted), Look);
		}
	}
	if (bDamageChosen)
	{
		Add(TEXT("damage"), Choice.Damage == EDroneUiDamage::Off ? TEXT("off") : Choice.Damage == EDroneUiDamage::Simplified ? TEXT("simplified") : TEXT("realistic"));
	}
	for (const auto& [Key, Value] : WriteMore())
	{
		Add(*Key, Value);
	}
	return Out;
}

FDroneUiPrefs::EFile FDroneUiPrefs::Load(const FString& File)
{
	*this = {};
	IFileManager& Files = IFileManager::Get();
	if (!Files.FileExists(*File))
	{
		return EFile::Good;
	}
	FString Text;
	if (Files.FileSize(*File) <= 65536 && FFileHelper::LoadFileToString(Text, *File) && Read(Text))
	{
		return EFile::Good;
	}
	*this = {};
	for (int32 i = 1; i < 1000; ++i)
	{
		const FString Aside = FString::Printf(TEXT("%s.abime-%d"), *File, i);
		if (!Files.FileExists(*Aside))
		{
			return Files.Move(*Aside, *File, false) ? EFile::SetAside : EFile::Locked;
		}
	}
	return EFile::Locked;
}

bool FDroneUiPrefs::Save(const FString& File) const
{
	const FString Part = File + TEXT(".part");
	return IFileManager::Get().MakeDirectory(*FPaths::GetPath(File), true) && FFileHelper::SaveStringToFile(Write(), *Part, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM)
		&& IFileManager::Get().Move(*File, *Part);
}
