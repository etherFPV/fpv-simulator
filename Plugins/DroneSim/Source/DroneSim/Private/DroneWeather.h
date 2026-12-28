// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneWeather.generated.h"

class ADirectionalLight;
class UStaticMeshComponent;

/** Ce que le pilote voit du temps : soleil, brume, manche à air et drapeaux. Le vent montré est celui de la physique. */
UCLASS()
class ADroneWeather : public AActor
{
	GENERATED_BODY()

public:
	ADroneWeather();
	/** Avant le vol. Dans une maison, ni soleil, ni brume, ni repère. `Haze` : clarté de la brume dans cette ambiance. */
	void Show(const DsWeather& Weather, ADirectionalLight& Sun, bool bIndoors, float Haze = 1);
	virtual void Tick(float DeltaSeconds) override;

private:
	/** Toile faite de bandes : une manche à air, ou un drapeau. */
	struct FCloth
	{
		FVector Top = FVector::ZeroVector;
		bool bFlag = false;
		TArray<TObjectPtr<UStaticMeshComponent>> Bands;
		/** Vent suivi avec un léger retard, ENU, m/s. */
		FVector Wind = FVector::ZeroVector;
	};
	UStaticMeshComponent* Add(const TCHAR* Shape, const FLinearColor& Color);
	/** Près du départ, hors du parcours et loin des murs. */
	void Plant(const FVector& Start, double Heading);

	TArray<FCloth> Cloths;
	bool bMarks = false;
	bool bPlanted = false;
};

namespace DroneSim
{
/** Sens où va le vent, pour l'axe X d'un objet, baissé de `Droop` degrés. `Wind` : ENU, m/s. */
FRotator WindTurn(const FVector& Wind, double Droop);
/** Sens de la lumière d'un soleil vu à cet azimut, depuis le nord, sens horaire. */
FRotator SunTurn(double ElevationDeg, double AzimuthDeg);
/** Réglage de la brume d'Unreal pour qu'il reste 5 % du contraste à cette distance : définition de la visibilité. */
double FogDensity(double VisibilityMetres);
/** La météo montre une brume : visibilité courte, et brume non coupée. */
bool HasFog(const DsWeather& Weather);
/** « Vent 6 m/s de l'ouest-sud-ouest, rafales vers 9 ». */
FString WindText(const DsWeather& Weather, bool bEnglish);
}
