// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiPrefs.h"

#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

/** Dernière ligne du fichier : un `.part` qui ne finit pas ainsi a été coupé. */
static const TCHAR* const End = TEXT("# fin\n");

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
			if (Value != TEXT("time_trial") && Value != TEXT("free") && Value != TEXT("versus") && Value != TEXT("duel"))
			{
				return false;
			}
			Choice.Mode = Value == TEXT("free") ? EDroneUiMode::Free : Value == TEXT("versus") ? EDroneUiMode::Versus : Value == TEXT("duel") ? EDroneUiMode::Duel : EDroneUiMode::TimeTrial;
		}
		else if (Key == TEXT("rivals"))
		{
			if (Value != TEXT("1") && Value != TEXT("2") && Value != TEXT("3"))
			{
				return false;
			}
			Choice.Rivals = Value[0] - TEXT('0');
		}
		else if (Key == TEXT("level"))
		{
			if (Value != TEXT("beginner") && Value != TEXT("medium") && Value != TEXT("good"))
			{
				return false;
			}
			Choice.Level = Value == TEXT("beginner") ? 0 : Value == TEXT("medium") ? 1 : 2;
		}
		else if (Key == TEXT("aim"))
		{
			if (Value != TEXT("wide") && Value != TEXT("normal") && Value != TEXT("narrow"))
			{
				return false;
			}
			Choice.Cone = Value == TEXT("wide") ? 0 : Value == TEXT("normal") ? 1 : 2;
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
		else if (Key == TEXT("own_drone"))
		{
			// D'une version où la carte changeait le drone : plus rien à en faire.
		}
		else if (Key == TEXT("weather"))
		{
			Choice.Weather = Value;
		}
		else if (Key == TEXT("world"))
		{
			Choice.World = Value;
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
	// Vide sur Terre : rien n'est écrit.
	Add(TEXT("world"), Choice.World);
	Add(TEXT("mode"), Choice.Mode == EDroneUiMode::Free ? TEXT("free") : Choice.Mode == EDroneUiMode::Versus ? TEXT("versus") : Choice.Mode == EDroneUiMode::Duel ? TEXT("duel") : TEXT("time_trial"));
	Add(TEXT("rivals"), LexToString(Choice.Rivals));
	Add(TEXT("level"), Choice.Level == 0 ? TEXT("beginner") : Choice.Level == 1 ? TEXT("medium") : TEXT("good"));
	Add(TEXT("aim"), Choice.Cone == 0 ? TEXT("wide") : Choice.Cone == 1 ? TEXT("normal") : TEXT("narrow"));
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
	for (const auto& [Key, Value] : Unknown)
	{
		Add(*Key, Value);
	}
	return Out + End;
}

FDroneUiPrefs::EFile FDroneUiPrefs::Load(const FString& File)
{
	*this = {};
	IFileManager& Files = IFileManager::Get();
	FString Text;
	if (!Files.FileExists(*File))
	{
		const FString Part = File + TEXT(".part");
		if (!Files.FileExists(*Part) || Files.FileSize(*Part) > 65536 || !FFileHelper::LoadFileToString(Text, *Part) || !Text.EndsWith(End) || !Read(Text))
		{
			*this = {};
		}
		return EFile::Good;
	}
	// Vide : une panne l'a coupé, le jeu écrit toujours quelque chose.
	if (Files.FileSize(*File) <= 65536 && FFileHelper::LoadFileToString(Text, *File) && !Text.TrimStartAndEnd().IsEmpty() && Read(Text))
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
