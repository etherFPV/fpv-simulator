// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneMap.h"

#include "Components/InstancedStaticMeshComponent.h"
#include "Components/StaticMeshComponent.h"
#include "DroneGeneratedMap.h"
#include "DroneSimConvert.h"
#include "DroneSimLibrary.h"
#include "DroneSimTexts.h"
#include "DroneTestOptions.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerStart.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/Paths.h"
#include "StaticMeshAttributes.h"

const FName DroneSim::CollisionTag(TEXT("DroneCollision"));
const FName DroneSim::CableTag(TEXT("DroneCable"));

namespace
{
UStaticMesh* Shape(const TCHAR* Name)
{
	return LoadObject<UStaticMesh>(nullptr, *FString::Printf(TEXT("/Engine/BasicShapes/%s.%s"), Name, Name));
}
}

void DroneSim::Paint(UMeshComponent& Component, const FLinearColor& Color)
{
	UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));
	UMaterialInstanceDynamic* Material = UMaterialInstanceDynamic::Create(Base, &Component);
	Material->SetVectorParameterValue(TEXT("Color"), Color);
	Component.SetMaterial(0, Material);
}

ADroneGate::ADroneGate()
{
	RootComponent = CreateDefaultSubobject<USceneComponent>(TEXT("Centre"));
	Tags.Add(DroneSim::CollisionTag);
	for (int32 i = 0; i < 4; ++i)
	{
		UStaticMeshComponent* Bar = CreateDefaultSubobject<UStaticMeshComponent>(*FString::Printf(TEXT("Barre%d"), i));
		Bar->SetupAttachment(RootComponent);
		Bars.Add(Bar);
	}
}

void ADroneGate::OnConstruction(const FTransform& Transform)
{
	Super::OnConstruction(Transform);
	constexpr double Bar = 10;
	const double W = 100 * WidthMetres, H = 100 * HeightMetres;
	const FVector Centers[] = { { 0, 0, (H + Bar) / 2 }, { 0, 0, -(H + Bar) / 2 }, { 0, (W + Bar) / 2, 0 }, { 0, -(W + Bar) / 2, 0 } };
	const FVector Sizes[] = { { Bar, W + 2 * Bar, Bar }, { Bar, W + 2 * Bar, Bar }, { Bar, Bar, H }, { Bar, Bar, H } };
	for (int32 i = 0; i < Bars.Num(); ++i)
	{
		Bars[i]->SetStaticMesh(Shape(TEXT("Cube")));
		Bars[i]->SetRelativeLocation(Centers[i]);
		Bars[i]->SetRelativeScale3D(Sizes[i] / 100);
		DroneSim::Paint(*Bars[i], FLinearColor(1, 0.25f, 0));
	}
}

void DroneSim::BuildTestField(UWorld& World)
{
	auto Add = [&World](const TCHAR* Name, const FTransform& At, const FLinearColor& Color, FName Tag)
	{
		auto* Actor = World.SpawnActor<AStaticMeshActor>();
		Actor->SetMobility(EComponentMobility::Movable);
		Actor->GetStaticMeshComponent()->SetStaticMesh(Shape(Name));
		Actor->SetActorTransform(At);
		Paint(*Actor->GetStaticMeshComponent(), Color);
		if (Tag.IsNone())
		{
			// Visible seulement : ni le drone ni la recherche du sol ne doivent le toucher.
			Actor->GetStaticMeshComponent()->SetCollisionProfileName(UCollisionProfile::NoCollision_ProfileName);
		}
		else
		{
			Actor->Tags.Add(Tag);
		}
	};
	// Pavé : centre et dimensions en mètres, dans le repère d'Unreal.
	auto Box = [&Add](const FVector& Center, const FVector& Size, double Yaw, const FLinearColor& Color, FName Tag = CollisionTag)
	{
		Add(TEXT("Cube"), FTransform(FRotator(0, Yaw, 0), 100 * Center, Size), Color, Tag);
	};
	auto Cable = [&Add](const FVector& A, const FVector& B, double Radius, const FLinearColor& Color)
	{
		const FQuat Turn = FQuat::FindBetweenVectors(FVector::UpVector, B - A);
		Add(TEXT("Cylinder"), FTransform(Turn, 50 * (A + B), FVector(2 * Radius, 2 * Radius, (B - A).Size())), Color, CableTag);
	};
	const FLinearColor Grass(0.10f, 0.16f, 0.07f), Line(0.45f, 0.45f, 0.40f), Concrete(0.35f, 0.33f, 0.30f), Steel(0.15f, 0.16f, 0.18f);

	Box({ 0, 0, -0.5 }, { 400, 400, 1 }, 0, Grass);
	// Repères de vitesse tous les 10 m, épais de 4 mm : trop peu pour gêner le drone.
	for (int32 i = -10; i <= 10; ++i)
	{
		Box({ 10.0 * i, 0, 0 }, { 0.15, 200, 0.008 }, 0, Line, NAME_None);
		Box({ 0, 10.0 * i, 0 }, { 200, 0.15, 0.008 }, 0, Line, NAME_None);
	}
	// Murs : un droit au bout de l'axe de départ, un en biais, un passage étroit.
	Box({ 30, 0, 2 }, { 0.3, 12, 4 }, 0, Concrete);
	Box({ 18, -16, 1.5 }, { 0.3, 8, 3 }, 35, Concrete);
	Box({ -12, 9, 2 }, { 6, 0.3, 4 }, 0, Concrete);
	Box({ -12, 11, 2 }, { 6, 0.3, 4 }, 0, Concrete);
	// Poteaux et câbles de 1 à 3 cm.
	const FVector Poles[] = { { 8, 10, 0 }, { 22, 12, 0 }, { 36, 14, 0 } };
	for (const FVector& P : Poles)
	{
		Cable(P, P + FVector(0, 0, 6), 0.08, Steel);
	}
	for (int32 i = 0; i < 2; ++i)
	{
		for (const TPair<double, double>& C : { TPair<double, double>(5.8, 0.015), TPair<double, double>(5.0, 0.005) })
		{
			Cable(Poles[i] + FVector(0, 0, C.Key), Poles[i + 1] + FVector(0, 0, C.Key), C.Value, Steel);
		}
	}
	// Tour : tout droit, virage à droite, retour.
	struct FPlace
	{
		FVector At;
		double Yaw;
	};
	const FPlace Gates[] = { { { 10, 0, 1.5 }, 0 }, { { 24, 8, 2 }, 60 }, { { 14, 24, 1.5 }, 180 }, { { -4, 14, 3 }, -120 } };
	for (int32 i = 0; i < UE_ARRAY_COUNT(Gates); ++i)
	{
		const FTransform At(FRotator(0, Gates[i].Yaw, 0), 100 * Gates[i].At);
		auto* Gate = World.SpawnActorDeferred<ADroneGate>(ADroneGate::StaticClass(), At);
		Gate->Order = i;
		Gate->FinishSpawning(At);
	}
	// La carte vide d'Unreal a déjà un point de départ, placé ailleurs.
	for (TActorIterator<APlayerStart> It(&World); It; ++It)
	{
		It->Destroy();
	}
	// Sans ajustement : Unreal écarterait ce point du sol.
	FActorSpawnParameters Exact;
	Exact.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	// Option de mise au point : écart latéral du départ, en mètres.
	double Aside = 0;
	DRONE_TEST_VALUE("DroneDepartY=", Aside);
	World.SpawnActor<APlayerStart>(FVector(0, 100 * Aside, 100), FRotator::ZeroRotator, Exact);
}

namespace
{
/** Tableaux gardés en vie le temps de l'écriture. */
struct FMeshData
{
	TArray<ANSICHAR> Name;
	TArray<FVector3f> Vertices;
	TArray<uint32> Triangles;
};

TArray<ANSICHAR> Utf8(const FString& Text)
{
	const FTCHARToUTF8 Bytes(*Text);
	TArray<ANSICHAR> Out(reinterpret_cast<const ANSICHAR*>(Bytes.Get()), Bytes.Length());
	Out.Add(0);
	return Out;
}

/** Maillage source, pas la version simplifiée affichée. L'échelle, souvent inégale, est appliquée ici. */
bool ReadMesh(const UStaticMesh& Mesh, const FVector& Scale, FMeshData& Out)
{
#if WITH_EDITORONLY_DATA
	FMeshDescription Description;
	if (!Mesh.CloneMeshDescription(0, Description))
	{
		return false;
	}
	const auto Positions = FStaticMeshConstAttributes(Description).GetVertexPositions();
	TMap<FVertexID, uint32> Ranks;
	for (const FVertexID Vertex : Description.Vertices().GetElementIDs())
	{
		double P[3];
		DroneSim::ToMetres(FVector(Positions[Vertex]) * Scale, P);
		Ranks.Add(Vertex, Out.Vertices.Add(FVector3f(P[0], P[1], P[2])));
	}
	// Unreal enroule dans l'autre sens que le simulateur et la réflexion retourne le sens une fois :
	// les deux s'annulent. Une échelle négative le retourne encore.
	const bool bFlip = Scale.X * Scale.Y * Scale.Z < 0;
	for (const FTriangleID Triangle : Description.Triangles().GetElementIDs())
	{
		const TArrayView<const FVertexID> V = Description.GetTriangleVertices(Triangle);
		Out.Triangles.Append({ Ranks[V[0]], Ranks[V[bFlip ? 2 : 1]], Ranks[V[bFlip ? 1 : 2]] });
	}
	return Out.Triangles.Num() > 0;
#else
	return false;
#endif
}
}

/** Volume signé d'un maillage fermé : positif si ses triangles sont antihoraires vus du dehors. */
double DroneSimSignedVolume(const UStaticMesh& Mesh, const FVector& Scale)
{
	FMeshData Data;
	double Volume = 0;
	if (ReadMesh(Mesh, Scale, Data))
	{
		for (int32 i = 0; i < Data.Triangles.Num(); i += 3)
		{
			const FVector A(Data.Vertices[Data.Triangles[i]]), B(Data.Vertices[Data.Triangles[i + 1]]), C(Data.Vertices[Data.Triangles[i + 2]]);
			// Produit mixte calculé sur les coordonnées du simulateur, repère direct.
			Volume += A.Dot(B.Cross(C)) / 6;
		}
	}
	return Volume;
}

bool DroneSim::ExportMap(UWorld& World, const FString& Folder, FString& Error)
{
	const DsApi* Simulator = Api();
	if (!Simulator)
	{
		Error = LoadError();
		return false;
	}
	if (World.IsPartitionedWorld())
	{
		// Seules les cellules chargées seraient exportées : le drone traverserait les autres.
		Error = Said(TEXT("export.cellules"), IsEnglish());
		return false;
	}
	TArray<FMeshData> Data;
	TMap<TPair<const UStaticMesh*, FVector>, uint32> Known;
	TArray<DsInstance> Instances;
	TArray<DsCapsule> Capsules;
	TArray<ADroneGate*> Gates;
	uint64 ObjectId = 0;
	const APlayerStart* Start = nullptr;
	for (TActorIterator<AActor> It(&World); It; ++It)
	{
		AActor& Actor = **It;
		if (const auto* Found = Cast<APlayerStart>(&Actor))
		{
			Start = Start ? Start : Found;
		}
		if (auto* Gate = Cast<ADroneGate>(&Actor))
		{
			Gates.Add(Gate);
		}
		const bool bCable = Actor.ActorHasTag(CableTag);
		if (!bCable && !Actor.ActorHasTag(CollisionTag))
		{
			continue;
		}
		++ObjectId;
		TInlineComponentArray<UStaticMeshComponent*> Components(&Actor);
		for (const UStaticMeshComponent* Component : Components)
		{
			const UStaticMesh* Mesh = Component->GetStaticMesh();
			if (!Mesh)
			{
				continue;
			}
			TArray<FTransform> Places;
			if (const auto* Many = Cast<UInstancedStaticMeshComponent>(Component))
			{
				for (int32 i = 0; i < Many->GetInstanceCount(); ++i)
				{
					Many->GetInstanceTransform(i, Places.AddDefaulted_GetRef(), true);
				}
			}
			else
			{
				Places.Add(Component->GetComponentTransform());
			}
			for (const FTransform& Place : Places)
			{
				if (bCable)
				{
					const FBox Box = Mesh->GetBoundingBox();
					const FVector Middle = Box.GetCenter();
					const double Radius = Box.GetExtent().X * FMath::Abs(Place.GetScale3D().X) / 100;
					DsCapsule Capsule = {};
					ToMetres(Place.TransformPosition(FVector(Middle.X, Middle.Y, Box.Min.Z)), Capsule.ends_m[0]);
					ToMetres(Place.TransformPosition(FVector(Middle.X, Middle.Y, Box.Max.Z)), Capsule.ends_m[1]);
					Capsule.radius_m = Radius;
					Capsule.object_id = ObjectId;
					Capsules.Add(Capsule);
					continue;
				}
				const TPair<const UStaticMesh*, FVector> Key(Mesh, Place.GetScale3D());
				const uint32* Rank = Known.Find(Key);
				if (!Rank)
				{
					FMeshData& New = Data.AddDefaulted_GetRef();
					New.Name = Utf8(FString::Printf(TEXT("%s (%s)"), *Actor.GetName(), *Mesh->GetName()));
					if (!ReadMesh(*Mesh, Key.Value, New))
					{
						Error = Said(TEXT("export.maillage"), IsEnglish(), { { TEXT("nom"), Mesh->GetPathName() } });
						return false;
					}
					Rank = &Known.Add(Key, Data.Num() - 1);
				}
				DsInstance Instance = {};
				Instance.object_id = ObjectId;
				ToMetres(Place.GetLocation(), Instance.position_m);
				ToWxyz(Place.GetRotation(), Instance.rotation_wxyz);
				Instance.scale = 1;
				Instance.mesh = *Rank;
				Instances.Add(Instance);
			}
		}
	}
	if (!Start)
	{
		Error = Said(TEXT("export.depart"), IsEnglish());
		return false;
	}

	// Les tableaux ne bougent plus : leurs adresses peuvent être données.
	TArray<DsMesh> Meshes;
	for (const FMeshData& M : Data)
	{
		Meshes.Add({ M.Name.GetData(), &M.Vertices.GetData()->X, M.Triangles.GetData(), uint32(M.Vertices.Num()), uint32(M.Triangles.Num() / 3), 0, 0 });
	}
	Gates.Sort([](const ADroneGate& A, const ADroneGate& B) { return A.Order < B.Order; });
	TArray<TArray<ANSICHAR>> Names;
	for (const ADroneGate* Gate : Gates)
	{
		Names.Add(Utf8(FString::Printf(TEXT("portique-%d"), Gate->Order)));
	}
	TArray<DsGate> OutGates;
	TArray<DsPass> Passes;
	for (int32 i = 0; i < Gates.Num(); ++i)
	{
		const FRotator Turn = Gates[i]->GetActorRotation();
		DsGate Gate = {};
		Gate.id = Names[i].GetData();
		ToMetres(Gates[i]->GetActorLocation(), Gate.center_m);
		Gate.azimuth_deg = ToAzimuth(Turn.Yaw);
		Gate.tilt_deg = Turn.Pitch;
		Gate.width_m = Gates[i]->WidthMetres;
		Gate.height_m = Gates[i]->HeightMetres;
		Gate.kind = DS_GATE;
		OutGates.Add(Gate);
		Passes.Add({ uint32(i), 1 });
	}
	const DsMaterial Material = { 0.3, 0.5 };
	DsMap Map = {};
	Map.materials = &Material;
	Map.material_count = 1;
	Map.meshes = Meshes.GetData();
	Map.mesh_count = Meshes.Num();
	Map.instances = Instances.GetData();
	Map.instance_count = Instances.Num();
	Map.capsules = Capsules.GetData();
	Map.capsule_count = Capsules.Num();
	Map.gates = OutGates.GetData();
	Map.gate_count = OutGates.Num();
	Map.passes = Passes.GetData();
	Map.pass_count = Passes.Num();
	// Un Player Start se place à hauteur d'homme : le drone, lui, part du sol en dessous.
	FHitResult Floor;
	const FVector Above = Start->GetActorLocation();
	FCollisionQueryParams Ignore(NAME_None, false, Start);
	if (!World.LineTraceSingleByObjectType(Floor, Above, Above - FVector(0, 0, 1000), FCollisionObjectQueryParams::AllObjects, Ignore))
	{
		Error = Said(TEXT("export.sol"), IsEnglish());
		return false;
	}
	UE_LOG(LogDroneSim, Display, TEXT("Départ : %s, sur %s"), *Floor.ImpactPoint.ToString(), *GetNameSafe(Floor.GetActor()));
	ToMetres(Floor.ImpactPoint, Map.start_m);
	Map.start_azimuth_deg = ToAzimuth(Start->GetActorRotation().Yaw);
	Map.laps = 3;

	IFileManager::Get().MakeDirectory(*Folder, true);
	char Why[512] = {};
	const int32 Code = Simulator->write_map(&Map, TCHAR_TO_UTF8(*(Folder / TEXT("decor.dscol"))), TCHAR_TO_UTF8(*(Folder / TEXT("course.json"))), Why, sizeof(Why));
	UE_LOG(LogDroneSim, Display, TEXT("Carte : %d maillages, %d objets posés, %d câbles, %d portiques. %s"), Meshes.Num(), Instances.Num(), Capsules.Num(), OutGates.Num(), UTF8_TO_TCHAR(Why));
	if (Code != DS_OK)
	{
		Error = Said(TEXT("export.simulateur"), IsEnglish());
	}
	return Code == DS_OK;
}

double DroneSim::DistanceToSurface(UWorld& World, const FVector& Point)
{
	if (const TActorIterator<ADroneGeneratedMap> Generated(&World); Generated)
	{
		return Generated->DistanceToSurface(Point);
	}
	double Best = UE_DOUBLE_BIG_NUMBER;
	for (TActorIterator<AActor> It(&World); It; ++It)
	{
		if (!It->ActorHasTag(CollisionTag) && !It->ActorHasTag(CableTag))
		{
			continue;
		}
		TInlineComponentArray<UStaticMeshComponent*> Components(*It);
		for (const UStaticMeshComponent* Component : Components)
		{
			FVector Nearest;
			const double Distance = Component->GetClosestPointOnCollision(Point, Nearest);
			if (Distance >= 0)
			{
				Best = FMath::Min(Best, Distance);
			}
		}
	}
	return Best;
}

static FAutoConsoleCommandWithWorldAndArgs GExportCommand(TEXT("DroneSim.Exporter"),
	TEXT("Écrit le décor et le parcours du niveau ouvert. Argument : dossier"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		FString Error;
		const FString Folder = Args.Num() ? Args[0] : FPaths::ProjectSavedDir() / TEXT("DroneSim/carte");
		if (World && !DroneSim::ExportMap(*World, FPaths::ConvertRelativePathToFull(Folder), Error))
		{
			UE_LOG(LogDroneSim, Error, TEXT("Export refusé : %s"), *Error);
		}
	}));
