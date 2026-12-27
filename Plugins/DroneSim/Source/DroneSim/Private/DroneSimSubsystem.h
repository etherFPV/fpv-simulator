// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "DroneSimSubsystem.generated.h"

/** Un contenu du catalogue, prêt pour un menu. */
struct FDroneContent
{
	/** Identifiant complet : c'est lui qui se choisit et s'enregistre, jamais le rang dans la liste. */
	FString Id;
	/** « drone » ou « map ». */
	FString Kind;
	FString TitleFr, TitleEn;
	/** Version de l'extension. */
	FString Version;
	/** `DS_CONTENT_*`. Disponible : présent. Une empreinte fausse n'est vue qu'au choix, et l'état change alors ici. */
	uint32 State = DS_CONTENT_AVAILABLE;
	/** Explique un contenu manquant ou refusé. */
	FString Problem;
	/** Drone comparé à de vrais vols ; sinon, afficher « non calé ». */
	bool bCalibrated = false;
};

namespace DroneSim
{
constexpr const TCHAR* DefaultDrone = TEXT("etherfpv.base/5inch-6s");
/** Dossier de l'extension livrée avec le jeu. */
FString BaseFolder();
/** Copie la liste d'un catalogue ouvert. */
TArray<FDroneContent> ReadContents(const DsCatalog& Catalog);
}

/** Propriétaire du catalogue et de la session de vol, du lancement de la partie à sa fermeture. */
UCLASS()
class UDroneSimSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	virtual void Initialize(FSubsystemCollectionBase& Collection) override;
	virtual void Deinitialize() override;

	/** Nul si le contenu de base est absent ou refusé : GetCatalogError l'explique, et le vol est refusé. */
	const DsCatalog* GetCatalog() const { return Catalog; }
	const FString& GetCatalogError() const { return CatalogError; }
	/** Liste déjà en mémoire, dans l'ordre de l'extension. */
	TConstArrayView<FDroneContent> GetContents() const { return Contents; }
	/** Contenu refusé au moment de servir : la liste le montre ensuite. */
	void MarkRefused(const TCHAR* Kind, const FString& Id, const FString& Why);

	/** Prend le drone, court ou complet, exporte le niveau, le charge, puis lance Betaflight. Un échec se lit dans GetMessage. */
	void StartFlight(const FString& Drone);
	/** Une fois par image, avant le reste : événements, propriétaire des manches, état du drone. */
	void Update();

	bool IsFlying() const { return Session && bHasState; }
	const DsSeatState& GetState() const { return State; }
	/** Drone choisi, connu dès le lancement du vol ; diamètre nul avant. */
	const DsVehicle& GetVehicle() const { return Vehicle; }
	const DsRadioState& GetRadio() const { return Radio; }
	/** Dernier message pour le pilote, vide après quelques secondes. */
	FString GetMessage() const;
	/** Un message qui reste annonce un vol impossible. */
	bool HasFailed() const { return MessageEnd > 1e8; }
	bool IsPaused() const { return State.phase == DS_PHASE_PAUSED; }

	/** Voies du clavier ; sans effet si une radio est branchée. */
	void SetKeyboard(const uint16 (&Channels)[16]);
	void ResetDrone();
	void TogglePause();
	void LogStats() const;

	/** Portiques passés et chocs depuis le lancement. */
	int32 GetGates() const { return Gates; }
	/** Portiques traversés, dans un sens ou dans l'autre. */
	int32 GetCrossings() const { return Crossings; }
	int32 GetImpacts() const { return Impacts; }

	/** Avertissement permanent sur la carte, ou vide. */
	const FString& GetMapNotice() const { return MapNotice; }
	/** Altitude du premier portique, en mètres : hauteur du vol d'essai. */
	double GetFirstGateHeight() const { return FirstGateHeight; }

private:
	/** Décor du niveau fait à la main, ou de la carte générée s'il y en a une. */
	bool LoadLevel();
	void Launch();
	void HandleEvent(const DsEvent& Event);
	/** En cas d'échec, montre l'explication pendant ce temps. */
	bool Check(int32 Code, double Seconds = 10);
	void Say(const FString& Text, double Seconds);

	DsCatalog* Catalog = nullptr;
	FString CatalogError;
	TArray<FDroneContent> Contents;
	DsSession* Session = nullptr;
	DsSeatState State = {};
	DsVehicle Vehicle = {};
	/** Identifiant du drone, sans « etherfpv.base/ » : nomme son dossier Betaflight. */
	FString Model;
	DsRadioState Radio = {};
	bool bHasState = false;
	int32 Gates = 0;
	int32 Crossings = 0;
	int32 Impacts = 0;
	uint32 Source = DS_INPUT_NONE;
	double NextOwnerRequest = 0;
	FString MapNotice;
	double FirstGateHeight = 1.5;
	FString Message;
	double MessageEnd = 0;
};
