// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/StaticArray.h"
#include "DroneUiMesh.h"
#include "DroneUiModel.h"
#include "DroneUiStyle.h"

/** Route du menu vers ce que change la ligne choisie. Nombre de points fixe : elle peut glisser. */
using FDroneUiRoute = TStaticArray<FVector2D, 5>;

/** Décor d'un écran. Coordonnées de 0 à 120 vers la droite, de 0 à 67,5 vers le bas. */
struct FDroneUiScene
{
	FDroneUiMesh Mesh;
	FDroneUiRoute Route;
	/** Bord de l'étiquette d'effet : son haut si elle est dans le ciel, sinon son bas. */
	double LabelY = 0;
	bool bLabelInSky = false;
	/** Trait vertical de la route, que l'étiquette ne doit pas couvrir ; 0 s'il n'y en a pas. */
	double RouteX = 0;

	/** Écrans à dessiner. MenuRight et RowY : bord droit du menu et milieu de la ligne choisie. HeadBottom : bas du titre. */
	static FDroneUiScene Home(const FDroneUiTheme& Theme, double Pixel, int32 Entries, int32 Selected, double MenuRight, double RowY);
	/** Relief seul, et une route droite de la ligne choisie au panneau de droite. */
	static FDroneUiScene Beside(const FDroneUiTheme& Theme, double Pixel, double MenuRight, double RowY, double PanelLeft);
	static FDroneUiScene Flight(const FDroneUiTheme& Theme, double Pixel, const FDroneUiMap& Map, double Wind, EDroneUiRow Selected, double MenuRight, double RowY, double HeadBottom);
};

/** Tout ce dont dépend un décor : deux entrées égales donnent le même. */
struct FDroneUiSceneInput
{
	EDroneUiScreen Screen = EDroneUiScreen::Home;
	bool bNight = true;
	int32 Rows = 0;
	int32 Selected = 0;
	FDroneUiMap Map;
	/** En m/s. */
	double Wind = 0;
	double MenuRight = 0, RowY = 0, HeadBottom = 0;
	bool bDistinct = false;
	/** Bord gauche d'un panneau à côté du menu ; 0 s'il n'y en a pas. */
	double PanelLeft = 0;

	bool operator==(const FDroneUiSceneInput&) const = default;
	FDroneUiScene Build(double Pixel) const
	{
		const FDroneUiTheme& Theme = DroneUiStyle::Theme(bNight, bDistinct);
		return Screen == EDroneUiScreen::PreFlight ? FDroneUiScene::Flight(Theme, Pixel, Map, Wind, (EDroneUiRow)Selected, MenuRight, RowY, HeadBottom)
			: PanelLeft > 0								  ? FDroneUiScene::Beside(Theme, Pixel, MenuRight, RowY, PanelLeft)
														  : FDroneUiScene::Home(Theme, Pixel, Rows, Selected, MenuRight, RowY);
	}
};
