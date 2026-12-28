// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"

class ADirectionalLight;
class ASkyLight;
class UMaterialInstanceDynamic;

/** Ambiance : lumière et ciel d'une carte. Une image seulement, sans effet sur le vol. Valeurs réglées à l'œil dans la maquette, supposées. */
struct FDroneLook
{
	/** Celui du catalogue ; vide pour « clair ». */
	const TCHAR* Id;
	FRotator Sun;
	float SunLight;
	/** En kelvins ; 0 : blanc d'Unreal. */
	float SunKelvin;
	/** Lumière renvoyée par le sol : sans elle, les plafonds sont noirs. */
	FLinearColor Ground;
	/** Ciel peint, ou nul : ciel calculé. */
	const TCHAR* Dome;
	/** Bas du ciel, à l'opposé du soleil puis de son côté : couleur où se fond le sol lointain. */
	FLinearColor Horizon, HorizonSun;
	/** Image : exposition, saturation, contraste, ombre des creux et son rayon en cm. Sans ciel peint, rien n'est changé. */
	float Exposure, Saturation, Contrast, Creases, CreaseRadius;
	/** Manga : les trois bandes du ciel, du bas vers le haut, en couleurs d'écran. */
	FColor Bands[3];
	/** Clarté de la brume, de la pluie et de la neige : 1 en plein jour. */
	float Haze = 1;
	/** Bornes d'exposition, en luminance et non en EV, comme dans une maison ; égales : aucune. Sans elles, la caméra changerait la nuit en jour. */
	float Darkest = 0, Brightest = 0;
};

namespace DroneSim
{
/** Ambiance à montrer. Inconnue ou absente : clair. Une météo qui écrit son soleil ou ses nuages impose tout le ciel. */
const FDroneLook& ChooseLook(const FString& Id, const DsWeather* Weather);
/** Soleil, ciel et image d'une ambiance, dehors. */
void ShowLook(const FDroneLook& Look, ADirectionalLight& Sun, ASkyLight& Sky);
/** Contours, ombres en tons nets et ciel en bandes du style manga. Sans effet si le décor n'est pas installé. */
void ShowInk(UWorld& World, const FDroneLook& Look);
/** Le sol lointain se fond dans ce ciel, ou dans la brume de la météo, jamais dans les deux. */
void TintHorizon(UMaterialInstanceDynamic& Ground, const FDroneLook& Look, const DsWeather* Weather);
}
