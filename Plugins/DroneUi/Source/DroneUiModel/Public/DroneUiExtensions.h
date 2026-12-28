// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiModel.h"

enum class EDroneUiMaker : uint8 { Official, Community, Unknown };
enum class EDroneUiExtensionState : uint8 { Good, Missing, Refused, Damaged };
enum class EDroneUiExtensionAct : uint8 { Install, Restore, Remove, Back };

/** Une extension installée, ou une archive trouvée. Tout texte peut venir d'un inconnu. */
struct FDroneUiExtension
{
	/** Id vide : archive refusée, que seul le nom de son fichier désigne. */
	FString Id, File;
	FString Name, NameEn, Author, Version;
	/** Version où l'on peut revenir, ou vide. */
	FString Backup;
	/** Archive : version plus récente déjà installée ici, ou vide. */
	FString Newer;
	FString Problem;
	EDroneUiMaker Maker = EDroneUiMaker::Unknown;
	EDroneUiExtensionState State = EDroneUiExtensionState::Good;
	int64 Bytes = 0;
	/** Genre, nom français et nom anglais de chaque contenu. */
	struct FAdded
	{
		FString Kind, Name, NameEn;
	};
	TArray<FAdded> Adds;
	/** Archive et empreinte de ce qui est montré, rendues telles quelles pour installer. */
	FString Archive;
	TArray<uint8> Shown;

	bool IsOffer() const { return !Archive.IsEmpty(); }
};

/** Ce que l'écran demande au jeu. Aucun appel n'attend : la réponse vient par Poll. */
class IDroneUiExtensions
{
public:
	virtual ~IDroneUiExtensions() = default;

	/** Dossier où le joueur pose ses archives. */
	virtual FString Folder() const = 0;
	virtual const TArray<FDroneUiExtension>& Offers() const = 0;
	virtual const TArray<FDroneUiExtension>& Installed() const = 0;
	/** Faux pendant un vol ou une pause. */
	virtual bool CanChange() const = 0;

	/** Une seule demande à la fois. Chacune relit les listes, puis répond. */
	virtual void Read() = 0;
	/** bOlderConfirmed : le joueur a validé la mise en garde « plus ancienne ». */
	virtual void Install(const FDroneUiExtension& Offer, bool bOlderConfirmed) = 0;
	virtual void Remove(const FString& Id) = 0;
	virtual void Restore(const FString& Id) = 0;
	/** Réponse, une seule fois : vide si tout va bien, sinon ce qui n'a pas marché. */
	virtual TOptional<FString> Poll() = 0;
};

/** Écran « Extensions », sans aucun affichage. Rien ne s'installe ni ne se retire sans une confirmation, où « Annuler » est choisi d'avance. */
class DRONEUIMODEL_API FDroneUiExtensionsScreen
{
public:
	/** Textes : `extensions.fr.json` ou `extensions.en.json`. */
	FDroneUiExtensionsScreen(TSharedRef<IDroneUiExtensions> InGame, FDroneUiTexts InTexts, bool bInEnglish);

	/** À chaque arrivée sur l'écran. */
	void Open();
	/** Faux : le pilote quitte l'écran. */
	bool Do(EDroneUiAction Action);
	void Hover(int32 Row);
	bool Click(int32 Row);
	/** À chaque image, même écran quitté : une installation continue. */
	void Tick();

	/** Change à chaque modification visible. */
	uint32 Revision() const { return Changes; }
	bool IsBusy() const { return Doing.IsSet(); }
	/** Des fichiers changent, pas une simple lecture : aucun vol ne doit partir. */
	bool IsChanging() const { return Doing.IsSet() && !Success.IsEmpty(); }
	int32 Selected() const { return Chosen[(int32)Current]; }
	FString Title() const;
	FString Subtitle() const;
	TArray<FDroneUiModel::FRow> Rows() const;
	/** Auteur, signature, taille et ajouts de l'extension visée ; vide s'il n'y en a pas. */
	TArray<FString> Details() const;
	/** Le dernier geste est toujours le retour. */
	TArray<FDroneUiModel::FPair> Help() const;

private:
	enum class EStep : uint8 { List, Sheet, Confirm };

	const FDroneUiExtension* At(int32 Row) const;
	/** Extension visée : celle de la ligne, ou celle qui a été ouverte. */
	const FDroneUiExtension* Aimed() const { return Current == EStep::List ? At(Selected()) : &Subject; }
	const FDroneUiExtension* InstalledAs(const FString& Id) const;
	TArray<EDroneUiExtensionAct> Acts() const;
	FString ActText(EDroneUiExtensionAct Act) const;
	int32 RowCount() const;
	void Go(EStep Step);
	bool Accept();
	bool Back();
	void Start();
	FString NameOf(const FDroneUiExtension& One) const;
	FString Say(const TCHAR* Key, const TMap<FString, FString>& Values = {}) const { return Texts.Get(Key, Values); }

	TSharedRef<IDroneUiExtensions> Game;
	FDroneUiTexts Texts;
	bool bEnglish;
	EStep Current = EStep::List;
	int32 Chosen[3] = {};
	/** Copie : ce qui est confirmé est ce qui a été montré, même si le dossier change entre-temps. */
	FDroneUiExtension Subject;
	EDroneUiExtensionAct Wanted = EDroneUiExtensionAct::Back;
	/** La mise en garde « plus ancienne » est à l'écran de confirmation. */
	bool bOlderWarned = false;
	/** Ce que fait le jeu en ce moment. */
	TOptional<FString> Doing;
	/** Phrase montrée si tout va bien ; vide pour une simple lecture. */
	FString Success;
	/** Résultat, montré jusqu'à l'action suivante. */
	FString Notice;
	uint32 Changes = 0;
};
