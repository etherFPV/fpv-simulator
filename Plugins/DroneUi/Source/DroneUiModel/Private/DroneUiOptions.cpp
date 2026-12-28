// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiOptions.h"

#include "DroneUiPrefs.h"

/** Les valeurs nommées d'abord, puis First à Last. */
static FDroneUiOptionInfo Range(const TCHAR* Key, const TCHAR* Text, const TCHAR* Unit, TArray<int32> Named, int32 First, int32 Last, int32 Step, int32 Default)
{
	FDroneUiOptionInfo Out{ Key, Text, Unit, Named, MoveTemp(Named), Default };
	for (int32 i = First; i <= Last; i += Step)
	{
		Out.Values.Add(i);
	}
	return Out;
}

const FDroneUiOptionInfo& DroneUiOption(EDroneUiOption Option)
{
	static const TCHAR* const Percent = TEXT("commun.pourcent");
	static const TCHAR* const Degrees = TEXT("commun.degres");
	static const FDroneUiOptionInfo All[DroneUiOptionCount] = {
		// Automatique : Unreal choisit selon la définition.
		Range(TEXT("scale"), TEXT("image.echelle"), Percent, { 0 }, 50, 100, 10, 0),
		{ TEXT("quality"), TEXT("image.qualite"), nullptr, { 1, 2, 3 }, { 1, 2, 3 }, 3 },
		// Aucune : le réglage dont le délai a été mesuré (docs/etudes/2026-12-27-latence-affichage.md).
		{ TEXT("fps"), TEXT("image.limite"), TEXT("commun.par_seconde"), { 0 }, { 0, 60, 120 }, 0 },
		Range(TEXT("fov"), TEXT("image.champ"), Degrees, { 0 }, 90, 130, 5, 0),
		Range(TEXT("tilt"), TEXT("image.angle"), Degrees, { -1 }, 0, 60, 5, -1),
		// Une ligne pour les trois effets : l'écran n'en tient pas plus.
		{ TEXT("rain"), TEXT("image.pluie"), nullptr, { 0, 1, 2, 3 }, { 0, 1, 2, 3 }, 3 },
		Range(TEXT("sound"), TEXT("son.general"), Percent, {}, 0, 100, 10, 100),
		Range(TEXT("motors"), TEXT("son.moteurs"), Percent, {}, 0, 100, 10, 100),
		Range(TEXT("wind"), TEXT("son.vent"), Percent, {}, 0, 100, 10, 100),
		{ TEXT("sound_away"), TEXT("son.ailleurs"), nullptr, { 0, 1 }, { 0, 1 }, 0 },
		{ TEXT("osd"), TEXT("osd.tout"), nullptr, { 0, 1 }, { 0, 1 }, 1 },
		{ TEXT("osd_current"), TEXT("osd.courant"), nullptr, { 0, 1 }, { 0, 1 }, 1 },
		{ TEXT("osd_speed"), TEXT("osd.vitesse"), nullptr, { 0, 1, 2 }, { 0, 1, 2 }, 1 },
		{ TEXT("osd_laps"), TEXT("osd.tours"), nullptr, { 0, 1 }, { 0, 1 }, 1 },
		{ TEXT("osd_gate"), TEXT("osd.portique"), nullptr, { 0, 1 }, { 0, 1 }, 1 },
		Range(TEXT("osd_size"), TEXT("osd.taille"), Percent, {}, 100, 150, 10, 100),
		{ TEXT("osd_back"), TEXT("osd.fond"), nullptr, { 0, 1 }, { 0, 1 }, 1 },
		Range(TEXT("text_size"), TEXT("acces.texte"), Percent, {}, 100, 150, 10, 100),
		{ TEXT("colors"), TEXT("acces.couleurs"), nullptr, { 0, 1 }, { 0, 1 }, 0 },
		{ TEXT("motion"), TEXT("acces.mouvements"), nullptr, { 0, 1 }, { 0, 1 }, 0 },
	};
	return All[(int32)Option];
}

FDroneUiOptions::FDroneUiOptions()
{
	for (int32 i = 0; i < DroneUiOptionCount; ++i)
	{
		Values[i] = DroneUiOption((EDroneUiOption)i).Default;
	}
}

FString FDroneUiWindow::Write() const
{
	return FString::Printf(TEXT("%s %dx%d"), bFullscreen ? TEXT("plein") : TEXT("fenetre"), Size.X, Size.Y);
}

bool FDroneUiWindow::Read(const FString& Text)
{
	FString Mode, Sizes, X, Y;
	if (!Text.Split(TEXT(" "), &Mode, &Sizes) || !Sizes.Split(TEXT("x"), &X, &Y) || (Mode != TEXT("plein") && Mode != TEXT("fenetre")) || !X.IsNumeric() || !Y.IsNumeric())
	{
		return false;
	}
	bFullscreen = Mode == TEXT("plein");
	Size = FIntPoint(FCString::Atoi(*X), FCString::Atoi(*Y));
	return Size.X >= 320 && Size.X <= 16384 && Size.Y >= 200 && Size.Y <= 16384;
}

bool FDroneUiPrefs::ReadMore(const FString& Key, const FString& Value)
{
	if (Key == TEXT("device"))
	{
		Device = Value;
	}
	else if (Key == TEXT("window"))
	{
		// Abîmée, elle seule repart à zéro : la fenêtre du lancement reste.
		if (!Window.Read(Value))
		{
			Window = {};
		}
	}
	for (int32 i = 0; i < DroneUiOptionCount; ++i)
	{
		const FDroneUiOptionInfo& Info = DroneUiOption((EDroneUiOption)i);
		if (Key == Info.Key)
		{
			if (!Value.IsNumeric())
			{
				return false;
			}
			// Une valeur écrite à la main, ou d'une autre version : la plus proche qui existe.
			const int32 Wanted = FCString::Atoi(*Value);
			int32 Best = Info.Values[0];
			for (const int32 One : Info.Values)
			{
				Best = FMath::Abs((int64)One - Wanted) < FMath::Abs((int64)Best - Wanted) ? One : Best;
			}
			Options.Values[i] = Best;
			return true;
		}
	}
	if (Key != TEXT("device") && Key != TEXT("window"))
	{
		Unknown.Add(Key, Value);
	}
	return true;
}

TArray<TPair<FString, FString>> FDroneUiPrefs::WriteMore() const
{
	TArray<TPair<FString, FString>> Out = { { TEXT("device"), Device } };
	if (Window.IsChosen())
	{
		Out.Emplace(TEXT("window"), Window.Write());
	}
	for (int32 i = 0; i < DroneUiOptionCount; ++i)
	{
		const FDroneUiOptionInfo& Info = DroneUiOption((EDroneUiOption)i);
		if (Options.Values[i] != Info.Default)
		{
			Out.Emplace(Info.Key, LexToString(Options.Values[i]));
		}
	}
	return Out;
}
