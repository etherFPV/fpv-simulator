// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

/** Options réservées aux essais. Le programme Shipping ne les connaît pas : leur nom n'y est même pas
 * écrit, et scripts/controler-paquet.sh le vérifie. Une option destinée au joueur n'utilise pas ces macros. */
#if UE_BUILD_SHIPPING
namespace DroneSim
{
template <typename T>
bool NoTestValue(T&)
{
	return false;
}
}
#define DRONE_TEST_FLAG(Name) false
#define DRONE_TEST_VALUE(Name, Out) DroneSim::NoTestValue(Out)
#else
#define DRONE_TEST_FLAG(Name) FParse::Param(FCommandLine::Get(), TEXT(Name))
#define DRONE_TEST_VALUE(Name, Out) FParse::Value(FCommandLine::Get(), TEXT(Name), Out)
#endif
