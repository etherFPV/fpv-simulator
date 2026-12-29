// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiStyle.h"

#include "Fonts/CompositeFont.h"
#include "Interfaces/IPluginManager.h"

const FDroneUiTheme& DroneUiStyle::Theme(bool bNight, bool bDistinct)
{
	auto Hex = [](const TCHAR* Text) { return FColor::FromHex(Text); };
	static const FDroneUiTheme Day = {
		Hex(TEXT("ffffff")), Hex(TEXT("ffffff")), Hex(TEXT("14213d")), Hex(TEXT("b8006e")), Hex(TEXT("ffffff")), Hex(TEXT("14213d")),
		Hex(TEXT("a9d3ec")), Hex(TEXT("ffffff")), Hex(TEXT("8fa35c")),
		{ Hex(TEXT("e9edc9")), Hex(TEXT("dfe8b9")), Hex(TEXT("d3e0a6")), Hex(TEXT("c7d893")), Hex(TEXT("bcd083")) }, 0.55,
		{ Hex(TEXT("454d5b")), Hex(TEXT("93a1b5")), Hex(TEXT("b06a3a")), Hex(TEXT("4aa5f2")), Hex(TEXT("2f9a83")), Hex(TEXT("30343c")), Hex(TEXT("ffc23a")), Hex(TEXT("22265e")) }
	};
	static const FDroneUiTheme Night = {
		Hex(TEXT("0b1220")), Hex(TEXT("1b2b45")), Hex(TEXT("e8eef8")), Hex(TEXT("ff4fb0")), Hex(TEXT("0b1220")), Hex(TEXT("5b7fa8")),
		Hex(TEXT("0b1220")), Hex(TEXT("24406a")), Hex(TEXT("3d5a80")),
		{ Hex(TEXT("1a2c49")), Hex(TEXT("172741")), Hex(TEXT("132138")), Hex(TEXT("101b2f")), Hex(TEXT("0d1626")) }, 0.9,
		{ Hex(TEXT("454d5b")), Hex(TEXT("93a1b5")), Hex(TEXT("b06a3a")), Hex(TEXT("4aa5f2")), Hex(TEXT("2f9a83")), Hex(TEXT("30343c")), Hex(TEXT("ffc23a")), Hex(TEXT("22265e")) }
	};
	// Jaune la nuit, bleu le jour : ni rose, ni rouge, ni vert. Le contraste de luminosité suffit seul.
	auto Distinct = [&](FDroneUiTheme Out, const TCHAR* Active)
	{
		Out.Active = Hex(Active);
		return Out;
	};
	static const FDroneUiTheme ClearDay = Distinct(Day, TEXT("005a8f")), ClearNight = Distinct(Night, TEXT("f0e442"));
	return bDistinct ? (bNight ? ClearNight : ClearDay) : bNight ? Night : Day;
}

TArray<DroneUiStyle::FPair> DroneUiStyle::Pairs(const FDroneUiTheme& T)
{
	TArray<FPair> Out = {
		{ TEXT("texte sur le fond"), T.Ink, T.Back, 4.5 },
		{ TEXT("texte sur un panneau"), T.Ink, T.Panel, 4.5 },
		{ TEXT("texte sur la ligne choisie"), T.OnActive, T.Active, 4.5 },
		{ TEXT("titre en haut du ciel"), T.Ink, T.SkyTop, 4.5 },
		{ TEXT("titre en bas du ciel"), T.Ink, T.SkyBottom, 4.5 },
		{ TEXT("trait sur le fond"), T.Line, T.Back, 3 },
		{ TEXT("trait sur un panneau"), T.Line, T.Panel, 3 },
		{ TEXT("ligne choisie sur un panneau"), T.Active, T.Panel, 3 },
		{ TEXT("route en haut du ciel"), T.Active, T.SkyTop, 3 },
		{ TEXT("route en bas du ciel"), T.Active, T.SkyBottom, 3 },
	};
	for (const FColor Ground : T.Relief)
	{
		Out.Add({ TEXT("route sur le relief"), T.Active, Ground, 3 });
		Out.Add({ TEXT("portique sur le relief"), T.Ink, Ground, 3 });
	}
	return Out;
}

double DroneUiStyle::Contrast(FColor A, FColor B)
{
	auto Luminance = [](FColor C)
	{
		auto Linear = [](uint8 Value)
		{
			const double V = Value / 255.0;
			return V <= 0.04045 ? V / 12.92 : FMath::Pow((V + 0.055) / 1.055, 2.4);
		};
		return 0.2126 * Linear(C.R) + 0.7152 * Linear(C.G) + 0.0722 * Linear(C.B);
	};
	const double LA = Luminance(A), LB = Luminance(B);
	return (FMath::Max(LA, LB) + 0.05) / (FMath::Min(LA, LB) + 0.05);
}

FSlateFontInfo DroneUiStyle::Font(double Pixels, bool bBold)
{
	static const TSharedRef<FStandaloneCompositeFont> Family = []
	{
		const FString Dir = IPluginManager::Get().FindPlugin(TEXT("DroneUi"))->GetBaseDir() / TEXT("Resources/Polices");
		TSharedRef<FStandaloneCompositeFont> Out = MakeShared<FStandaloneCompositeFont>();
		for (const TCHAR* Face : { TEXT("Regular"), TEXT("Bold") })
		{
			Out->DefaultTypeface.AppendFont(Face, Dir / TEXT("B612-") + Face + TEXT(".ttf"), EFontHinting::Default, EFontLoadingPolicy::LazyLoad);
		}
		return Out;
	}();
	// Slate compte en points, à 96 points par pouce.
	return FSlateFontInfo(Family, Pixels * 0.75, bBold ? TEXT("Bold") : TEXT("Regular"));
}
