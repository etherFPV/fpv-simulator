// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiBackend.h"

/** Ce que le pilote retrouve au lancement suivant. */
struct DRONEUIMODEL_API FDroneUiPrefs
{
	/** « fr » ou « en ». */
	FString Language = TEXT("fr");
	bool bNight = true;
	/** Pendant un contre-la-montre, montrer le drone du record. */
	bool bGhost = true;
	FDroneUiChoice Choice;
	/** Tant que le pilote n'a pas choisi les dégâts, ils suivent le mode. */
	bool bDamageChosen = false;

	bool operator==(const FDroneUiPrefs&) const = default;

	/** Faux si le texte est abîmé. Une clé inconnue est ignorée, une clé absente garde sa valeur par défaut. */
	bool Read(const FString& Text);
	FString Write() const;

	enum class EFile : uint8 { Good, SetAside, Locked };
	/** Fichier absent : valeurs par défaut. Abîmé : mis de côté, jamais effacé, et valeurs par défaut. Locked : rien n'a pu être mis de côté, ne pas enregistrer. */
	EFile Load(const FString& File);
	/** Remplace le fichier d'un coup. */
	bool Save(const FString& File) const;
};
