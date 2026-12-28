// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Async/Future.h"
#include "CoreMinimal.h"

/** Mêmes valeurs que `DS_CONTENT_*`. */
enum class EDroneExtensionState : uint8 { Good, Missing, Refused, Damaged };
/** Mêmes valeurs que `DS_EXTENSION_*`. */
enum class EDroneExtensionMaker : uint8 { Official, Community, Unknown };

/** Une extension du joueur, ou une archive trouvée. Tout texte vient d'un inconnu : à afficher tel quel. */
struct FDroneExtension
{
	FString Id, TitleFr, TitleEn, Author, Version, Backup, Problem;
	/** Archive : version plus récente déjà installée ici, ou vide. */
	FString Newer;
	/** Fichier de l'archive ; vide pour une extension installée. */
	FString Archive;
	EDroneExtensionState State = EDroneExtensionState::Good;
	EDroneExtensionMaker Maker = EDroneExtensionMaker::Unknown;
	int64 Bytes = 0;
	struct FAdded
	{
		FString Kind, TitleFr, TitleEn;
	};
	TArray<FAdded> Adds;
	/** Empreinte de ce qui est montré : une autre archive au même endroit est refusée. */
	TArray<uint8> Shown;
};

/** Réponse à une demande : ce qui n'a pas marché, ou vide, et les listes relues ensuite. */
struct FDroneExtensionAnswer
{
	FString Problem;
	TArray<FDroneExtension> Offers, Installed;
};

/** Installe et retire hors du fil du jeu. Le catalogue déjà ouvert ne change pas : le rouvrir après une réponse à autre chose que `Read`. */
class DRONESIM_API FDroneExtensions
{
public:
	/** Folder : données du joueur, celles des records. */
	explicit FDroneExtensions(const FString& Folder) : Root(Folder / TEXT("extensions")), Drop(Folder / TEXT("a-installer")) {}
	/** Attend la demande en cours, qui ne s'annule pas. */
	~FDroneExtensions();

	const FString& DropFolder() const { return Drop; }
	bool IsBusy() const { return Answer.IsValid(); }

	/** Une seule demande à la fois ; une autre est ignorée. */
	void Read();
	/** bOlderConfirmed : le joueur a lu que `Newer` est plus récente, et veut quand même celle-ci. Sinon, elle est refusée. */
	void Install(const FDroneExtension& Offer, bool bOlderConfirmed);
	void Remove(const FString& Id);
	void Restore(const FString& Id);
	/** Une seule fois par demande. */
	TOptional<FDroneExtensionAnswer> Poll();

private:
	/** Work rend ce qui n'a pas marché, ou vide. */
	void Ask(TUniqueFunction<FString()> Work);

	FString Root, Drop;
	TFuture<FDroneExtensionAnswer> Answer;
};
