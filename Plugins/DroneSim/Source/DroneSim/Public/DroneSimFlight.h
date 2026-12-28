// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/ArrayView.h"
#include "CoreMinimal.h"

class UGameInstance;

/** Disponible : présent. Une empreinte fausse n'est vue qu'au choix, et le contenu devient alors refusé. */
enum class EDroneContentState : uint8 { Available, Missing, Refused };

/** Un contenu du catalogue, prêt pour un menu. */
struct FDroneContent
{
	/** Identifiant complet : c'est lui qui se choisit et s'enregistre, jamais le rang dans la liste. */
	FString Id;
	/** « drone », « map », « weather » ou « mode ». */
	FString Kind;
	FString TitleFr, TitleEn;
	/** Version de l'extension. */
	FString Version;
	EDroneContentState State = EDroneContentState::Available;
	/** Explique un contenu manquant ou refusé. */
	FString Problem;
	/** Drone comparé à de vrais vols ; sinon, afficher « non calé ». */
	bool bCalibrated = false;
	/** Carte au parcours contrôlé. Seul le paquet le dit : faux tant qu'il n'a pas été lu. */
	bool bValidated = false;
	/** Météo : vent hors rafale et avec, à 10 m de haut, en m/s ; visibilité en m ; densité de l'air en kg/m³. */
	double Wind = 0, Gust = 0, Visibility = 0, Density = 0;
};

/** Suite d'un vol demandé. */
enum class EDroneFlightStep : uint8 { Idle, Reading, Building, Starting, Flying, Failed };

/** Ce qu'un menu peut demander au simulateur. Thread du jeu seulement ; aucun appel n'attend. */
class DRONESIM_API IDroneSimFlight
{
public:
	virtual ~IDroneSimFlight() = default;
	static IDroneSimFlight* Get(const UGameInstance* Game);

	/** Le jeu attend le choix d'un pilote : aucune option de lancement ne demande un vol direct. */
	virtual bool IsMenu() const = 0;
	/** Liste déjà en mémoire, dans l'ordre de l'extension. */
	virtual TConstArrayView<FDroneContent> GetContents() const = 0;
	/** Pourquoi la liste est vide. */
	virtual const FString& GetCatalogError() const = 0;
	virtual bool HasBetaflight() const = 0;
	/** Dossier des réglages du pilote, avec ses étalonnages. */
	virtual FString GetSettingsFolder() const = 0;

	/**
	 * Lit la carte, construit le décor, puis lance le drone. Identifiants complets ; météo vide : aucun vent ; mode vide : vol libre. Sans effet pendant un vol.
	 * `Damage` : 0 désactivés, 1 simplifiés, 2 réalistes (les valeurs `DS_DAMAGE_*`).
	 */
	virtual void Fly(const FString& Drone, const FString& Map, const FString& Weather, const FString& Mode, int32 Damage) = 0;
	/** Annule la demande ou quitte le vol : plus de drone, plus de décor. */
	virtual void Leave() = 0;
	/** À appeler à chaque image : fait avancer la demande. Après un échec, le vol est déjà arrêté. */
	virtual EDroneFlightStep Advance() = 0;
	/** Raison du dernier échec, pour le pilote. */
	virtual const FString& GetFailure() const = 0;

	/** Reprendre attend que le pilote ait les manches : gaz de sa radio remis où ils étaient. Le vol montre quoi faire. */
	virtual void SetPaused(bool bPaused) = 0;
	/** Radio ou manette perdue pendant la pause : le vol ne reprend plus, même rebranchée. Il reste à réapparaître ou à quitter. */
	virtual bool IsStickLost() const = 0;
	/** Remet le drone au départ, désarmé jusqu'à ce que l'interrupteur soit baissé puis relevé. */
	virtual void Respawn() = 0;
};
