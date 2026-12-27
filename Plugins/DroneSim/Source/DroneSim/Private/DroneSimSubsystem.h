// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "DroneSimSubsystem.generated.h"

/** Propriétaire de la session de vol, du lancement de la partie à sa fermeture. */
UCLASS()
class UDroneSimSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	virtual void Deinitialize() override;

	/** Exporte le niveau, le charge, puis lance Betaflight. Un échec se lit dans GetMessage. */
	void StartFlight();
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
	bool Check(int32 Code);
	void Say(const FString& Text, double Seconds);

	DsSession* Session = nullptr;
	DsSeatState State = {};
	DsVehicle Vehicle = {};
	/** Nom de la fiche et des réglages, sans extension. */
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
