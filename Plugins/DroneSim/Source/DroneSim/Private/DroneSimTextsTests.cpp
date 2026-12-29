// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimLibrary.h"
#include "DroneSimTexts.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDroneSimTextsTest, "DroneSim.Textes",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

/** Tout ce que dit le simulateur a son texte dans les deux langues. Les clés sont comparées aussi par scripts/textes-vol.py. */
bool FDroneSimTextsTest::RunTest(const FString&)
{
	TSet<FString> French, English;
	DroneSim::Texts(false).GetKeys(French);
	DroneSim::Texts(true).GetKeys(English);
	TestTrue(TEXT("textes chargés"), French.Num() > 100);
	TestEqual(TEXT("clés absentes d'une langue"), FString::Join(French.Difference(English).Union(English.Difference(French)), TEXT(", ")), FString());

	auto Both = [&](const FString& What, const FString& Fr, const FString& En)
	{
		TestTrue(FString::Printf(TEXT("%s : « %s », « %s »"), *What, *Fr, *En), !Fr.IsEmpty() && !En.IsEmpty() && Fr != En);
	};
	// Mêmes raisons que le simulateur, bit par bit : une raison déplacée tromperait le pilote.
	const DsApi* Api = DroneSim::Api();
	if (!TestNotNull(TEXT("simulateur"), Api))
	{
		return false;
	}
	for (int32 i = 0; i < 32; ++i)
	{
		char Why[512] = {};
		Api->arming_reasons(1u << i, Why, sizeof(Why));
		TestEqual(FString::Printf(TEXT("armement %d"), i), DroneSim::ArmingText(1u << i, false), FString(UTF8_TO_TCHAR(Why)));
		Both(FString::Printf(TEXT("armement %d"), i), DroneSim::ArmingText(1u << i, false), DroneSim::ArmingText(1u << i, true));
	}
	for (uint32 Bit = 1; Bit <= DS_UNRANKED_PHYSICS; Bit <<= 1)
	{
		char Why[512] = {};
		Api->unranked_reasons(Bit, Why, sizeof(Why));
		TestEqual(FString::Printf(TEXT("non classé %u"), Bit), DroneSim::UnrankedText(Bit, false), FString(UTF8_TO_TCHAR(Why)));
		Both(FString::Printf(TEXT("non classé %u"), Bit), DroneSim::UnrankedText(Bit, false), DroneSim::UnrankedText(Bit, true));
	}
	TestTrue(TEXT("rien à dire"), DroneSim::UnrankedText(0, true).IsEmpty() && DroneSim::ArmingText(0, true).IsEmpty());

	TSet<FString> Seen;
	for (int32 Code = DS_ERROR_INTERNAL; Code <= DS_ERROR_NETWORK; ++Code)
	{
		const FString En = DroneSim::RefusalText(Code, TEXT("refus.vol"), true);
		Both(FString::Printf(TEXT("refus %d"), Code), DroneSim::RefusalText(Code, TEXT("refus.vol"), false), En);
		TestTrue(TEXT("refus propre"), En != DroneSim::Said(TEXT("refus.vol"), true) && !Seen.Contains(En));
		Seen.Add(En);
	}
	TestEqual(TEXT("refus nommé"), DroneSim::RefusalText(DS_ERROR_FAILED, TEXT("refus.drone"), true, TEXT("etherfpv.base/absent")), FString(TEXT("Drone refused: etherfpv.base/absent. Choose another drone")));

	auto Event = [&](uint32 Kind, uint64 Object, double First = 0, double Second = 0)
	{
		DsEvent One = {};
		One.kind = Kind;
		One.object = Object;
		One.data[0] = First;
		One.data[1] = Second;
		// Un texte du simulateur ne doit jamais passer tel quel.
		FCStringAnsi::Strncpy(reinterpret_cast<char*>(One.text), "brut", sizeof(One.text));
		const FString Fr = DroneSim::EventText(One, false, TEXT("X")), En = DroneSim::EventText(One, true, TEXT("X"));
		Both(FString::Printf(TEXT("événement %u, %llu"), Kind, Object), Fr, En);
		TestFalse(TEXT("texte brut"), Fr.Contains(TEXT("brut")) || En.Contains(TEXT("brut")));
		return Fr;
	};
	for (const uint32 Kind : { DS_EVENT_REFUSED, DS_EVENT_FC_CRASHED, DS_EVENT_FC_SILENT, DS_EVENT_SETTINGS, DS_EVENT_RECORDING_STOPPED, DS_EVENT_FAILED, DS_EVENT_REQUEST_FAILED, DS_EVENT_WEATHER })
	{
		Event(Kind, 0);
	}
	for (const uint32 Why : { DS_RETURN_UNSTABLE, DS_RETURN_FELL })
	{
		Event(DS_EVENT_PHASE, DS_PHASE_RESPAWNING, Why);
	}
	for (const uint64 What : { DS_GAME_LEFT_MAP, DS_GAME_UPRIGHT, DS_GAME_NO_ROOM })
	{
		Event(DS_EVENT_GAME, What);
	}
	for (const uint64 What : { DS_WORLD_NO_AIR, DS_WORLD_SETTINGS_KEPT })
	{
		Event(DS_EVENT_WORLD, What);
	}
	for (const uint64 What : { DS_NETWORK_OPEN, DS_NETWORK_NO_CONFIGURATOR })
	{
		Event(DS_EVENT_NETWORK, What);
	}
	for (const uint64 What : { DS_RADIO_CALIBRATED, DS_RADIO_DEFAULT, DS_RADIO_PROBLEM })
	{
		Event(DS_EVENT_RADIO, What);
	}
	for (uint32 Note = DS_NOTE_FILE; Note <= DS_NOTE_DEVICE; ++Note)
	{
		Event(DS_EVENT_RECORD, DS_RECORD_NOTE, Note);
	}
	for (const double After : { 0.3, 1.0 })
	{
		for (int32 Rotor = 0; Rotor < 4; ++Rotor)
		{
			for (const uint64 Part : { DS_PART_BLADE, DS_PART_MOTOR, DS_PART_ARM })
			{
				Event(DS_EVENT_DAMAGE, Part + Rotor, 0, After);
			}
		}
		for (const uint64 Part : { DS_PART_FRAME, DS_PART_CELLS, DS_PART_STRAP })
		{
			Event(DS_EVENT_DAMAGE, Part, 0, After);
		}
	}
	TestEqual(TEXT("moteur avant gauche"), Event(DS_EVENT_DAMAGE, DS_PART_MOTOR + 3, 0, 1), FString(TEXT("Moteur avant gauche bloqué")));
	TestEqual(TEXT("pale"), Event(DS_EVENT_DAMAGE, DS_PART_BLADE + 1, 0, 0.3), FString(TEXT("Hélice avant droite abîmée : 30 % d'une pale en moins")));
	return true;
}

#endif
