// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Mêmes valeurs que `DS_WORKSHOP_KEEP`, `VALIDATE` et `STOP`. */
enum class EDroneUiWorkshopAction : uint8 { Keep, Validate, Stop };
/** Pièces qui se changent, dans l'ordre de l'écran. */
enum class EDroneUiSlot : uint8 { Prop, Motor, Battery };
constexpr int32 DroneUiSlots = 3;
/** Provenance d'une valeur, la plus faible d'abord : mêmes valeurs que `DS_SOURCE_*`. */
enum class EDroneUiSource : uint8 { Supposed, ToCalibrate, Computed };
/** Vol automatique de ce montage : mêmes valeurs que `DS_CHECK_*`. */
enum class EDroneUiCheck : uint8 { Never, Flown, Failed };

/** Place des moteurs : mêmes valeurs que `DS_LAYOUT_*`. Les deux dernières ne se demandent pas. */
enum class EDroneUiLayout : uint8 { X, StretchedX, DeadCat, Other, Fixed };
constexpr int32 DroneUiLayouts = 3;
/** Mesures d'une forme, dans l'ordre de l'écran. */
enum class EDroneUiSize : uint8 { Front, Rear, Battery, Camera };
constexpr int32 DroneUiSizes = 4;

/** Forme d'un drone. Bras du centre du châssis à l'axe du moteur, batterie vers l'avant depuis ce centre, en m ; caméra en degrés. */
struct FDroneUiShape
{
	EDroneUiLayout Layout = EDroneUiLayout::X;
	double Sizes[DroneUiSizes] = {};

	bool operator==(const FDroneUiShape&) const = default;
};

/** Ce qu'un montage sait faire, jamais comparé à un vrai vol. */
struct FDroneUiReport
{
	/** En kg, en fois le poids, en A. */
	double Mass = 0, Thrust = 0, Current = 0;
	/** Gaz pour tenir en l'air, de 0 à 1 : bas et haut de la fourchette. */
	FVector2D Hover = FVector2D::ZeroVector;
	/** Secondes, bas et haut : stationnaire, promenade, freestyle, course. Zéro : trop lourd. */
	FVector2D Endurance[4] = { FVector2D::ZeroVector, FVector2D::ZeroVector, FVector2D::ZeroVector, FVector2D::ZeroVector };
	EDroneUiSource Source = EDroneUiSource::Supposed;
	/** Part du poids sur les moteurs avant, de 0 à 1. */
	double FrontShare = 0;
	/** Accélération en roulis et en tangage, en rad/s² : à comparer entre deux montages. */
	FVector2D Agility = FVector2D::ZeroVector;

	bool operator==(const FDroneUiReport&) const = default;
};

struct FDroneUiFinding
{
	/** `DS_FINDING_*`, de 1 à 17. */
	int32 Code = 0;
	/** Montage impossible ; sinon, simple avertissement. */
	bool bRefusal = false;
	/** Déjà dans l'unité du texte `atelier.unite.Code`. */
	double Value = 0, Limit = 0;
	/** Pièce à essayer, ou INDEX_NONE. */
	int32 TrySlot = INDEX_NONE, TryPart = INDEX_NONE;

	bool operator==(const FDroneUiFinding&) const = default;
};

struct FDroneUiPart
{
	/** Fiche de cette machine ; vide pour une pièce livrée, décrite par ses mesures. */
	FString Name;
	double Mass = 0;
	/** Hélice : diamètre et pas en m, pales. Moteur : KV. Batterie : éléments, Ah. 0 : inconnu. */
	double Values[3] = {};

	bool operator==(const FDroneUiPart&) const = default;
};

struct FDroneUiBuild
{
	/** Ce qui se choisit avant le vol ; vide pour un modèle. */
	FString Id;
	FString Name;
	/** Livré avec le jeu : le garder en fait une copie. */
	bool bModel = false;
	EDroneUiCheck Check = EDroneUiCheck::Never;
	/** Rang de ses pièces ; INDEX_NONE : mélange, ou fiche absente. */
	int32 Parts[DroneUiSlots] = { INDEX_NONE, INDEX_NONE, INDEX_NONE };
	FDroneUiShape Shape;

	bool operator==(const FDroneUiBuild&) const = default;
};

/** Un drone de la liste, ses pièces et sa forme. */
struct FDroneUiDraft
{
	int32 Drone = 0;
	int32 Parts[DroneUiSlots] = { INDEX_NONE, INDEX_NONE, INDEX_NONE };
	FDroneUiShape Shape;

	bool operator==(const FDroneUiDraft&) const = default;
};

/** Atelier, à un instant. */
struct FDroneUiWorkshop
{
	/** Une demande est en cours : la suivante serait refusée, sauf l'arrêt. */
	bool bBusy = false;
	/** Vol automatique, depuis `Elapsed` secondes entières. */
	bool bFlying = false;
	int32 Elapsed = 0;
	/** Demandes finies, réussies ou non. */
	int32 Done = 0;
	/** Dernière demande : `DS_WORKSHOP_*`, 0 si tout va bien. */
	int32 Problem = 0;
	/** Vérification ratée : 1 batterie pleine, 2 faible, 3 les deux. */
	int32 Failed = 0;
	/** Les modèles d'abord. */
	TArray<FDroneUiBuild> Drones;
	TArray<FDroneUiPart> Parts[DroneUiSlots];
	FDroneUiDraft Draft;
	/** Bornes des mesures, et point de départ de chaque disposition. */
	FDroneUiShape Low, High, Starts[DroneUiLayouts];
	/** Rien à garder : ce montage est prêt à voler. */
	bool bKept = false;
	/** Le drone tel qu'il est gardé, puis le brouillon. Vides s'ils n'ont pas pu être calculés. */
	TOptional<FDroneUiReport> Before, After;
	/** Vivacité du drone livré dont celui-ci vient ; 0 : inconnue. */
	FVector2D Origin = FVector2D::ZeroVector;
	/** Les refus d'abord. */
	TArray<FDroneUiFinding> Findings;

	bool operator==(const FDroneUiWorkshop&) const = default;
};
