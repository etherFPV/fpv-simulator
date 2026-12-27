// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Math/Quat.h"
#include "Math/Vector.h"

/**
 * Simulateur : mètres, x est, y nord, z haut, corps x avant, y gauche, z haut.
 * Unreal : centimètres, Y vers la droite. Le passage est une réflexion : un triangle converti
 * doit aussi changer de sens de parcours.
 */
namespace DroneSim
{
inline FVector ToUnreal(const double (&Metres)[3])
{
	return FVector(100 * Metres[0], -100 * Metres[1], 100 * Metres[2]);
}
inline FQuat ToUnreal(const double (&Wxyz)[4])
{
	return FQuat(-Wxyz[1], Wxyz[2], -Wxyz[3], Wxyz[0]);
}
}

/** Sens inverse. Une réflexion est son propre inverse. */
namespace DroneSim
{
inline void ToMetres(const FVector& Centimetres, double (&Out)[3])
{
	Out[0] = Centimetres.X / 100;
	Out[1] = -Centimetres.Y / 100;
	Out[2] = Centimetres.Z / 100;
}
inline void ToWxyz(const FQuat& Q, double (&Out)[4])
{
	const FQuat N = Q.GetNormalized();
	Out[0] = N.W;
	Out[1] = -N.X;
	Out[2] = N.Y;
	Out[3] = -N.Z;
}
/** Cap Unreal, horaire depuis X, vers azimut antihoraire depuis l'est. */
inline double ToAzimuth(double Yaw)
{
	return FRotator::NormalizeAxis(-Yaw);
}
}
