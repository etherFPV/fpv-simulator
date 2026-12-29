// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimFlight.h"
#include "DroneUiBackend.h"

class APlayerController;
class FDroneSimBench;
class FDroneSimControls;
class FDroneSimTuner;
class FDroneSimWorkshop;
class SWidget;

/** Le vrai simulateur, vu par les menus. */
class DRONEUI_API FDroneUiSimBackend : public IDroneUiBackend
{
public:
	/** `Sim` vit aussi longtemps que la partie. */
	explicit FDroneUiSimBackend(IDroneSimFlight& InSim);
	virtual ~FDroneUiSimBackend() override;

	/** À chaque image : donne clavier et souris aux menus ou au vol, même après un changement de niveau. */
	void ShareInput(const TSharedRef<SWidget>& Ui);

	/** Seulement les menus qui marchent. */
	virtual TArray<EDroneUiEntry> Entries() const override { return { EDroneUiEntry::Fly, EDroneUiEntry::Lessons, EDroneUiEntry::Workshop, EDroneUiEntry::Settings, EDroneUiEntry::Problems, EDroneUiEntry::Extensions, EDroneUiEntry::Quit }; }
	virtual bool IsDemo() const override { return false; }
	virtual EDroneUiDevice Device() const override { return EDroneUiDevice::AtFlight; }
	virtual bool IsCalibrated() const override { return true; }
	virtual EDroneUiBetaflight Betaflight() const override { return bBetaflight ? EDroneUiBetaflight::Installed : EDroneUiBetaflight::Missing; }
	/** Le simulateur ne donne pas la position de la radio aux menus. */
	virtual TOptional<FVector2D> Stick() const override { return {}; }
	virtual const TArray<FDroneUiMap>& Maps() const override { return SimMaps; }
	virtual const TArray<FDroneUiDrone>& Drones() const override { return SimDrones; }
	virtual const TArray<FDroneUiWeather>& Weathers() const override { return SimWeathers; }
	virtual const TArray<FDroneUiWorld>& Worlds() const override { return SimWorlds; }
	virtual bool HasTimeTrial() const override { return bTimeTrial; }
	virtual bool HasVersus() const override { return bVersus; }
	virtual bool RivalsFly(const FString& Map, const FString& Drone) const override;
	virtual bool HasDuel() const override { return bDuel; }
	virtual FString DuelMap() const override { return Arena; }
	virtual FDroneUiVerdict Check(const FDroneUiChoice& Choice) const override;
	virtual void StartFlight(const FDroneUiPrefs& Prefs, const FString& Look) override;
	virtual void EndFlight() override;
	virtual void SetPaused(bool bInPaused) override;
	virtual void Respawn() override { Sim.Respawn(); }
	virtual bool CanTurnOver() const override { return Sim.CanTurnDroneOver(); }
	virtual bool CanMend() const override { return Sim.CanRepairOnSite(); }
	virtual void TurnOver() override { Sim.TurnDroneOver(); }
	virtual void Mend() override { Sim.RepairOnSite(); }
	virtual bool AreWorldSettingsKept() const override { return Sim.AreWorldSettingsKept(); }
	virtual void ResetWorldSettings() override { Sim.ResetWorldSettings(); }
	virtual TOptional<FDroneUiFlightEvent> Poll() override;
	virtual void Quit() override { FPlatformMisc::RequestExit(false); }
	virtual TSharedPtr<IDroneUiExtensions> Extensions() override;

	/** DroneUiSimLessons.cpp */
	virtual const TArray<FDroneUiLesson>* Lessons() override;
	virtual void StartLesson(const FDroneUiLesson& Lesson, const FDroneUiPrefs& Prefs) override;
	virtual TOptional<FDroneUiTryEnd> LastTry() const override;

	/** DroneUiSimSettings.cpp */
	virtual void KeepControls(bool bKeep, const FString& Device) override;
	virtual void ChooseDevice(const FString& Device) override;
	virtual void Control(EDroneUiControl Action, int32 Value = 0) override;
	virtual FDroneUiControls Controls() const override;
	/** DroneUiSimTuner.cpp */
	virtual void KeepTuner(bool bKeep, const FString& Drone, const FString& World) override;
	virtual FDroneUiTuner Tuner() const override;
	virtual void ApplyTuning(const FDroneUiTuning& Wanted) override;
	virtual void TunerDo(EDroneUiTunerAction Action, int32 Value = 0) override;
	virtual void KeepBench(bool bKeep, const FString& Drone, const FString& World, const FString& Device) override;
	virtual FDroneUiBench Bench() override;
	virtual bool FindApp() override;
	virtual bool OpenApp() override;
	virtual bool OpenSite(const FString& Address) override;
	virtual FDroneUiTuning TuningPreset(int32 Type, int32 Preset, const FDroneUiTuning& From) const override;
	virtual double FullStick(const FDroneUiTuning& Tuning, int32 Axis) const override;
	virtual void TuningBounds(int32 Type, FDroneUiTuning& OutLow, FDroneUiTuning& OutHigh) const override;
	virtual void Copy(const FString& Text) override;
	/** DroneUiSimWorkshop.cpp */
	virtual EDroneUiPrepared Prepared(const FString& Drone, const FString& World) const override;
	virtual void KeepWorkshop(bool bKeep) override;
	virtual FDroneUiWorkshop Workshop() override;
	virtual void TryParts(const FDroneUiDraft& Wanted) override;
	virtual void WorkshopDo(EDroneUiWorkshopAction Action) override;
	virtual TSharedPtr<const FDroneSimModel> Drawing(bool bKept) override;
	virtual FDroneUiWindow Window() const override;
	virtual TArray<FIntPoint> WindowSizes(bool bFullscreen) const override;
	virtual void SetWindow(const FDroneUiWindow& Wanted) override;
	virtual void RestoreWindow(const FDroneUiWindow& Saved) override;
	virtual void ApplyOptions(const FDroneUiOptions& Options) override;
	/** Ce que le vol prend des réglages. */
	static FDronePilotOptions ForFlight(const FDroneUiPrefs& Prefs);

private:
	void ReadContents();

	enum class EOwner : uint8 { Menu, Flight, Pause };
	IDroneSimFlight& Sim;
	TArray<FDroneUiMap> SimMaps;
	TArray<FDroneUiDrone> SimDrones;
	TArray<FDroneUiWeather> SimWeathers;
	TArray<FDroneUiWorld> SimWorlds;
	TSharedPtr<IDroneUiExtensions> Library;
	TArray<FDroneUiLesson> SimLessons;
	TUniquePtr<FDroneSimControls> Reader;
	FString ReaderError;
	TUniquePtr<FDroneSimTuner> TunerNow;
	TUniquePtr<FDroneSimBench> BenchNow;
	/** Logiciel officiel trouvé à l'ouverture de l'établi, ou vide. */
	FString BetaflightApp;
	/** Nul et `bBusy` : à ouvrir. */
	TUniquePtr<FDroneSimWorkshop> Shop;
	FDroneUiWorkshop ShopSeen;
	/** Brouillon, puis drone gardé, lus après la demande `ShopDrawn`. */
	TSharedPtr<const FDroneSimModel> ShopModels[2];
	int32 ShopDrawn = INDEX_NONE;
	/** Une demande a pu changer un drone ou son contrôle. */
	bool bShopWrote = false;
	int32 ContentsRead = 0;
	bool bBetaflight = false;
	bool bTimeTrial = false, bVersus = false, bDuel = false;
	FString Arena;
	EOwner Owner = EOwner::Menu;
	/** Décor posé, Betaflight démarre : la scène se dessine déjà sous le menu, sinon le vol s'ouvre sur un ciel noir. */
	bool bStarting = false;
	/** À qui les touches ont été données la dernière fois. */
	TOptional<EOwner> Given;
	TWeakObjectPtr<APlayerController> GivenTo;
};
