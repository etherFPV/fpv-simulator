// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "GameFramework/Actor.h"

#include "DroneMap.generated.h"

class UStaticMeshComponent;

/** Portique carré. L'origine est au centre de l'ouverture, le passage se fait vers X. */
UCLASS()
class ADroneGate : public AActor
{
	GENERATED_BODY()

public:
	ADroneGate();
	virtual void OnConstruction(const FTransform& Transform) override;

	UPROPERTY(EditAnywhere, Category = "Portique", meta = (ClampMin = 0.3))
	double WidthMetres = 2;

	UPROPERTY(EditAnywhere, Category = "Portique", meta = (ClampMin = 0.3))
	double HeightMetres = 2;

	/** Rang du passage dans le tour, à partir de 0. */
	UPROPERTY(EditAnywhere, Category = "Portique", meta = (ClampMin = 0))
	int32 Order = 0;

private:
	UPROPERTY()
	TArray<TObjectPtr<UStaticMeshComponent>> Bars;
};

namespace DroneSim
{
/** Marque des acteurs dont les maillages arrêtent le drone. */
extern const FName CollisionTag;
/** Marque des cylindres exportés comme câbles ou poteaux : axe Z, rayon et longueur de l'acteur. */
extern const FName CableTag;

struct FExportedMap
{
	TArray<uint8> Scene;
	TArray<uint8> Course;
};

/** Couleur unie. */
void Paint(class UMeshComponent& Component, const FLinearColor& Color);

/** Construit le terrain de test par le code : aucun fichier de carte. */
void BuildTestField(UWorld& World);

/** Écrit decor.dscol et course.json dans Folder. Faux, avec une explication, en cas de refus. */
bool ExportMap(UWorld& World, const FString& Folder, FString& Error);

/** Distance, en cm, entre un point et la surface visible la plus proche parmi les acteurs exportés. */
double DistanceToSurface(UWorld& World, const FVector& Point);
}
