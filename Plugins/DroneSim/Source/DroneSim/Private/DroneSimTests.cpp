// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimConvert.h"
#include "Misc/AutomationTest.h"

#include "Engine/StaticMesh.h"

double DroneSimSignedVolume(const UStaticMesh& Mesh, const FVector& Scale);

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
	double Back[3], Wxyz[4];
	DroneSim::ToMetres(FVector(100, -200, 300), Back);
	TestEqual(TEXT("retour position"), FVector(Back[0], Back[1], Back[2]), FVector(1, 2, 3));
	DroneSim::ToWxyz(DroneSim::ToUnreal(Cases[1].Wxyz), Wxyz);
	TestEqual(TEXT("retour rotation"), Wxyz[2], H, 1e-9);
	TestEqual(TEXT("azimut"), DroneSim::ToAzimuth(-90), 90.0);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimExportTest, "DroneSim.Triangles",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Volume exact, et positif : triangles antihoraires vus du dehors, même sur un objet retourné. */
bool FDroneSimExportTest::RunTest(const FString&)
{
	const UStaticMesh* Cube = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube"));
	if (TestNotNull(TEXT("cube"), Cube))
	{
		TestEqual(TEXT("pavé 2 x 3 x 0,5"), DroneSimSignedVolume(*Cube, FVector(2, 3, 0.5)), 3.0, 1e-4);
		TestEqual(TEXT("pavé retourné"), DroneSimSignedVolume(*Cube, FVector(-2, 3, 0.5)), 3.0, 1e-4);
	}
	return true;
}
#endif
