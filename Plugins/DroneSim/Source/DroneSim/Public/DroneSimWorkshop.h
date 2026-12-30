// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

struct DsWorkshop;

/** Morceau de drone à dessiner, à sa place, dans le repère du simulateur : mètres, x avant, y gauche, z haut. */
struct FDroneSimPiece
{
	/** Emplacement de la fiche, comme « motor.front_left », ou « arm.front_left ». Un emplacement a parfois plusieurs morceaux. */
	FString Slot;
	TArray<float> Vertices;
	TArray<uint32> Triangles;
	/** `DS_ROLE_*`, un par triangle : le thème choisit la couleur. */
	TArray<uint32> Roles;
	/** Tout ce qui suit est déjà dans le repère d'Unreal, en cm. Déplacement en vue éclatée, puis axe d'une hélice. */
	FVector Apart = FVector::ZeroVector, Center = FVector::ZeroVector, Axis = FVector::UpVector;
	/** 1 ou -1 : sens de `FQuat(Axis, angle)` ; 0 : ne tourne pas. */
	int32 Spin = 0;

	int32 Num() const { return Vertices.Num() / 3; }
	/** Sommet, en cm d'Unreal. */
	DRONESIM_API FVector At(int32 Vertex) const;
};

struct FDroneSimModel
{
	TArray<FDroneSimPiece> Pieces;
	/** Centre de gravité, en cm d'Unreal. */
	FVector Cg = FVector::ZeroVector;
};

/** Atelier : change la forme, les hélices, les moteurs et la batterie d'un drone, dans le dossier du joueur. Aucun appel n'attend, sauf la destruction pendant une demande : la confier à `IDroneSimFlight::CloseWorkshop`. */
class DRONESIM_API FDroneSimWorkshop
{
public:
	/** Mêmes valeurs que `DS_WORKSHOP_*`. */
	enum class EAction : uint8 { Keep, Validate, Stop };
	static constexpr int32 Slots = 3, Times = 4;
	/** Longueurs en m, du centre du châssis à l'axe du moteur ; batterie vers l'avant depuis ce centre ; caméra en degrés vers le haut. */
	struct FShape
	{
		/** `DS_LAYOUT_*` */
		int32 Layout = 0;
		double Sizes[4] = {};
	};
	struct FReport
	{
		/** En kg, en fois le poids, en A. */
		double Mass = 0, Thrust = 0, Current = 0;
		/** Fourchettes : gaz de 0 à 1, puis secondes. */
		FVector2D Hover, Endurance[Times];
		/** `DS_SOURCE_*` */
		int32 Source = 0;
		/** Part du poids sur les moteurs avant, puis accélération en roulis et en tangage, en rad/s². */
		double FrontShare = 0;
		FVector2D Agility = FVector2D::ZeroVector;
	};
	struct FFinding
	{
		/** `DS_FINDING_*` */
		int32 Code = 0;
		bool bRefusal = false;
		double Value = 0, Limit = 0;
		/** Pièce à essayer, ou INDEX_NONE. */
		int32 TrySlot = INDEX_NONE, TryPart = INDEX_NONE;
	};
	struct FView
	{
		bool bBusy = false, bFlying = false, bKept = false;
		/** `Problem` : `DS_WORKSHOP_*`. `Failed` : 1 batterie pleine, 2 faible, 3 les deux. */
		int32 Elapsed = 0, Done = 0, Problem = 0, Failed = 0, Drone = 0;
		int32 Parts[Slots] = {};
		FShape Shape, Low, High, Starts[3];
		TOptional<FReport> Before, After;
		/** Vivacité du drone livré dont celui-ci vient ; 0 : inconnue. */
		FVector2D Origin = FVector2D::ZeroVector;
		TArray<FFinding> Findings;
	};
	struct FDrone
	{
		/** « local/nom », ou vide pour un modèle. */
		FString Id, Name;
		/** Rang de ses pièces, ou INDEX_NONE. */
		int32 Parts[Slots] = {};
		bool bModel = false, bReady = false;
		/** `DS_CHECK_*` */
		int32 Check = 0;
		FShape Shape;
	};
	struct FPart
	{
		/** Nom d'une fiche de cette machine, ou vide. */
		FString Name;
		double Mass = 0, Values[3] = {};
	};

	/** Nul en cas d'échec, expliqué dans OutError. */
	static TUniquePtr<FDroneSimWorkshop> Open(const FString& Player, const FString& Headless, const FString& Betaflight, const FString& ModelTuning, FString& OutError);
	~FDroneSimWorkshop();
	FDroneSimWorkshop(const FDroneSimWorkshop&) = delete;
	FDroneSimWorkshop& operator=(const FDroneSimWorkshop&) = delete;

	FView Read() const;
	/** À relire quand `Done` change. */
	TArray<FDrone> Drones() const;
	/** Ne changent plus après la première demande finie. */
	TArray<FPart> Parts(int32 Slot) const;
	/** INDEX_NONE : la pièce que le drone a déjà. */
	void Try(int32 Drone, const int32 (&Wanted)[Slots], const FShape& Shape);
	/** Dessin du drone gardé, ou du brouillon. Nul pendant une demande, ou si rien ne se dessine. */
	TSharedPtr<const FDroneSimModel> Model(bool bKept) const;
	void Do(EAction Action);
	/** Une demande a pu changer un drone ou son contrôle. */
	bool HasWritten() const { return bWritten; }

private:
	explicit FDroneSimWorkshop(DsWorkshop* In) : Workshop(In) {}
	DsWorkshop* Workshop;
	bool bWritten = false;
};
