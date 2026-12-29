// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiControls.h"
#include "DroneUiMesh.h"
#include "DroneUiStyle.h"

/** Dessins de l'écran Commandes, en unités de la manette : 640 de large. */
namespace DroneUiPad
{
	constexpr double Width = 640, Height = 266, Icon = 32;

	/** Manette vue de face : manches là où sont les doigts, boutons d'armement et d'Angle. `Focus` : FDroneUiModel::ControlsFocus. */
	void Pad(FDroneUiMesh& Mesh, const FDroneUiTheme& Theme, const FDroneUiControls& Controls, int32 Focus);
	/** Double flèche, haut et bas ou gauche et droite, dans un carré de côté Icon. */
	void Arrows(FDroneUiMesh& Mesh, FColor Color, bool bVertical);
	/** Les quatre boutons de droite, celui-ci plein ; un rond seul s'il est ailleurs. */
	void Button(FDroneUiMesh& Mesh, const FDroneUiTheme& Theme, int32 Face, bool bHeld);
	/** Drone à quatre hélices vu de dessus, sur une règle. Ni modèle ni marque : sa seule largeur, en m, change la taille du dessin. */
	void Craft(FDroneUiMesh& Mesh, const FDroneUiTheme& Theme, double Meters);
	/** Voie de -100 à 100, dans une place de Size. `bCentre` : remplie depuis le milieu. */
	void Bar(FDroneUiMesh& Mesh, const FDroneUiTheme& Theme, const FVector2D& Size, int32 Value, bool bCentre, bool bFocus);
}
