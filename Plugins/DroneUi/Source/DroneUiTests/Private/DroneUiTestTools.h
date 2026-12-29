// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiFakeBackend.h"
#include "DroneUiModel.h"
#include "Interfaces/IPluginManager.h"
#include "Misc/AutomationTest.h"

#define DRONEUI_TEST(Class, Name) IMPLEMENT_SIMPLE_AUTOMATION_TEST(Class, Name, EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Réglages et records de ce lancement sont dans le dossier du projet, pas ceux du joueur. `Line` : ligne de commande. */
bool DroneUiIsIsolated(const TCHAR* Line);

inline FDroneUiTexts DroneUiLoadTexts(const TCHAR* Language)
{
	FDroneUiTexts Texts;
	Texts.Load(IPluginManager::Get().FindPlugin(TEXT("DroneUi"))->GetBaseDir() / TEXT("Resources/Textes") / Language + TEXT(".json"));
	return Texts;
}

/** De l'accueil à « Avant le vol », par « Ton drone ». */
inline void DroneUiToPreFlight(FDroneUiModel& M)
{
	for (const EDroneUiAction Action : { EDroneUiAction::Accept, EDroneUiAction::Down, EDroneUiAction::Accept })
	{
		M.Do(Action, EDroneUiInput::Keyboard);
	}
}

/** Mars avec son drone, et la Lune sans air, dans un faux simulateur. Le drone de base ne vole pas sur Mars. */
inline void DroneUiAddWorlds(FDroneUiFakeBackend& Fake)
{
	FDroneUiDrone& Drone = Fake.FakeDrones.AddDefaulted_GetRef();
	Drone.Id = TEXT("etherfpv.demo/martien");
	Drone.Name = TEXT("Drone martien");
	Drone.EarthProblem = TEXT("Drone fait pour un autre air");
	FDroneUiWorld& Mars = Fake.FakeWorlds.AddDefaulted_GetRef();
	Mars.Id = TEXT("etherfpv.demo/mars");
	Mars.Name = TEXT("Mars");
	Mars.Drone = Drone.Id;
	// Aussi long que la plus longue phrase livrée, celle de Titan.
	Mars.AboutFr = TEXT("Phrase de Mars. ") + FString::ChrN(100, TEXT('x')).Replace(TEXT("x"), TEXT("mots "));
	Mars.AboutEn = TEXT("Mars sentence. ") + FString::ChrN(100, TEXT('x')).Replace(TEXT("x"), TEXT("word "));
	Mars.Gravity = 3.73;
	Mars.WindMax = 7;
	FDroneUiWorld& Moon = Fake.FakeWorlds.AddDefaulted_GetRef();
	Moon.Id = TEXT("etherfpv.demo/lune");
	Moon.Name = TEXT("Lune");
	Moon.NameEn = TEXT("Moon");
	Moon.Drone = Fake.FakeDrones[0].Id;
	Moon.Gravity = 1.62;
	Moon.bAir = false;
}
