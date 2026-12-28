// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiPrefs.h"
#include "DroneUiStick.h"
#include "DroneUiTexts.h"

/** Flight : rien n'est dessiné, le jeu a les commandes et montre la consigne. */
enum class EDroneUiLessonScreen : uint8 { List, Loading, Flight, Pause };
/** Lignes de la pause. */
enum class EDroneUiLessonRow : uint8 { Resume, Restart, Next, Leave };

/** Écrans des leçons, tenus et montrés par `FDroneUiModel`. Haut, bas, valider et retour suffisent partout. */
class DRONEUIMODEL_API FDroneUiLessonsModel
{
public:
	struct FRow
	{
		FString Label, Value;
	};

	FDroneUiLessonsModel(TSharedRef<IDroneUiBackend> InBackend, const FDroneUiTexts& InTexts, const FDroneUiPrefs& InPrefs);

	void Do(EDroneUiAction Action);
	void Hover(int32 Row);
	/** Message montré à la place du but, jusqu'au geste suivant. */
	void Notify(const FDroneUiMessage& Message);
	/** À chaque image. */
	void Tick();

	/** Change à chaque modification visible. */
	/** Vrai si le dernier vol a fini par une panne, faux dès qu'un vol part ; vide avant. */
	TOptional<bool> HasFailed() const { return Failed; }
	uint32 Revision() const { return Changes; }
	EDroneUiLessonScreen Screen() const { return Current; }
	int32 Selected() const { return Chosen; }
	/** Le pilote a quitté la liste : revenir à l'accueil. */
	bool IsClosed() const { return bClosed; }

	FString Title() const;
	/** But de la leçon, ou pourquoi elle ne se vole pas. */
	FString Subtitle() const;
	TArray<FRow> Rows() const;
	/** Liste : progression et limites du simulateur. Pause : résultat et conseil du dernier essai. */
	FString Note() const;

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
	FString Said(const FString& Fr, const FString& En) const { return Pilot.Language == TEXT("en") && !En.IsEmpty() ? En : Fr; }
	FString State(const FDroneUiLesson& Lesson) const;
	FString Tries(const FDroneUiTries& Tries, const FDroneUiLesson& Lesson) const;
	FString Result() const;

	TSharedRef<IDroneUiBackend> Backend;
	/** Ils ne changent pas tant que les leçons sont ouvertes. */
	FDroneUiTexts Texts;
	FDroneUiPrefs Pilot;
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
	TOptional<bool> Failed;
	uint32 Changes = 0;
};
