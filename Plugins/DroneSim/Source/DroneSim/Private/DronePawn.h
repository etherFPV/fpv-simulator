// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneLatency.h"
#include "DroneLessonPilot.h"
#include "DroneRenderTest.h"
#include "DroneSimLibrary.h"
#include "GameFramework/GameModeBase.h"
#include "GameFramework/HUD.h"
#include "GameFramework/Pawn.h"

#include "DronePawn.generated.h"

class UCameraComponent;
class UDroneSoundComponent;
class UDroneSimSubsystem;

/** Drone affiché : suit la simulation, sans physique Unreal. Porte la caméra FPV. */
UCLASS()
class ADronePawn : public APawn
{
	GENERATED_BODY()

public:
	ADronePawn();
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;
	virtual void Tick(float DeltaSeconds) override;

	/** Au départ, désarmé au clavier. */
	void Respawn(UDroneSimSubsystem& Sim);

	virtual void CalcCamera(float DeltaTime, FMinimalViewInfo& OutResult) override;

	/** Rien n'est dessiné plus près. Assez petit pour ne jamais voir derrière un mur touché. */
	static constexpr float NearPlaneCm = 0.5f;

private:
	void ReadKeyboard(UDroneSimSubsystem& Sim, float DeltaSeconds);
	void FlyDemo(UDroneSimSubsystem& Sim);
	void ShowGhost(UDroneSimSubsystem& Sim);
	/** Dans DroneVersus.cpp, comme DrawVersus. */
	void ShowRivals(UDroneSimSubsystem& Sim, const FVector& Eye, double CmPerPixel);
	/** Vrai si l'interrupteur doit être levé. */
	bool PlayRestart(UDroneSimSubsystem& Sim);
	/** Essai de reprise : après la chute, désarmer, retourner, réparer, réarmer. Rend la position de l'interrupteur. */
	bool PlayRecover(UDroneSimSubsystem& Sim);
	/** Manches vers le prochain point du parcours, dans une maison ou contre le vent. */
	void FollowRoute(const DsSeatState& State, double& Roll, double& Pitch, double& Height);

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY()
	TObjectPtr<UDroneSoundComponent> Sound;

	/** Seulement pendant une course qui a un fantôme à montrer. */
	UPROPERTY()
	TObjectPtr<class ADroneGhost> Ghost;

	/** Vol d'essai de la leçon 2, dans DroneLessonDemo.cpp : réussite, départ par l'interrupteur, gaz agités, conseil. Rend les gaz à ajouter, en µs. */
	double PlayLesson(UDroneSimSubsystem& Sim);
	/** Leçons 1, 3, 4 et 5 : remplace les manches par ceux du pilote d'essai. */
	void SteerLesson(const UDroneSimSubsystem& Sim, uint16 (&Channels)[16]);
	/** Option -DroneTracePoints= : images avec et sans une longue trace, en alternance. Vrai à la fin. */
	bool MeasureTrace(UDroneSimSubsystem& Sim, double Since);
	/** Vol d'essai du duel, dans DroneDuelDemo.cpp : chasse l'adversaire, puis se pose et ne bouge plus. Une image par situation. */
	void PlayDuel(UDroneSimSubsystem& Sim, const struct DsDuel& Duel);
	TSet<FString> DuelPhotos;
	double DuelPhotoTime = 0, DuelEndTime = 0;
	int32 LessonNumber = 2;
	DroneSim::FLessonPilot LessonPilot;
	/** Sans, puis avec la trace, en ms. */
	TArray<double> TraceFrames[2], TraceGpu[2];
	int32 TraceWindow = -1;
	enum class ELessonDemo : uint8 { First, Passed, Back, Second, Advice } LessonDemo = ELessonDemo::First;
	double LessonTime = 0;
	bool bLessonPhoto = false;

	/** Seulement pendant une leçon. */
	UPROPERTY()
	TObjectPtr<class ADroneLessonZone> LessonZone;

	/** Seulement pendant une course ou un duel contre l'ordinateur. */
	UPROPERTY()
	TObjectPtr<class ADroneRivals> Rivals;

	/** Portique attendu quand l'écart avec le fantôme a été noté. */
	uint32 GhostGate = MAX_uint32;
	int32 Frames = 0;
	double Throttle = 0;
	bool bArmed = false;
	bool bDemo = false;
	double DemoTime = 0;
	/** Gaz ajoutés peu à peu pour tenir l'altitude avec n'importe quel drone. */
	double DemoTrim = 0;
	/** Points à suivre dans une maison ou contre le vent ; vide sinon. */
	TArray<FVector> Route;
	double RouteSpeed = 1.2;
	/** Manches ajoutés peu à peu contre le vent, ENU. */
	FVector AgainstWind = FVector::ZeroVector;
	int32 NextPoint = 0;
	bool bRouteDone = false;
	int32 Photos = 0;
	bool bCaptured = false;
	double DemoEnd = 0;
	/** Altitude du départ, chocs déjà vus, et premier choc en vol : contre le décor, pas une chute au sol. */
	double DemoGround = 0;
	int32 SeenImpacts = 0;
	bool bWallHit = false;
	/** Essai « recommencer » : retour au départ demandé par le pilote, le drone étant resté sur place. */
	bool bAskedBack = false;
	enum class ERecover : uint8 { Fly, Down, Asked, Up, Flown } Recover = ERecover::Fly;
	double RecoverTime = 0;
	/** Essai -DroneTours= : tours chronométrés à finir. */
	int32 LapsDemo = 0;
	/** Essai -DroneRecommencer : interrupteur baissé après le choc, puis relevé dès que le drone reposé au départ est « PRÊT » ; puis le bouton « Réapparaître », interrupteur resté levé. */
	enum class ERestart : uint8 { Fly, Down, Up, Held } Restart = ERestart::Fly;
	double RestartTime = 0, ReadyTime = 0;
	int32 RestartsBefore = 0;
	bool bButton = false, bDisarmed = false, bArmedAlone = false;
	/** Présent avec l'option -DroneLatence. */
	TUniquePtr<FDroneLatency> Latency;
	/** Présent avec l'option -DroneRendu. */
	TUniquePtr<FDroneRenderTest> RenderTest;
};

/** Informations de vol dessinées sur l'image. */
UCLASS()
class ADroneOsd : public AHUD
{
	GENERATED_BODY()

public:
	virtual void DrawHUD() override;

private:
	/** X et Y : part de l'image ; le texte s'aligne à gauche, au centre ou à droite selon X. */
	void Write(const FString& Text, float X, float Y, const FColor& Color = FColor::White, float Size = 1);
	void DrawRace(UDroneSimSubsystem& Sim, const DsGameState& Game);
	void DrawLaps(const DsGameState& Game, bool bEnglish);
	/** Consigne ou résultat, prochain portique et manches ; ni temps ni records. */
	void DrawLesson(UDroneSimSubsystem& Sim, const DsGameState& Game);
	void DrawVersus(const UDroneSimSubsystem& Sim, const DsRace& Race);
	/** Dans DroneDuel.cpp. */
	void DrawDuel(const UDroneSimSubsystem& Sim, const DsDuel& Duel);
	/** Fin d'un duel ou d'une course : comment rejouer ou partir. Dans DroneVersus.cpp. */
	void DrawNextStep(const UDroneSimSubsystem& Sim, float Y);
	/** Classement ou résultat final déjà écrit au journal. */
	bool bRaceLogged = false;
	/** Dernier record écrit au journal. */
	uint64 LoggedRecord = 0;
	/** Dernier geste demandé, écrit au journal. */
	FString LoggedHint;
	/** Cadre autour du portique attendu, ou flèche au bord de l'image. */
	void DrawNextGate(const DsGameState& Game, bool bEnglish);
};

/** Partie de vol : carte choisie, terrain de test, ou rien derrière les menus. */
UCLASS()
class ADroneGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ADroneGameMode();
	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
	virtual void StartPlay() override;
};
