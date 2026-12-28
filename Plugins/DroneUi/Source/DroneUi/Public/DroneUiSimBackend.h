// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimFlight.h"
#include "DroneUiBackend.h"

class APlayerController;
class SWidget;

/** Le vrai simulateur, vu par les menus. */
class DRONEUI_API FDroneUiSimBackend : public IDroneUiBackend
{
public:
	/** `Sim` vit aussi longtemps que la partie. */
	explicit FDroneUiSimBackend(IDroneSimFlight& InSim);

	/** À chaque image : donne clavier et souris aux menus ou au vol, même après un changement de niveau. */
	void ShareInput(const TSharedRef<SWidget>& Ui);

	/** Seulement les menus qui marchent. */
	virtual TArray<EDroneUiEntry> Entries() const override { return { EDroneUiEntry::Fly, EDroneUiEntry::Settings, EDroneUiEntry::Quit }; }
	virtual bool IsDemo() const override { return false; }
	virtual EDroneUiDevice Device() const override { return EDroneUiDevice::AtFlight; }
	virtual bool IsCalibrated() const override { return true; }
	virtual EDroneUiBetaflight Betaflight() const override { return bBetaflight ? EDroneUiBetaflight::Installed : EDroneUiBetaflight::Missing; }
	/** Le simulateur ne donne pas la position de la radio aux menus. */
	virtual TOptional<FVector2D> Stick() const override { return {}; }
	virtual const TArray<FDroneUiMap>& Maps() const override { return SimMaps; }
	virtual const TArray<FDroneUiDrone>& Drones() const override { return SimDrones; }
	virtual const TArray<FDroneUiWeather>& Weathers() const override { return SimWeathers; }
	virtual bool HasTimeTrial() const override { return bTimeTrial; }
	virtual FDroneUiVerdict Check(const FDroneUiChoice& Choice) const override;
	virtual void StartFlight(const FDroneUiPrefs& Prefs, const FString& Look) override;
	virtual void EndFlight() override;
	virtual void SetPaused(bool bInPaused) override;
	virtual void Respawn() override { Sim.Respawn(); }
	virtual TOptional<FDroneUiFlightEvent> Poll() override;
	virtual void Quit() override { FPlatformMisc::RequestExit(false); }

private:
	void ReadContents();

	enum class EOwner : uint8 { Menu, Flight, Pause };
	IDroneSimFlight& Sim;
	TArray<FDroneUiMap> SimMaps;
	TArray<FDroneUiDrone> SimDrones;
	TArray<FDroneUiWeather> SimWeathers;
	bool bBetaflight = false;
	bool bTimeTrial = false;
	EOwner Owner = EOwner::Menu;
	/** Décor posé, Betaflight démarre : la scène se dessine déjà sous le menu, sinon le vol s'ouvre sur un ciel noir. */
	bool bStarting = false;
	/** À qui les touches ont été données la dernière fois. */
	TOptional<EOwner> Given;
	TWeakObjectPtr<APlayerController> GivenTo;
};
