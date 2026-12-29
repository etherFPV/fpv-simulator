// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLessons.h"
#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneLessonFlight.generated.h"

/** Une ligne de l'écran de vol, comme pour `ADroneOsd::Write`. */
struct FDroneLessonLine
{
	FString Text;
	float Y = 0;
	FColor Color = FColor::White;
	float Size = 0.8f;
};

namespace DroneSim
{
/** Coupe entre deux mots : une consigne peut avoir 200 caractères. */
TArray<FString> WrapText(const FString& Text, int32 Max);
/** Traits de la zone, en cm, repère d'Unreal : deux bouts par trait. Vide si l'étape n'en a pas. */
TArray<FVector> ZoneLines(const DsLessonZone& Zone);
/** Manches de gauche puis de droite, de -1 à 1, droite et haut positifs. `Channels` : en µs, ordre AETR. `Mode` : de 1 à 4 ; inconnu, comme 2. */
TStaticArray<FVector2D, 2> StickPlaces(const uint16 (&Channels)[16], uint32 Mode = 2);
/** Une forme simple d'une silhouette : centre depuis les pieds et taille, en cm. */
struct FPersonPart
{
	const TCHAR* Shape;
	FVector Center;
	FVector Size;
	FLinearColor Color;
};
/** Personne debout de 1,75 m, sans visage : jambes, buste, bras, tête. Couleurs neutres [supposé]. Mêmes tailles que le corps heurté par le drone, dans `drone-core/src/person.rs`. */
TArray<FPersonPart> PersonParts();
}

/** Chemin du dernier essai, en cm, repère d'Unreal. */
class FDroneLessonTrace
{
public:
	/** À chaque image. Un décollage efface l'essai d'avant. */
	void Add(bool bInFlying, const FVector& Place);
	/** Mesure de son coût : ce nombre de points, 25 cm entre deux, sur une spirale autour de `Middle`. */
	void Fill(int32 Count, const FVector& Middle);
	/** Vide pendant un essai : elle gênerait le pilote. */
	TConstArrayView<FVector> Shown() const { return bFlying ? TConstArrayView<FVector>() : Points; }

private:
	TArray<FVector> Points;
	bool bFlying = false;
};

/** Jusqu'à 4 000 traits : redessinés seulement si la trace ou la vue a changé. */
struct FDroneTraceView
{
	int32 Points = 0;
	FVector Eye = FVector::ZeroVector;
	double CmPerPixel = 0;
	/** Vrai s'il faut redessiner. L'épaisseur des traits suit la vue, à un mètre près. */
	bool Update(int32 InPoints, const FVector& InEye, double InCmPerPixel);
};

/** Leçon en cours : étape, zone et fin d'essai, lues dans le simulateur. */
class FDroneLessonFlight
{
public:
	/** Pour chaque événement, dans la même boucle que `poll_events` : le conseil est celui de ces événements. */
	void Handle(DsSession* Session, const DsEvent& Event);
	/** À chaque image, après les événements. */
	void Update(DsSession* Session, const DsGameState& Game, const DsSeatState& State);

	const FDroneLessonEnd* GetEnd() const { return End ? &*End : nullptr; }
	const DsLessonZone& GetZone() const { return Zone; }
	/** Personne simulée de la leçon : `center_m` est le point du sol où elle se tient. `DS_SHAPE_NONE` : aucune. */
	const DsLessonZone& GetPerson() const { return Person; }
	void FillTrace(int32 Count, const FVector& Middle) { Trace.Fill(Count, Middle); }
	TConstArrayView<FVector> GetTrace() const { return Trace.Shown(); }
	/** Lignes centrées, de haut en bas. `Refused` : texte de `lesson_refused`, ou vide. */
	TArray<FDroneLessonLine> Lines(const FString& Refused, bool bEnglish) const;
	/** Distance au sol jusqu'à la personne, en mètres entiers, jamais arrondie vers le haut : « 30 » veut dire 30 au moins. Vide sans personne. */
	FString PersonLine(const double (&Place)[3], bool bEnglish) const;

private:
	/** Conseil des événements qu'on vient de lire. */
	void ReadAdvice(DsSession* Session);
	friend class FDroneSimLessonLanguageTest;
	friend class FDroneSimLessonPersonTest;
	TOptional<FDroneLessonEnd> End;
	DsLessonZone Zone = {};
	DsLessonZone Person = {};
	FDroneLessonTrace Trace;
	FString StepFr, StepEn;
	/** Rang de l'étape dont le texte et `Zone` sont lus ; ils ne changent qu'avec elle. */
	TOptional<uint32> Read;
	uint32 Steps = 0;
	bool bFlying = false, bWrongFlight = false, bLandFirst = false, bAngleNow = false;
};

/**
 * Bulle ou zone à atteindre, et chemin du dernier essai, en traits : ni choc, ni ombre, ni son.
 * Dans une leçon qui en déclare une, la silhouette d'une personne ; le choc avec elle est calculé par la physique, pas ici.
 */
UCLASS()
class ADroneLessonZone : public AActor
{
	GENERATED_BODY()

public:
	ADroneLessonZone();
	/** À chaque image. */
	void Follow(const FDroneLessonFlight& Lesson, const FVector& Eye, double CmPerPixel);

private:
	UPROPERTY()
	TObjectPtr<class ULineBatchComponent> Lines;
	UPROPERTY()
	TObjectPtr<class ULineBatchComponent> TraceLines;
	UPROPERTY()
	TArray<TObjectPtr<class UStaticMeshComponent>> Body;
	FDroneTraceView View;
};
