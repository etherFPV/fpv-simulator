// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLamps.h"
#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneGeneratedMap.generated.h"

/** Paquet lu et contrôlé, pas encore dessiné. À fermer s'il ne sert pas. */
struct FDroneReadMap
{
	DsPackage* Package = nullptr;
	FString Error;

	/** `Choice` : identifiant du catalogue, court ou complet, ou chemin absolu d'un paquet local. Attend le disque ; tout thread, tant que le catalogue reste ouvert. */
	static FDroneReadMap Read(const FString& Choice, const DsCatalog* Catalog);
	void Close();
};

/** Carte écrite par drone-map. Montre la géométrie que le drone peut toucher ; un modèle 3D la remplace à moins de 5 cm. */
UCLASS()
class ADroneGeneratedMap : public AActor
{
	GENERATED_BODY()

public:
	ADroneGeneratedMap();
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

	/** Construit le décor d'une carte lue, et la garde. En cas d'échec, GetError l'explique. */
	void Build(const FDroneReadMap& Read);
	/** Matières en aplats, à choisir avant Build. Sans elles, les matières réalistes. */
	bool bManga = false;
	/** Teinte du sol d'un autre monde, à choisir avant Build. Vide : celle de la carte. */
	TOptional<FLinearColor> WorldGround;
	void Load(const FString& Choice, const DsCatalog* Catalog) { Build(FDroneReadMap::Read(Choice, Catalog)); }
	const FString& GetError() const { return Error; }
	/** Nul si le chargement a échoué. */
	const DsPackageView* GetView() const { return Package ? &View : nullptr; }
	const DsPackage* GetPackage() const { return Package; }
	/** La nuit : même forme, autre matière sur les portiques. */
	void LightGates(class UMaterialInterface& Glow);
	/** Une lampe posée dans la carte. */
	struct FLamp
	{
		/** 20 cm dessous. */
		FVector Under;
		/** Sa plus grande face, en m². */
		double Area = 0;
	};
	const TArray<FLamp>& GetLamps() const { return LampSpots; }
	/** La nuit, dehors : les lampes luisent. Ne les éclaire pas. */
	void LightLamps(class UMaterialInterface& Glow);
	/** Sol plus sombre et plus lisse, sauf sous ces toits. Rend le nombre de morceaux mouillés. */
	int32 WetGround(const struct FDroneRoofs& Roofs);

	/** Distance, en cm, entre un point et la surface la plus proche, câbles affichés compris. Pour un modèle 3D : sa forme simple. */
	double DistanceToSurface(const FVector& Point) const;
	bool IsCable(uint64 ObjectId) const;
	/** Boîte du décor et du parcours, sans le sol. */
	const FBox& GetSceneryBox() const { return Scenery; }
	/** Vrai si le départ et les lampes sont dans une maison fermée : ni ciel ni soleil n'y entrent. */
	bool IsIndoors() const { return bIndoors; }
	/** Maison de plus de huit lampes : les lumières suivent le drone. */
	virtual void Tick(float DeltaSeconds) override;
	/** Prolonge le sol jusqu'à l'horizon, dehors, sans collision. Rend la matière du lointain, à teinter ; nul sans décor installé. */
	class UMaterialInstanceDynamic* AddHorizon();
	/** Selon `DroneSim.Horizon` et la carte : une forêt cache déjà le sien. */
	bool WantsHorizon() const;
	/** Départ, puis portiques dans l'ordre du parcours, en mètres. */
	TArray<FVector> GetRoute() const;

	/** Vrai si la carte a des arbres. */
	bool IsForest() const { return bForest; }
	/** Un arbre au sommet de chaque tronc debout : une image, que rien ne touche. `Tops` : place des troncs solides au-dessus, par modèle ;
	 * s'il y en a, eux seuls ont un arbre, sinon il est tiré au hasard. Rend un bit par modèle affiché. */
	uint32 AddTrees(const TArray<FTransform>& Trunks, const TMap<uint32, TArray<FTransform>>& Tops = {});
	/** Pose ces arbres en image, sans choc, une liste par modèle. */
	void PlantEdge(const TCHAR* Name, const TArray<TArray<FTransform>>& Places);

private:
	/** Lisière entre ces deux distances de la carte, en cm, si elle a une forêt. */
	void AddEdge(const TCHAR* Name, double Near, double Far);
	void AddShape(const DsMesh& Mesh, uint32 Rank);
	/** Forme d'un maillage. `Points` : ses coins, trois par triangle. `Normals` : une par sommet, ou vide pour des arêtes franches. */
	class UStaticMesh* MakeAsset(const DsMesh& Mesh, TArray<FVector>& Points, const TArray<FVector>& Normals);
	/** Prolongement du sol, sans collision ni ombre portée. */
	class UStaticMeshComponent* AddGround(const TCHAR* Name, const TArray<FVector>& Points, int32 Around, const TArray<FVector>& Normals);
	void AddCables(const DsMap& Map);
	void AddSpeedLines(const FBox& Ground);
	void AddLamp(const FVector& Under);
	/** Maison : plafonniers et fenêtres luisent, et chaque fenêtre a son châssis. */
	void LightHouse();
	bool FindIndoors() const;
	bool HitsPlaster(const FVector& From, const FVector& Way) const;

	DsPackage* Package = nullptr;
	DsPackageView View = {};
	FString Error;
	/** Vrai tant qu'aucun sol n'a d'image. */
	bool bPlainGround = true;
	/** Des arbres : le sol est celui d'un sous-bois. */
	bool bForest = false;
	/** Place de chaque arbre debout. */
	TArray<FVector2D> TrunkSpots;
	FBox Scenery = FBox(ForceInit);
	bool bIndoors = false;
	TArray<FLamp> LampSpots;
	/** Maison fermée : une lumière franche et une douce par place, partagées. */
	FDroneLampShare LampShare;
	UPROPERTY()
	TArray<TObjectPtr<class UPointLightComponent>> Bulbs;
	UPROPERTY()
	TArray<TObjectPtr<class UPointLightComponent>> Softs;
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> LampParts;
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> GlassParts;
	/** Un par maillage du paquet, avec toutes ses copies. */
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> Shapes;
	/** Câbles et poteaux affichés, puis leurs bouts. */
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> Cylinders;
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> Balls;
	/** Sol de la carte et son prolongement. */
	UPROPERTY()
	TArray<TObjectPtr<class UMeshComponent>> GroundParts;
	/** Formes, barres et bouts des portiques. */
	UPROPERTY()
	TArray<TObjectPtr<class UInstancedStaticMeshComponent>> GateParts;
	/** Vrai pour les maillages affichés par un modèle 3D. */
	TArray<bool> Models;
	/** Sommets de la forme simple, trois par triangle, dans le repère de chaque maillage. */
	TArray<TArray<FVector>> Corners;
};

namespace DroneSim
{
/** Arbres à plus de `Near` et moins de `Far` cm de la carte, un par carré de côté `Step`, une liste par modèle. */
TArray<TArray<FTransform>> EdgeTrees(const FBox2D& Map, double Step, double Near, double Far);
/** Place d'un point dans l'image d'une surface, en mètres. Le haut de l'image reste en haut des murs. */
struct FSurfaceAxes
{
	explicit FSurfaceAxes(const FVector& Normal);
	FVector2f At(const FVector& Centimetres) const { return FVector2f(U.Dot(Centimetres) / 100, V.Dot(Centimetres) / 100); }
	FVector U, V;
};
/** Acteur solide posé à la main sur une carte générée : le parcours contrôlé ne le connaît pas. */
const AActor* FindAddedSolid(UWorld& World);
}
