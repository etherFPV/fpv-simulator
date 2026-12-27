// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimConvert.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimConvertTest, "DroneSim.Conversions",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FDroneSimConvertTest::RunTest(const FString&)
{
	const double Point[3] = { 1, 2, 3 };
	TestEqual(TEXT("position"), DroneSim::ToUnreal(Point), FVector(100, -200, 300));
	// Chaque quart de tour, comparé à la rotation calculée côté simulateur sur l'avant, la gauche et le haut.
	const double H = UE_DOUBLE_INV_SQRT_2;
	struct FCase
	{
		double Wxyz[4];
		double Forward[3], Left[3], Up[3];
	};
	const FCase Cases[] = {
		{ { H, 0, 0, H }, { 0, 1, 0 }, { -1, 0, 0 }, { 0, 0, 1 } }, // lacet : nez vers le nord
		{ { H, 0, H, 0 }, { 0, 0, -1 }, { 0, 1, 0 }, { 1, 0, 0 } }, // nez vers le bas
		{ { H, H, 0, 0 }, { 1, 0, 0 }, { 0, 0, 1 }, { 0, -1, 0 } }, // côté droit vers le bas
	};
	for (const FCase& C : Cases)
	{
		const FQuat Q = DroneSim::ToUnreal(C.Wxyz);
		TestEqual(TEXT("avant"), 100 * Q.GetForwardVector(), DroneSim::ToUnreal(C.Forward), 1e-6);
		TestEqual(TEXT("droite"), -100 * Q.GetRightVector(), DroneSim::ToUnreal(C.Left), 1e-6);
		TestEqual(TEXT("haut"), 100 * Q.GetUpVector(), DroneSim::ToUnreal(C.Up), 1e-6);
	}
	return true;
}
#endif
