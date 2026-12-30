// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "Fonts/SlateFontInfo.h"

/** Seul endroit des couleurs, des tailles et des durées. */
struct FDroneUiTheme
{
	FColor Back, Panel, Ink, Active, OnActive, Line;
	FColor SkyTop, SkyBottom, Grid;
	/** Relief, du plus loin au plus près. */
	FColor Relief[5];
	/** Opacité des lignes du relief. */
	double Lift;
	/** Matières d'un drone, dans l'ordre de `DS_ROLE_*` : carbone, métal, cuivre, hélices, carte, puce, batterie, lentille. */
	FColor Roles[8];
};

struct FDroneUiSettings
{
	/** De 1 à 1,5. */
	double TextScale = 1;
	bool bReducedMotion = false;
};

/** Mesures en pixels d'un écran 1920 × 1080 : toute l'interface suit la hauteur de la fenêtre. */
namespace DroneUiStyle
{
	constexpr double Width = 1920, Height = 1080;
	/** Côté d'une unité de la scène : 120 unités de large. */
	constexpr double Unit = 16;
	constexpr double Margin = 80;
	constexpr double Stroke = 2;

	constexpr double TitleText = 60, EntryText = 36, ValueText = 32, BodyText = 24;
	constexpr double GoText = 40;

	constexpr double HeadTop = 58;
	constexpr double HomeTop = 248, HomeRow = 96, HomeWidth = 544;
	/** Accueil de plus de six menus : l'état de l'appareil reste visible dessous. Ailleurs, dès huit lignes, pour ne pas toucher l'aide. */
	constexpr double HomeSmallRow = 82;
	constexpr double FlightTop = 192, FlightRow = 76, GoRow = 88, FlightWidth = 672, LabelWidth = 128;
	/** Le menu s'élargit pour les grands textes, jusqu'ici. */
	constexpr double MaxMenuWidth = 1020;
	/** Au-delà, une mention permanente passe à la ligne au lieu de toucher le titre. */
	constexpr double BannerWidth = 1240;
	constexpr double PanelPadX = 26, PanelPadY = 12, PanelGap = 24;
	constexpr double HelpHeight = 60, HelpGap = 54;

	constexpr double RouteSeconds = 0.12, ScreenSeconds = 0.16;

	/** `bDistinct` : couleur d'action que chacun distingue du fond et des panneaux. */
	DRONEUI_API const FDroneUiTheme& Theme(bool bNight, bool bDistinct = false);
	/** Taille en pixels ; B612, chiffres à largeur fixe. */
	DRONEUI_API FSlateFontInfo Font(double Pixels, bool bBold);

	/** Deux couleurs posées l'une sur l'autre, et le contraste exigé : 4,5 pour un texte, 3 pour un trait utile. */
	struct FPair
	{
		const TCHAR* Name;
		FColor Front, Behind;
		double Minimum;
	};
	DRONEUI_API TArray<FPair> Pairs(const FDroneUiTheme& Theme);
	/** Contraste des règles WCAG, de 1 à 21. */
	DRONEUI_API double Contrast(FColor A, FColor B);
}
