// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSound.h"

#include "DroneSimLibrary.h"
#include "HAL/IConsoleManager.h"

static TAutoConsoleVariable<float> CVarWindVolume(TEXT("DroneSim.SonDuVent"), 1, TEXT("Volume du souffle du vent, de 0 à 1."));

namespace
{
/** Plein niveau à ce multiple du régime de stationnaire : 2 800 rad/s pour un 5 pouces 6S. */
constexpr double FullOverHover = 2800.0 / 1063;
/** Aucun moteur de drone ne tourne plus vite. */
constexpr double Fastest = 15000;
/** Une nouvelle valeur arrive à chaque image : ce lissage évite les crans. */
constexpr double SmoothSeconds = 0.01;
/** Harmoniques du passage des pales : de plus en plus faibles. */
constexpr float Harmonics[] = { 1, 0.55f, 0.35f, 0.22f, 0.14f, 0.09f };
/** Balourd : une fois par tour. */
constexpr float Unbalance = 0.12f;
constexpr float HissLevel = 0.25f;
/** Quatre moteurs à fond restent sous la saturation. */
constexpr float Level = 0.09f;
/** Part de chaque moteur dans l'oreille de son côté. Ordre Betaflight : deux à droite, deux à gauche. */
constexpr float NearSide = 0.6f;
/** Souffle du vent. Supposé : silence jusqu'à 3 m/s, puis comme le carré de la vitesse, plein à 15 m/s. */
constexpr double QuietAir = 3, FullAir = 15;
constexpr float AirLevel = 0.35f;
/** Un souffle est grave : filtre vers 400 Hz. */
constexpr double AirHertz = 400;
}

void FRotorSound::SetSpeeds(const double (&RadPerSecond)[4], double Hover)
{
	Full = float(FullOverHover * FMath::Max(Hover, 1.0));
	for (int32 i = 0; i < 4; ++i)
	{
		const double Speed = FMath::Abs(RadPerSecond[i]);
		Rotors[i].Target = FMath::IsFinite(Speed) ? float(FMath::Min(Speed, Fastest)) : 0.0f;
	}
}

void FRotorSound::SetAir(double MetresPerSecond)
{
	const double Part = FMath::IsFinite(MetresPerSecond) ? FMath::Clamp((MetresPerSecond - QuietAir) / (FullAir - QuietAir), 0.0, 1.0) : 0;
	Gust = float(AirLevel * Part * Part * FMath::Clamp(CVarWindVolume.GetValueOnAnyThread(), 0.f, 1.f));
}

void FRotorSound::SetVolumes(float Motors, float Wind)
{
	MotorVolume = FMath::Clamp(Motors, 0.f, 1.f);
	WindVolume = FMath::Clamp(Wind, 0.f, 1.f);
}

int32 FRotorSound::OnGenerateAudio(float* Out, int32 NumSamples)
{
	const double Blend = 1 - FMath::Exp(-1 / (SmoothSeconds * SampleRate));
	const double FullSpeed = Full;
	const float Motors = Level * MotorVolume, Wind = WindVolume;
	const float Deep = float(1 - FMath::Exp(-UE_DOUBLE_TWO_PI * AirHertz / SampleRate));
	float Highest = Peak;
	for (int32 Sample = 0; Sample + 1 < NumSamples; Sample += 2)
	{
		float Left = 0, Right = 0;
		for (int32 i = 0; i < 4; ++i)
		{
			FRotor& R = Rotors[i];
			R.Speed += Blend * (R.Target.load(std::memory_order_relaxed) - R.Speed);
			R.Turn = FMath::Frac(R.Turn + R.Speed / (UE_DOUBLE_TWO_PI * SampleRate));
			const double BladePass = Blades * R.Speed / UE_DOUBLE_TWO_PI;
			float Value = Unbalance * FMath::Sin(float(UE_DOUBLE_TWO_PI * R.Turn));
			for (int32 k = 0; k < UE_ARRAY_COUNT(Harmonics); ++k)
			{
				// Au-delà de la moitié de l'échantillonnage, un harmonique deviendrait une fausse note.
				if ((k + 1) * BladePass < 0.45 * SampleRate)
				{
					Value += Harmonics[k] * FMath::Sin(float(UE_DOUBLE_TWO_PI * FMath::Frac(Blades * (k + 1) * R.Turn)));
				}
			}
			// Bruit blanc adouci : le souffle de l'air.
			Noise = Noise * 1664525u + 1013904223u;
			R.Hiss += 0.3f * (int32(Noise) / 2147483648.0f - R.Hiss);
			Value += HissLevel * R.Hiss;
			// Comme la poussée, qui suit le carré du régime.
			Value *= Motors * float(FMath::Square(FMath::Min(R.Speed / FullSpeed, 1.2)));
			const bool bRight = i < 2;
			Right += Value * (bRight ? NearSide : 1 - NearSide) * 2;
			Left += Value * (bRight ? 1 - NearSide : NearSide) * 2;
		}
		GustLevel += Blend * (Gust.load(std::memory_order_relaxed) - GustLevel);
		for (float* Ear : { &GustNoise[0], &GustNoise[1] })
		{
			Noise = Noise * 1664525u + 1013904223u;
			*Ear += Deep * (int32(Noise) / 2147483648.0f - *Ear);
		}
		Left += Wind * float(GustLevel) * GustNoise[0];
		Right += Wind * float(GustLevel) * GustNoise[1];
		Out[Sample] = FMath::Clamp(Left, -1.0f, 1.0f);
		Out[Sample + 1] = FMath::Clamp(Right, -1.0f, 1.0f);
		Highest = FMath::Max3(Highest, FMath::Abs(Left), FMath::Abs(Right));
	}
	Peak = Highest;
	Frames += NumSamples / 2;
	return NumSamples;
}

UDroneSoundComponent::UDroneSoundComponent(const FObjectInitializer& Initializer) : Super(Initializer)
{
	NumChannels = 2;
	bAutoActivate = false;
	bAllowSpatialization = false;
	bAlwaysPlay = true;
}

ISoundGeneratorPtr UDroneSoundComponent::CreateSoundGenerator(const FSoundGeneratorInitParams& Params)
{
	Sound = MakeShared<FRotorSound, ESPMode::ThreadSafe>(Params.SampleRate);
	Sound->SetVolumes(MotorVolume, WindVolume);
	return Sound;
}

void UDroneSoundComponent::SetVolumes(float Motors, float Wind)
{
	MotorVolume = Motors;
	WindVolume = Wind;
	if (Sound)
	{
		Sound->SetVolumes(Motors, Wind);
	}
}

void UDroneSoundComponent::Follow(const DsSeatState& State, double Hover, double AirSpeed)
{
	if (!IsPlaying())
	{
		Start();
	}
	if (Sound)
	{
		static const double Silence[4] = {};
		const bool bHeard = State.running && State.phase == DS_PHASE_FLYING;
		Sound->SetSpeeds(bHeard ? State.rotor_rad_s : Silence, Hover);
		Sound->SetAir(bHeard ? AirSpeed : 0);
	}
}

void UDroneSoundComponent::EndPlay(const EEndPlayReason::Type Reason)
{
	if (Sound)
	{
		UE_LOG(LogDroneSim, Display, TEXT("DRONESIM_SON secondes=%.1f crete=%.3f"), Sound->GetSeconds(), Sound->GetPeak());
	}
	Super::EndPlay(Reason);
}
