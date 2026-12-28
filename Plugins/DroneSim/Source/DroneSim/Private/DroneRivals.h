// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "GameFramework/Actor.h"

#include "DroneRivals.generated.h"

namespace DroneSim
{
/** À moins de 3 m, un adversaire laisse voir ce qu'il cache. */
float RivalOpacity(double DistanceCm);
FColor RivalColor(int32 Seat);
/** Un morceau d'adversaire, en cm : un trait aussi large qu'il est épais. `Shade` : 0 couleur de la place, 1 sombre, 2 blanc. */
struct FRivalPart
{
	FVector From, To;
	double Wide;
	int32 Shade;
};
/** Drone vu de tous les côtés : corps, batterie, caméra blanche à l'avant, bras, moteurs, hélices. Jamais plus large que `DiameterCm`. */
TArray<FRivalPart> RivalParts(double DiameterCm);
/** Fin de duel ou de course : le bouton du menu, puis ce qu'on y choisit. `bGamepad` : sinon, clavier. */
FString NextStep(bool bGamepad, bool bEnglish);
/** « Toi », ou le genre d'adversaire, son numéro et son niveau. */
FString SeatName(int32 Seat, uint32 Level, bool bEnglish);
/** Le niveau seul : « Ordinateur, moyen ». En duel, il n'y en a qu'un. */
FString RivalName(uint32 Level, bool bEnglish);
/** Ligne du classement : rang, nom, tour, puis écart ou temps ; un abandon et un temps faussé par la machine sont dits. */
FString SeatLine(const DsRace& Race, int32 Seat, bool bEnglish);
/** Nouvelle de course, courte : le journal garde le texte entier du simulateur. */
FString RaceNews(const DsEvent& Event, bool bEnglish);
/** Pourquoi la course est refusée, d'après `DS_ERROR_RACE_*` ; vide pour un autre code. */
FString RaceRefusal(int32 Code, bool bEnglish);
/** Places dans l'ordre du classement. */
TArray<int32> SeatOrder(const DsRace& Race);
}

/** Drones adverses, en traits : ni choc, ni ombre, ni son. Le simulateur donne leurs places. */
UCLASS()
class ADroneRivals : public AActor
{
	GENERATED_BODY()

public:
	ADroneRivals();
	/** À chaque image. Tous volent avec le drone du joueur, donc avec son diamètre. */
	void Follow(const DsRace& Race, double DiameterCm, const FVector& Eye, double CmPerPixel);
	/** Duel : l'adversaire, et un faisceau par touche encore montrée. `bGiven` : du joueur vers lui ; `bTaken` : l'inverse. */
	void Follow(const DsDuel& Duel, bool bGiven, bool bTaken, double DiameterCm, const FVector& Eye, double CmPerPixel);

private:
	/** Un drone de cette place, en traits. `Seat` : pour la couleur. */
	void Add(TArray<struct FBatchedLine>& Out, int32 Seat, const FTransform& Place, double DiameterCm, const FVector& Eye, double CmPerPixel) const;

	UPROPERTY()
	TObjectPtr<class ULineBatchComponent> Lines;
};
