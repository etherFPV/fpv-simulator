// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"

class ADirectionalLight;
class ASkyAtmosphere;
class ASkyLight;

/** Un monde du catalogue et ce qu'il impose, prêt pour un menu. La Terre n'en est pas un : aucun monde choisi. */
struct FDroneWorld
{
	/** Identifiant complet, pour `load_world`. */
	FString Id;
	FString TitleFr, TitleEn;
	/** Pourquoi il ne sert pas, ou vide. Les champs suivants sont alors vides. */
	FString Problem;
	/** Identifiant complet du seul drone permis. */
	FString Drone;
	/** Nom du ciel, pour `ShowWorld`. */
	FString Sky;
	/** Ce qui est réaliste, supposé et limité. */
	FString AboutFr, AboutEn;
	double Gravity = 0;
	/** En kg/m³ ; 0 : aucun air, donc vol libre seulement. */
	double Density = 0;
	double SoundSpeed = 0;
	/** Une météo plus forte est refusée, rafales comprises, en m/s. */
	double WindMax = 0;
	/** Hauteur du départ au-dessus de celui de la carte, en mètres. */
	double StartHeight = 0;
};

namespace DroneSim
{
/** Mondes du catalogue, dans son ordre. Attend le disque. */
TArray<FDroneWorld> ReadWorlds(const DsCatalog& Catalog);
/** Faux pour un drone fait pour l'air d'un autre monde : ne pas le proposer sur Terre. Attend le disque. */
bool FliesOnEarth(const DsCatalog& Catalog, const FString& Drone);
/** Part du son qui porte dans cet air, de 0 à 1. */
float SoundLevel(double Density, double SoundSpeed);
/** Teinte du sol d'un monde ; vide : garder celle de la carte. */
TOptional<FLinearColor> GroundColor(const FString& Sky);
/** Ciel, lumière et sol lointain, sans aucun effet sur le vol. `GroundCm` : altitude sous tout le sol de la carte. Un ciel inconnu laisse celui de la Terre. */
void ShowWorld(UWorld& World, const FString& Sky, double GroundCm, ADirectionalLight& Sun, ASkyLight& Light, ASkyAtmosphere& Air);
}
