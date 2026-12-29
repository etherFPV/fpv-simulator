// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiPrefs.h"

/** Faux simulateur, pour les essais et `-DroneUiDemo`. Ses champs se règlent depuis un essai. */
class DRONEUIMODEL_API FDroneUiFakeBackend : public IDroneUiBackend
{
public:
	FDroneUiFakeBackend();

	virtual TArray<EDroneUiEntry> Entries() const override { return FakeEntries; }
	virtual bool IsDemo() const override { return true; }
	virtual EDroneUiDevice Device() const override { return FakeDevice; }
	virtual bool IsCalibrated() const override { return bCalibrated; }
	virtual EDroneUiBetaflight Betaflight() const override { return FakeBetaflight; }
	virtual TOptional<FVector2D> Stick() const override { return FakeStick; }
	virtual const TArray<FDroneUiMap>& Maps() const override { return FakeMaps; }
	virtual const TArray<FDroneUiDrone>& Drones() const override { return FakeDrones; }
	virtual const TArray<FDroneUiWeather>& Weathers() const override { return FakeWeathers; }
	virtual const TArray<FDroneUiWorld>& Worlds() const override { return FakeWorlds; }
	virtual FDroneUiVerdict Check(const FDroneUiChoice& Choice) const override;
	virtual void StartFlight(const FDroneUiPrefs& Prefs, const FString& Look) override;
	virtual bool HasTimeTrial() const override { return bTimeTrial; }
	virtual bool HasVersus() const override { return bVersus; }
	virtual bool RivalsFly(const FString& Map, const FString& Drone) const override { return !Untraced.Contains(Map) && !Untraced.Contains(Drone); }
	virtual bool HasDuel() const override { return bDuel; }
	virtual FString DuelMap() const override { return FakeDuelMap; }
	virtual void EndFlight() override;
	virtual void SetPaused(bool bInPaused) override { bPaused = bInPaused; }
	virtual void Respawn() override 
	{
		++Respawns;
		Stuck.Reset();
	}
	virtual bool CanTurnOver() const override { return bOverturned; }
	virtual bool CanMend() const override { return bWorn; }
	virtual void TurnOver() override { ++TurnOvers; }
	virtual void Mend() override { ++Mends; }
	virtual bool AreWorldSettingsKept() const override { return bSettingsKept; }
	virtual void ResetWorldSettings() override { ++SettingsResets; }
	virtual TOptional<FDroneUiFlightEvent> Poll() override;
	virtual void Quit() override { bQuit = true; }
	virtual TSharedPtr<IDroneUiExtensions> Extensions() override { return FakeExtensions; }
	virtual const TArray<FDroneUiLesson>* Lessons() override { return bLessonsRead ? &FakeLessons : nullptr; }
	virtual void StartLesson(const FDroneUiLesson& Lesson, const FDroneUiPrefs& Prefs) override;
	virtual TOptional<FDroneUiTryEnd> LastTry() const override { return FakeTry; }
	virtual void KeepControls(bool bKeep, const FString& Device) override;
	virtual void ChooseDevice(const FString& Device) override;
	virtual void Control(EDroneUiControl Action, int32 Value = 0) override;
	virtual FDroneUiControls Controls() const override { return bControlsKept ? FakeControls : FDroneUiControls(); }
	/** DroneUiFakeTuner.cpp */
	virtual void KeepTuner(bool bKeep, const FString& Drone, const FString& World) override;
	virtual FDroneUiTuner Tuner() const override { return bTunerKept ? FakeTuner : FDroneUiTuner(); }
	virtual void ApplyTuning(const FDroneUiTuning& Wanted) override;
	virtual void TunerDo(EDroneUiTunerAction Action, int32 Value = 0) override;
	virtual FDroneUiTuning TuningPreset(int32 Type, int32 Preset, const FDroneUiTuning& From) const override;
	virtual double FullStick(const FDroneUiTuning& Tuning, int32 Axis) const override;
	virtual void TuningBounds(int32 Type, FDroneUiTuning& OutLow, FDroneUiTuning& OutHigh) const override;
	virtual void KeepBench(bool bKeep, const FString& Drone, const FString& World, const FString& Device) override;
	virtual FDroneUiBench Bench() override { return BenchDrone.IsEmpty() ? FDroneUiBench() : FakeBench; }
	virtual bool FindApp() override { return FakeBench.bInstalled; }
	virtual bool OpenApp() override { ++AppOpened; return bAppOpens; }
	virtual bool OpenSite(const FString& Address) override { Site = Address; return bAppOpens; }
	FString Site;
	FDroneUiBench FakeBench{ .bReady = true, .App = EDroneUiApp::Free, .bInstalled = true };
	/** Drone et monde sur l'établi, ou vide. */
	FString BenchDrone;
	int32 AppOpened = 0;
	bool bAppOpens = true;
	virtual EDroneUiPrepared Prepared(const FString& Drone, const FString& World) const override
	{
		PreparedAsked = Drone + TEXT("|") + World;
		++PreparedReads;
		return FakePrepared;
	}
	EDroneUiPrepared FakePrepared = EDroneUiPrepared::Ready;
	/** Dernière question, et leur nombre. */
	mutable FString PreparedAsked;
	mutable int32 PreparedReads = 0;
	/** DroneUiFakeWorkshop.cpp */
	virtual void KeepWorkshop(bool bKeep) override;
	virtual FDroneUiWorkshop Workshop() override { return bWorkshopKept ? FakeWorkshop : FDroneUiWorkshop(); }
	virtual void TryParts(const FDroneUiDraft& Wanted) override;
	virtual void WorkshopDo(EDroneUiWorkshopAction Action) override;
	virtual TSharedPtr<const FDroneSimModel> Drawing(bool bKept) override { return FakeDrawings[bKept]; }
	virtual void Copy(const FString& Text) override { Copied = Text; }
	virtual FDroneUiWindow Window() const override { return FakeWindow; }
	virtual TArray<FIntPoint> WindowSizes(bool bFullscreen) const override { return bFullscreen ? TArray<FIntPoint>{ { 1280, 720 }, { 1920, 1080 } } : TArray<FIntPoint>{ { 1280, 720 }, { 1600, 900 } }; }
	virtual void SetWindow(const FDroneUiWindow& In) override { FakeWindow = In; }
	virtual void RestoreWindow(const FDroneUiWindow& In) override { FakeWindow = In.IsChosen() ? In : FakeWindow; }
	virtual void ApplyOptions(const FDroneUiOptions& In) override { FakeOptions = In; }

	TArray<FDroneUiLesson> FakeLessons;
	bool bLessonsRead = true;
	/** Dernière leçon demandée. */
	FString FlownLesson;
	TOptional<FDroneUiTryEnd> FakeTry;
	/** Chaque leçon demandée a déjà un essai manqué, avec son conseil. */
	bool bTries = false;

	/** Une radio jamais étalonnée. */
	FDroneUiControls FakeControls;
	bool bControlsKept = false;
	bool bSaveRefused = false;
	FDroneUiTuner FakeTuner;
	bool bTunerKept = false;
	/** Drone des réglages ouverts, dernier geste demandé et sa valeur. */
	FString TunedDrone, TunedWorld;
	TOptional<EDroneUiTunerAction> TunerAsked;
	int32 TunerValue = 0;
	FDroneUiWorkshop FakeWorkshop;
	/** Brouillon, puis drone gardé. */
	TSharedPtr<const FDroneSimModel> FakeDrawings[2];
	bool bWorkshopKept = false;
	/** Vrai : la vérification dure jusqu'à `EndCheck`. */
	bool bLongCheck = false;
	/** Résultat des vérifications : `Failed` de l'atelier. */
	int32 CheckFails = 0;
	/** Montages essayés et montages gardés. */
	int32 Tries = 0, Keeps = 0;
	void EndCheck();
	FString Copied;
	FDroneUiWindow FakeWindow{ true, { 1920, 1080 } };
	FDroneUiOptions FakeOptions;

	TArray<EDroneUiEntry> FakeEntries;
	TSharedPtr<IDroneUiExtensions> FakeExtensions;
	EDroneUiDevice FakeDevice = EDroneUiDevice::Radio;
	TOptional<FVector2D> FakeStick;
	TArray<FDroneUiMap> FakeMaps;
	TArray<FDroneUiDrone> FakeDrones;
	TArray<FDroneUiWeather> FakeWeathers;
	/** Vide : la Terre seule. */
	TArray<FDroneUiWorld> FakeWorlds;
	/** Records de la première carte ; les autres n'en ont pas. */
	FDroneUiVerdict::ERecords FakeRecords = FDroneUiVerdict::ERecords::Read;
	TArray<FDroneUiRecord> FakeBest = { { 24.318 } };
	bool bFakeOtherMap = false;
	/** Avec du vent seulement. */
	FDroneUiVerdict::EWalls FakeWalls = FDroneUiVerdict::EWalls::Felt;
	/** Demande du dernier vol. */
	FDroneUiChoice Flown;
	bool bCalibrated = true;
	EDroneUiBetaflight FakeBetaflight = EDroneUiBetaflight::Ready;
	bool bTooHeavy = false;
	bool bQuit = false;
	int32 Flights = 0;
	int32 Respawns = 0;
	/** Drone tombé sur le dos ; hélice abîmée ou batterie éjectée. */
	bool bOverturned = false, bWorn = false;
	int32 TurnOvers = 0, Mends = 0;
	bool bSettingsKept = false;
	int32 SettingsResets = 0;
	bool bTimeTrial = true;
	bool bVersus = false;
	bool bDuel = false;
	FString FakeDuelMap;
	/** Cartes et drones que l'ordinateur ne sait pas voler. */
	TSet<FString> Untraced;
	bool bPaused = false;
	/** Vrai : le vol commence vraiment, et finit par EndFlight ou Crash. */
	bool bFlies = false;
	bool bFlying = false;
	bool bAskPause = false;
	/** Le vol ne peut plus reprendre, jusqu'à la réapparition. */
	TOptional<FDroneUiMessage> Stuck;
	TOptional<FDroneUiMessage> Crash;
	TOptional<double> Loading;

private:
	/** Sans thread : la réponse est là aussitôt. */
	void Judge(const FDroneUiDraft& Wanted);
};
