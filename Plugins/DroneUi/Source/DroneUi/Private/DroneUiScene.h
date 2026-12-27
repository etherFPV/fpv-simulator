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

	/** MenuRight et RowY : bord droit du menu et milieu de la ligne choisie. HeadBottom : bas du titre. */
	static FDroneUiScene Home(const FDroneUiTheme& Theme, double Pixel, int32 Entries, int32 Selected, double MenuRight, double RowY);
	static FDroneUiScene Flight(const FDroneUiTheme& Theme, double Pixel, const FDroneUiMap& Map, EDroneUiRow Selected, double MenuRight, double RowY, double HeadBottom);
};
