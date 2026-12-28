// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneFall.generated.h"

class ADroneGeneratedMap;
class APostProcessVolume;
class UInstancedStaticMeshComponent;
class UMaterialInstanceDynamic;
class UTexture2D;

/** Point le plus haut du décor, tous les 50 cm : dessous, il ne pleut pas. Vide : tout est à découvert. */
struct FDroneRoofs
{
	static constexpr double StepCm = 50;

	/** Faux si la carte est trop grande : mieux vaut ne rien montrer que de la pluie dans une maison. */
	bool Read(const ADroneGeneratedMap& Map);
	/** Un seul des quatre nœuds voisins plus haut suffit : l'abri déborde de 50 cm au plus. */
	bool Covers(const FVector& Point) const;
	/** Les mêmes hauteurs, pour la matière du sol ; nulle sans décor. `Place` : premier nœud en mètres, puis taille. */
	UTexture2D* Draw(FLinearColor& Place) const;

private:
	/** Premier nœud, en mètres, dans le repère du simulateur. */
	double Low[2] = {};
	uint32 Count[2] = {};
	TArray<float> Top;
};

/** Gouttes ou flocons autour de la caméra. Un calcul pur, sans effet sur le vol. */
struct FDroneFallField
{
	void Start(const DsWeather& Weather);
	int32 Num() const { return Places.Num(); }
	/** Vitesse de chute, ENU, en m/s. */
	const FVector& GetFall() const { return Fall; }
	/** `Air` : vent, ENU, en m/s. */
	void Move(const FVector& Air, double Seconds);
	/** Un trait par goutte, d'échelle nulle s'il est caché. `Seen` : vitesse des gouttes vues de la caméra, cm/s, repère d'Unreal. */
	void Draw(const FVector& Eye, const FVector& Ahead, const FVector& Seen, double CmPerPixel, const FDroneRoofs& Roofs, TArray<FTransform>& Out) const;

private:
	TArray<FVector> Places;
	FVector Fall = FVector::ZeroVector;
	FVector Drift = FVector::ZeroVector;
	double Thick = 0;
};

/** Pluie ou neige dans l'air, et gouttes sur l'objectif. */
UCLASS()
class ADroneFall : public AActor
{
	GENERATED_BODY()

public:
	ADroneFall();
	/** Dehors seulement, avant le vol. `Haze` : clarté de l'ambiance ; `Detail` : `FDronePilotOptions::Rain`. */
	void Show(const DsWeather& Weather, float Haze, int32 Detail = 3);
	virtual void Tick(float DeltaSeconds) override;

private:
	FDroneRoofs Roofs;
	FDroneFallField Field;
	TArray<FTransform> Drawn;
	/** Part de l'objectif mouillée quand il ne sèche plus, puis à cet instant. */
	double Soaked = 0, Wet = 0;
	/** Dernier instant dessiné. */
	double Last = -1;
	UPROPERTY()
	TObjectPtr<UInstancedStaticMeshComponent> Streaks;
	UPROPERTY()
	TObjectPtr<APostProcessVolume> Lens;
	UPROPERTY()
	TObjectPtr<UMaterialInstanceDynamic> Drops;
};

namespace DroneSim
{
/** « Pluie supposée : 5 mm/h. La pluie ne change pas le vol » ; vide par temps sec. */
FString FallText(const DsWeather& Weather, bool bEnglish);
}
