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
