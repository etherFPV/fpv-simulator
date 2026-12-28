// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Async/Future.h"
#include "CoreMinimal.h"

struct DsCatalog;

/** Mode de vol attendu : les valeurs `DS_WANTED_*`. */
enum class EDroneLessonFlight : uint8 { Any, Angle, Acro };

/** Essais d'une leçon avec un appareil, à part des records. */
struct FDroneLessonProgress
{
	/** Réussites parmi les `Seen` derniers essais. */
	int32 Successes = 0, Seen = 0, Total = 0;
	bool bDone = false;
};

/** Une leçon du catalogue. Sa carte, son drone et sa météo ne sont pas au choix. */
struct FDroneLesson
{
	FString Id, TitleFr, TitleEn;
	/** But, écrit dans la leçon. */
	FString GoalFr, GoalEn;
	FString Map, Drone, Weather;
	/** Leçon conseillée avant, jamais imposée ; ou vide. */
	FString Requires;
	EDroneLessonFlight Flight = EDroneLessonFlight::Any;
	/** Terminée après `Needed` réussites sur les `Last` derniers essais. */
	int32 Needed = 0, Last = 0;
	FDroneLessonProgress Radio, Gamepad;
	/** Pourquoi elle ne peut pas se voler, ou vide. */
	FString Problem;
	/** Pourquoi sa progression n'a pas pu être lue, ou vide. */
	FString Unread;
};

/** Fin d'un essai. */
struct FDroneLessonEnd
{
	bool bSuccess = false;
	/** Écrits par la leçon ou par les règles, jamais ici ; vides après une réussite. */
	FString AdviceFr, AdviceEn;
	/** Le conseil vient d'un fait mesuré, vu dans `Seen` des `Of` derniers essais. */
	bool bAdvice = false;
	int32 Seen = 0, Of = 0;
	/** Vide tant que l'essai n'est pas enregistré. */
	TOptional<FDroneLessonProgress> Saved;
};

/** Lit les leçons et leur progression sur un autre thread : aucun appel n'attend, sauf la destruction. */
class DRONESIM_API FDroneLessonReader
{
public:
	~FDroneLessonReader();
	/** Nul jusqu'à la réponse : à redemander à chaque image. Le catalogue reste ouvert plus longtemps que ce lecteur. `Folder` vide : aucune progression. */
	const TArray<FDroneLesson>* Get(const DsCatalog& Catalog, const FString& Folder, const FString& Profile);
	/** À la fin d'un vol, quand il a fini d'écrire. */
	void Forget() { bFresh = false; }

private:
	TFuture<TArray<FDroneLesson>> Reading;
	TArray<FDroneLesson> Lessons;
	bool bFresh = false;
};

/** Ce que le menu des leçons demande au simulateur, en plus de `IDroneSimFlight`. Thread du jeu seulement. */
class IDroneSimLessons
{
public:
	virtual ~IDroneSimLessons() = default;
	virtual const TArray<FDroneLesson>* ReadLessons() = 0;
	/** Dernier essai fini, jusqu'au décollage suivant ; sinon nul. */
	virtual const FDroneLessonEnd* GetLessonEnd() const = 0;
};
