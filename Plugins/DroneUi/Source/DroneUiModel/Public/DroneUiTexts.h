// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

/** Textes d'une langue, lus dans `Resources/Textes/<langue>.json`. */
struct DRONEUIMODEL_API FDroneUiTexts
{
	TMap<FString, FString> Table;

	/** Faux si le fichier est absent ou illisible. */
	bool Load(const FString& File);
	/** Texte de la clé, où `{nom}` est remplacé par sa valeur. Clé absente : erreur au journal, et la clé elle-même. */
	FString Get(const FString& Key, const TMap<FString, FString>& Values = {}) const;
	/** Clés présentes dans une seule des deux langues. */
	static TArray<FString> Differences(const FDroneUiTexts& A, const FDroneUiTexts& B);
};
