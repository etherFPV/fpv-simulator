// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"
#include "DroneUiOptions.h"

/** Ce que le pilote retrouve au lancement suivant. */
struct DRONEUIMODEL_API FDroneUiPrefs
{
	/** « fr » ou « en ». */
	FString Language = TEXT("fr");
	bool bNight = true;
	/** Pendant un contre-la-montre, montrer le drone du record. */
	bool bGhost = true;
	/** Image en style manga ; sinon, réaliste. */
	bool bManga = false;
	FDroneUiChoice Choice;
	/** Dernier drone qui ne venait pas du conseil d'une carte ; vide : aucun. */
	FString OwnDrone;
	/** Ambiance choisie, par carte. Une carte absente garde sa première. */
	TMap<FString, FString> Looks;
	/** Tant que le pilote n'a pas choisi les dégâts, ils suivent le mode. */
	bool bDamageChosen = false;
	/** Radio ou manette choisie ; vide : la seule branchée. */
	FString Device;
	FDroneUiWindow Window;
	FDroneUiOptions Options;
	/** Clés d'une version plus récente du jeu : gardées telles quelles. */
	TMap<FString, FString> Unknown;

	bool operator==(const FDroneUiPrefs& O) const
	{
		return Language == O.Language && bNight == O.bNight && bGhost == O.bGhost && bManga == O.bManga && Choice == O.Choice && OwnDrone == O.OwnDrone && bDamageChosen == O.bDamageChosen && Looks.OrderIndependentCompareEqual(O.Looks)
			&& Device == O.Device && Window == O.Window && Options == O.Options;
	}

	/** Faux si le texte est abîmé. Une clé inconnue est gardée, une clé absente garde sa valeur par défaut. */
	bool Read(const FString& Text);
	FString Write() const;

	enum class EFile : uint8 { Good, SetAside, Locked };
	/** Fichier absent : le `.part` d'un enregistrement coupé s'il est entier, sinon les valeurs par défaut. Abîmé ou vide : mis de côté, jamais effacé, et valeurs par défaut. Locked : rien n'a pu être mis de côté, ne pas enregistrer. */
	EFile Load(const FString& File);

private:
	/** Commandes, image et son : DroneUiOptions.cpp. Faux si la valeur est abîmée. */
	bool ReadMore(const FString& Key, const FString& Value);
	TArray<TPair<FString, FString>> WriteMore() const;
};
