// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "drone_sim.h"

#include <cmath>
#include <cstdint>

namespace DroneSim
{
/**
 * Vol d'essai des leçons 1, 3, 4 et 5, et des trois leçons de préparation A2 (21 : un pour un, 22 : arrêt,
 * 23 : trois mètres par seconde), jusqu'à leur réussite ; 24 : droit sur la personne de « un pour un », donnée par `Last`. Suppose les réglages Betaflight du premier lancement.
 * C++ simple, sans Unreal : se vole aussi avec la bibliothèque seule et le vrai Betaflight.
 */
class FLessonPilot
{
public:
	/** `Start` : départ. `Gate` et `Last` : centres du premier et du dernier portique, alignés vers le nord. Mètres, ENU. */
	void Fly(int Lesson, uint32_t Step, const DsSeatState& S, const double (&Start)[3], const double (&Gate)[3], const double (&Last)[3], uint16_t (&Out)[16])
	{
		const bool bAcro = Lesson == 4 || Lesson == 5;
		const double Dt = std::fmin(0.1, std::fmax(0, S.time_s - Time));
		Time = S.time_s;
		if (S.armed && Step == UINT32_MAX)
		{
			// Leçon réussie : garder le dernier but jusqu'à ce que l'interrupteur soit baissé.
			Step = Seen;
		}
		if (Step != Seen)
		{
			Seen = Step;
			Since = Time;
		}
		if (!S.armed)
		{
			ArmedAt = Time;
			Trim = 0;
			bAligned = false;
		}
		// Départ, puis but de l'étape ; vitesse la plus grande, en m/s.
		double Goal[3] = { Start[0], Start[1], Start[2] + 2.2 }, Most = 1.5;
		// Plus grande accélération demandée, en m/s², et accélération par m/s d'écart.
		double Push = 3.5, Gain = 2;
		const bool bFirst = Step == 0 || Step == UINT32_MAX;
		if (Lesson == 1 && Step == 7)
		{
			// Le but passe sous le sol : les gaz continuent de baisser une fois posé.
			Goal[2] -= 0.5 * (Time - Since);
		}
		else if (Lesson == 3 && !bFirst)
		{
			Goal[1] += 20;
			Most = 3;
		}
		else if (Lesson == 4)
		{
			Goal[1] += bFirst ? 0 : 112;
			Goal[2] = Start[2] + 3;
			Most = 5;
		}
		else if (Lesson == 5)
		{
			// D'abord dans l'axe des portiques, 10 m avant.
			bAligned |= std::hypot(Gate[0] - S.position_m[0], Gate[1] - 10 - S.position_m[1]) < 0.4;
			Goal[0] = Gate[0];
			Goal[1] = bAligned ? Last[1] + 10 : Gate[1] - 10;
			Goal[2] = Gate[2];
			Most = 4;
		}
		else if (Lesson == 21)
		{
			// Monter à 21 m, avancer jusqu'après la borne 100, puis monter à 60 m, dans le cadre.
			Goal[1] += bFirst ? 0 : 105;
			Goal[2] = Start[2] + (!bFirst && Step >= 2 ? 60 : 21);
			Most = 6;
		}
		else if (Lesson == 22)
		{
			Goal[2] = Start[2] + 3;
			if (Step == 1)
			{
				// L'élan : la borne 40 se passe entre 8 et 10,5 m/s. Avec les réglages ordinaires, le
				// drone restait trop lent [vu dans le jeu ; cause supposée : le manche ne donne pas
				// l'angle attendu]. Manche à fond jusqu'à 8,6 m/s, relâché peu à peu jusqu'à 9,75.
				Goal[1] += 70;
				Most = 9.75;
				Push = 12;
				Gain = 6;
			}
			else if (Step == 2)
			{
				// Freiner : le but est là où est le drone.
				Goal[0] = S.position_m[0];
				Goal[1] = S.position_m[1];
				Push = 12;
			}
		}
		else if (Lesson == 23)
		{
			Goal[1] += bFirst ? 0 : 47;
			Goal[2] = Start[2] + 3;
			Most = 2.3;
		}
		else if (Lesson == 24)
		{
			Goal[2] = Start[2] + 1.3;
			if (S.position_m[2] > Start[2] + 0.8)
			{
				Goal[0] = Last[0];
				Goal[1] = Last[1];
			}
			Most = 5;
		}
		const double Dx = Goal[0] - S.position_m[0], Dy = Goal[1] - S.position_m[1], Far = std::hypot(Dx, Dy);
		const double Speed = Far > 0 ? std::fmin(Far, Most) / Far : 0;
		double Ax = Gain * (Dx * Speed - S.velocity_mps[0]), Ay = Gain * (Dy * Speed - S.velocity_mps[1]);
		const double Hard = std::fmax(1, std::hypot(Ax, Ay) / Push);
		Ax /= Hard;
		Ay /= Hard;

		// Axes du drone dans le monde : colonnes de la rotation.
		const double W = S.attitude_wxyz[0], X = S.attitude_wxyz[1], Y = S.attitude_wxyz[2], Z = S.attitude_wxyz[3];
		const double Front[3] = { 1 - 2 * (Y * Y + Z * Z), 2 * (X * Y + W * Z), 2 * (X * Z - W * Y) };
		const double Left[3] = { 2 * (X * Y - W * Z), 1 - 2 * (X * X + Z * Z), 2 * (Y * Z + W * X) };
		const double Up[3] = { 2 * (X * Z + W * Y), 2 * (Y * Z - W * X), 1 - 2 * (X * X + Y * Y) };
		const double Heading = std::atan2(Front[1], Front[0]);
		// Le nez reste au nord : tourner à droite pour le ramener si le cap est trop grand.
		const double Turn = Heading - Pi / 2;
		double Roll, Pitch, Yaw = Rate(3 * Turn);
		if (bAcro)
		{
			// Vitesse de rotation qui ramène le haut du drone vers la poussée voulue.
			const double Size = std::sqrt(Ax * Ax + Ay * Ay + Gravity * Gravity), Want[3] = { Ax / Size, Ay / Size, Gravity / Size };
			const double Axis[3] = { Up[1] * Want[2] - Up[2] * Want[1], Up[2] * Want[0] - Up[0] * Want[2], Up[0] * Want[1] - Up[1] * Want[0] };
			Roll = Rate(6 * Dot(Axis, Front));
			Pitch = Rate(6 * Dot(Axis, Left));
		}
		else
		{
			const double Cos = std::cos(Heading), Sin = std::sin(Heading);
			Pitch = std::atan((Ax * Cos + Ay * Sin) / Gravity) / AngleLimit;
			Roll = std::atan((Ax * Sin - Ay * Cos) / Gravity) / AngleLimit;
		}
		if (S.position_m[2] < Start[2] + 0.1)
		{
			// Au sol, un manche penché, tenu pendant une image bloquée, retourne le drone.
			Roll = Pitch = 0;
		}
		if (Lesson == 1 && Step >= 1 && Step <= 6 && Time - Since > 0.7)
		{
			// Une seule manche à la fois : roulis, tangage, lacet, d'abord à droite ou en avant.
			double* const Sticks[] = { &Roll, &Pitch, &Yaw };
			*Sticks[(Step - 1) / 2] = Step % 2 ? 0.4 : -0.4;
		}
		const bool bClimb = S.armed && Time - ArmedAt > 0.5;
		const double Climb = Clamp(1.5 * (Goal[2] - S.position_m[2]), 1.5) - S.velocity_mps[2];
		Trim = bClimb ? std::fmax(-100, std::fmin(150, Trim + 60 * Dt * Climb)) : 0;
		const double Gas = bClimb ? std::fmax(1050, std::fmin(1600, 1270 + Trim + 120 * Climb)) : 1000;
		const uint16_t All[16] = { Stick(Roll), Stick(Pitch), uint16_t(Gas), Stick(Yaw), 2000, uint16_t(bAcro ? 1000 : 2000), 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000 };
		for (int i = 0; i < 16; ++i)
		{
			Out[i] = All[i];
		}
	}

private:
	static constexpr double Pi = 3.14159265358979, Gravity = 9.80665;
	/** Inclinaison à fond en mode Angle : 60°, valeur d'origine de Betaflight. */
	static constexpr double AngleLimit = Pi / 3;

	static double Dot(const double (&A)[3], const double (&B)[3]) { return A[0] * B[0] + A[1] * B[1] + A[2] * B[2]; }
	static double Clamp(double Value, double Most) { return std::fmax(-Most, std::fmin(Most, Value)); }
	static uint16_t Stick(double Value) { return uint16_t(std::lround(1500 + 500 * Clamp(Value, 0.6))); }
	/** Manche pour cette vitesse, en rad/s : rates « Actual » d'origine, 70 °/s au centre et 670 °/s à fond. */
	static double Rate(double Wanted)
	{
		const double Degrees = std::fabs(Wanted) * 180 / Pi;
		return std::copysign((std::sqrt(70 * 70 + 4 * 600 * Degrees) - 70) / (2 * 600), Wanted);
	}

	double Time = 0, Since = 0, ArmedAt = 0, Trim = 0;
	uint32_t Seen = UINT32_MAX;
	bool bAligned = false;
};
}
