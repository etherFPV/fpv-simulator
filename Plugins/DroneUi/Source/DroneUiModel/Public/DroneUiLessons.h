// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"
#include "DroneUiStick.h"
#include "DroneUiTexts.h"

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
	/** Leçon conseillée avant ; ou vide. */
	FString Requires;
	EDroneUiFlight Flight = EDroneUiFlight::Any;
	int32 Needed = 0, Last = 0;
	FDroneUiTries Radio, Gamepad;
	/** Pourquoi elle ne peut pas se voler, ou vide. */
	FString Problem;
	/** Pourquoi sa progression est inconnue, ou vide. */
	FString Unread;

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

/** Ce que les écrans des leçons demandent au jeu. Aucun appel n'attend. */
class IDroneUiLessons
{
public:
	virtual ~IDroneUiLessons() = default;
	/** Dans l'ordre du catalogue. Nul pendant la lecture : redemandé à chaque image. */
	virtual const TArray<FDroneUiLesson>* Lessons() = 0;
	/** Sa carte, son drone et le temps calme, sans dégâts. La suite se lit dans Poll. */
	virtual void Fly(const FDroneUiLesson& Lesson) = 0;
	/** Nul pendant un essai. */
	virtual TOptional<FDroneUiTryEnd> LastTry() const = 0;

	/** Comme dans `IDroneUiBackend`. */
	virtual TOptional<FDroneUiFlightEvent> Poll() = 0;
	virtual void SetPaused(bool bPaused) = 0;
	virtual void Respawn() = 0;
	virtual void EndFlight() = 0;
};

/** Flight : rien n'est dessiné, le jeu a les commandes et montre la consigne. */
enum class EDroneUiLessonScreen : uint8 { List, Loading, Flight, Pause };
/** Lignes de la pause. */
enum class EDroneUiLessonRow : uint8 { Resume, Restart, Next, Leave };

/** Écrans des leçons, sans aucun affichage. Haut, bas, valider et retour suffisent partout : tout se fait à la manette. */
class DRONEUIMODEL_API FDroneUiLessonsModel
{
public:
	struct FRow
	{
		FString Label, Value;
	};

	FDroneUiLessonsModel(TSharedRef<IDroneUiLessons> InBackend, FDroneUiTexts InTexts, bool bInEnglish);

	void Do(EDroneUiAction Action);
	void Hover(int32 Row);
	void Click(int32 Row);
	/** Manche droit d'une manette : le même geste que dans les autres menus. */
	void PadStick(const FVector2D& Stick, double Now);
	/** À chaque image. */
	void Tick();

	/** Change à chaque modification visible. */
	uint32 Revision() const { return Changes; }
	EDroneUiLessonScreen Screen() const { return Current; }
	int32 Selected() const { return Chosen; }
	/** Le pilote a quitté la liste : revenir à l'accueil. */
	bool IsClosed() const { return bClosed; }

	FString Title() const;
	/** But de la leçon choisie et conseil d'ordre ; en pause, le résultat du dernier essai. */
	FString Subtitle() const;
	TArray<FRow> Rows() const;
	/** Limite du simulateur, toujours visible dans la liste. */
	FString Limits() const;

private:
	const FDroneUiLesson* Find(const FString& Id) const;
	/** Première leçon ni finie ni refusée, dans l'ordre. */
	const FDroneUiLesson* Advised() const;
	/** Leçon qui suit celle en vol dans la liste ; nulle à la fin. */
	const FDroneUiLesson* Next() const;
	TArray<EDroneUiLessonRow> PauseRows() const;
	int32 RowCount() const;
	void Open(EDroneUiLessonScreen Screen);
	void Start(const FDroneUiLesson& Lesson);
	void Accept();
	void Back();
	void Resume();
	FString Said(const FString& Fr, const FString& En) const { return bEnglish && !En.IsEmpty() ? En : Fr; }
	FString State(const FDroneUiLesson& Lesson) const;
	FString Tries(const FDroneUiTries& Tries, const FDroneUiLesson& Lesson) const;
	FString Result() const;

	TSharedRef<IDroneUiLessons> Backend;
	FDroneUiTexts Texts;
	bool bEnglish;
	FDroneUiStick Pad{ false };
	EDroneUiLessonScreen Current = EDroneUiLessonScreen::List;
	int32 Chosen = 0;
	/** Dernière liste lue : reste montrée pendant une relecture. */
	TArray<FDroneUiLesson> Known;
	bool bKnown = false;
	/** Leçon en vol. */
	FString Flown;
	/** Étape du chargement, ou raison d'un arrêt. */
	TOptional<FDroneUiMessage> Notice;
	/** Pourquoi le vol en pause ne peut plus reprendre. */
	TOptional<FDroneUiMessage> Stuck;
	/** Ce que montrait la dernière image : une réponse arrive sans aucun geste. */
	FString Seen;
	bool bClosed = false;
	uint32 Changes = 0;
};
