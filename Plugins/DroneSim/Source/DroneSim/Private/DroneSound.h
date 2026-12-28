// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Components/SynthComponent.h"
#include "Sound/SoundGenerator.h"

#include <atomic>

#include "DroneSound.generated.h"

struct DsSeatState;

/** Bruit des quatre hélices, calculé depuis leur régime. Stéréo entrelacée, sans dépendre d'une carte son. */
class FRotorSound final : public ISoundGenerator
{
public:
	/** Pales par hélice : le modèle de vol ne donne que la portance de l'hélice entière. */
	static constexpr int32 Blades = 3;

	explicit FRotorSound(float InSampleRate) : SampleRate(InSampleRate) {}

	/**
	 * Ordre Betaflight, en rad/s. Appelable depuis un autre fil que celui du son.
	 * `Hover` : régime de stationnaire. Tous les drones ont le même niveau en stationnaire.
	 */
	void SetSpeeds(const double (&RadPerSecond)[4], double Hover = 1063);
	/** Vitesse de l'air sur le drone, en m/s : le souffle du vent, à part des hélices. */
	void SetAir(double MetresPerSecond);
	/** De 0 à 1. */
	void SetVolumes(float Motors, float Wind);
	virtual int32 OnGenerateAudio(float* Out, int32 NumSamples) override;

	/** Pour les mesures : durée produite, en secondes, et plus forte valeur. */
	double GetSeconds() const { return Frames.load() / double(SampleRate); }
	float GetPeak() const { return Peak.load(); }

private:
	struct FRotor
	{
		std::atomic<float> Target = 0;
		double Speed = 0;
		/** En tours, entre 0 et 1. */
		double Turn = 0;
		/** Souffle filtré. */
		float Hiss = 0;
	};
	FRotor Rotors[4];
	/** Régime où le son atteint son plein niveau. */
	std::atomic<float> Full = 1;
	const float SampleRate;
	uint32 Noise = 1;
	/** Niveau demandé du souffle du vent, niveau lissé, et bruit filtré de chaque oreille. */
	std::atomic<float> Gust = 0;
	double GustLevel = 0;
	std::atomic<float> MotorVolume = 1, WindVolume = 1;
	float GustNoise[2] = {};
	std::atomic<int64> Frames = 0;
	std::atomic<float> Peak = 0;
};

/** Son du drone entendu par le pilote, sans effet de distance : la caméra est sur le drone. */
UCLASS()
class UDroneSoundComponent : public USynthComponent
{
	GENERATED_BODY()

public:
	UDroneSoundComponent(const FObjectInitializer& Initializer);
	/** Une fois par image. Silence en pause ou si la simulation est arrêtée. */
	void Follow(const DsSeatState& State, double Hover, double AirSpeed);
	/** De 0 à 1, pour tout le vol. */
	void SetVolumes(float Motors, float Wind);
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

protected:
	virtual ISoundGeneratorPtr CreateSoundGenerator(const FSoundGeneratorInitParams& Params) override;

private:
	TSharedPtr<FRotorSound, ESPMode::ThreadSafe> Sound;
	float MotorVolume = 1, WindVolume = 1;
};
