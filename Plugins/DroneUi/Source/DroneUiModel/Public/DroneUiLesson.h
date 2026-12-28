// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Essais d'une leçon avec un appareil. */
struct FDroneUiTries
{
	/** Réussites parmi les `Seen` derniers essais. */
	int32 Successes = 0, Seen = 0, Total = 0;
	bool bDone = false;
};

enum class EDroneUiFlight : uint8 { Any, Angle, Acro };

struct FDroneUiLesson
{
	FString Id;
	/** Nom et but viennent de la leçon, dans les deux langues. */
	FString Name, NameEn, Goal, GoalEn;
	/** Imposés par la leçon. */
	FString Map, Drone, Weather;
	/** Leçon conseillée avant ; ou vide. */
	FString Requires;
	EDroneUiFlight Flight = EDroneUiFlight::Any;
	int32 Needed = 0, Last = 0;
	FDroneUiTries Radio, Gamepad;
	/** Pourquoi elle ne peut pas se voler, ou vide. */
	FString Problem;
	/** Pourquoi sa progression est inconnue, ou vide. */
	FString Unread;
	/** Ce que le pilote doit savoir de sa progression, lue quand même ; ou vide. */
	FString Note;

	bool IsDone() const { return Radio.bDone || Gamepad.bDone; }
};

/** Dernier essai fini. */
struct FDroneUiTryEnd
{
	bool bSuccess = false;
	FString Advice, AdviceEn;
	/** Le conseil vient d'un fait mesuré, vu dans `Seen` des `Of` derniers essais. */
	bool bAdvice = false;
	int32 Seen = 0, Of = 0;
	/** Vide tant que l'essai n'est pas enregistré. */
	TOptional<FDroneUiTries> Saved;
};
