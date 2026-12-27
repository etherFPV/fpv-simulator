// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/StaticArray.h"
#include "CoreMinimal.h"

/** Lignes d'« Avant le vol », dans l'ordre de l'écran. */
enum class EDroneUiRow : uint8 { World, Map, Drone, Weather, Mode, Damage, Go };
constexpr int32 DroneUiChoiceRows = (int32)EDroneUiRow::Go;

enum class EDroneUiDevice : uint8 { None, Radio, Gamepad };
/** État vérifié au dernier contrôle. */
enum class EDroneUiBetaflight : uint8 { Ready, Stopped, BadSetting };
enum class EDroneUiEntry : uint8 { Fly, Lessons, Workshop, Training, Settings, Quit };
enum class EDroneUiMode : uint8 { TimeTrial, Free };
enum class EDroneUiDamage : uint8 { Off, Simplified };

/** Position choisie dans la liste de chaque ligne. */
struct FDroneUiChoice
{
	TStaticArray<int32, DroneUiChoiceRows> Value{ InPlace, 0 };

	int32& operator[](EDroneUiRow Row) { return Value[(int32)Row]; }
	int32 operator[](EDroneUiRow Row) const { return Value[(int32)Row]; }
	EDroneUiMode Mode() const { return (EDroneUiMode)(*this)[EDroneUiRow::Mode]; }
	EDroneUiDamage Damage() const { return (EDroneUiDamage)(*this)[EDroneUiRow::Damage]; }
};

/** Unités SI, repère de la carte : x vers l'est, y vers le nord, z vers le haut. */
struct FDroneUiMap
{
	FString Name;
	/** Nom dans une phrase. */
	FString Description;
	FVector2D Size = FVector2D::ZeroVector;
	FVector2D Start = FVector2D::ZeroVector;
	TArray<FVector> Gates;
	/** 0 si le tour n'est pas mesuré. */
	double LapLength = 0;
	/** Tours d'un contre-la-montre. */
	int32 Laps = 3;
	/** Bâtiment : base et hauteur, vide s'il n'y en a pas. */
	FBox Building{ ForceInit };

	bool operator==(const FDroneUiMap&) const = default;
};

struct FDroneUiDrone
{
	FString Name;
	double Mass = 0;
	int32 Cells = 0;
	/** Comparé à un vrai vol. */
	bool bCalibrated = false;
};

/** Phrase à traduire : une clé des fichiers de textes, et ses valeurs. */
struct FDroneUiMessage
{
	FString Key;
	TMap<FString, FString> Values;
};

struct FDroneUiVerdict
{
	enum class EKind : uint8 { Ranked, Unranked, Free, Refused };
	EKind Kind = EKind::Ranked;
	/** 0 s'il n'y a pas de record. */
	double Record = 0;
	/** Raison d'un refus, avec le geste qui le règle. */
	FDroneUiMessage Reason;
};

/** Suite d'une demande de vol. Un message à la fin dit pourquoi le vol n'a pas commencé. */
struct FDroneUiFlightEvent
{
	bool bEnded = false;
	/** De 0 à 1. */
	double Progress = 0;
	FDroneUiMessage Message;
};

/** Tout ce que l'interface demande au jeu. Aucun appel n'attend : une demande longue répond par `Poll`. */
class IDroneUiBackend
{
public:
	virtual ~IDroneUiBackend() = default;

	/** Menus livrés : un menu absent d'ici est absent de l'accueil. */
	virtual TArray<EDroneUiEntry> Entries() const = 0;
	/** Vrai si les données affichées sont inventées : les écrans le disent en permanence. */
	virtual bool IsDemo() const = 0;
	virtual EDroneUiDevice Device() const = 0;
	/** L'appareil a un étalonnage utilisable. */
	virtual bool IsCalibrated() const = 0;
	virtual EDroneUiBetaflight Betaflight() const = 0;
	/** Roulis et tangage de la radio, de -1 à 1, droite et haut positifs. Vide sans radio. */
	virtual TOptional<FVector2D> Stick() const = 0;

	/** Listes qui peuvent être vides, ou changer pendant que les menus sont ouverts. */
	virtual const TArray<FDroneUiMap>& Maps() const = 0;
	virtual const TArray<FDroneUiDrone>& Drones() const = 0;
	virtual FDroneUiVerdict Check(const FDroneUiChoice& Choice) const = 0;

	virtual void StartFlight(const FDroneUiChoice& Choice) = 0;
	virtual void CancelFlight() = 0;
	/** À appeler à chaque image pendant une demande de vol. */
	virtual TOptional<FDroneUiFlightEvent> Poll() = 0;
	virtual void Quit() = 0;
};
