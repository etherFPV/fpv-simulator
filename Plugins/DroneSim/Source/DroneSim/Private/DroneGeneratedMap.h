// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneGeneratedMap.generated.h"

/** Carte écrite par drone-map. Montre exactement la géométrie que le drone peut toucher. */
UCLASS()
class ADroneGeneratedMap : public AActor
{
	GENERATED_BODY()

public:
	ADroneGeneratedMap();
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

	/** Lit le paquet et construit le décor. En cas d'échec, GetError l'explique. */
	void Load(const FString& Folder);
	const FString& GetError() const { return Error; }
	/** Nul si le chargement a échoué. */
	const DsPackageView* GetView() const { return Package ? &View : nullptr; }

	/** Distance, en cm, entre un point et le triangle affiché le plus proche. */
	double DistanceToSurface(const FVector& Point) const;

private:
	void AddShape(const DsMesh& Mesh, uint32 Rank);
	void AddSpeedLines(const FBox& Ground);

	DsPackage* Package = nullptr;
	DsPackageView View = {};
	FString Error;
	/** Un par maillage du paquet, avec toutes ses copies. */
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> Shapes;
	/** Sommets affichés, trois par triangle, dans le repère de chaque maillage. */
	TArray<TArray<FVector>> Corners;
};

namespace DroneSim
{
/** Acteur solide posé à la main sur une carte générée : le parcours contrôlé ne le connaît pas. */
const AActor* FindAddedSolid(UWorld& World);
}
