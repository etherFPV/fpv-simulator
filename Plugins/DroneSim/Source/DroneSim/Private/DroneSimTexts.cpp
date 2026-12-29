// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimTexts.h"

#include "Dom/JsonObject.h"
#include "DroneSimFlight.h"
#include "DroneSimLibrary.h"
#include "Interfaces/IPluginManager.h"
#include "Misc/FileHelper.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#include <atomic>

/** Français, puis anglais. Plus rien ne les change après le chargement du module. */
static TMap<FString, FString> GTexts[2];
static std::atomic<bool> GEnglish = false;

void DroneSim::LoadTexts()
{
	const FString Folder = IPluginManager::Get().FindPlugin(TEXT("DroneSim"))->GetBaseDir() / TEXT("Resources/Textes");
	for (const bool bEnglish : { false, true })
	{
		const FString File = Folder / (bEnglish ? TEXT("en.json") : TEXT("fr.json"));
		FString Content;
		TSharedPtr<FJsonObject> Json;
		if (!FFileHelper::LoadFileToString(Content, *File) || !FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Content), Json) || !Json)
		{
			UE_LOG(LogDroneSim, Error, TEXT("Textes illisibles : %s"), *File);
			continue;
		}
		for (const auto& Entry : Json->Values)
		{
			GTexts[bEnglish].Add(FString(Entry.Key), Entry.Value->AsString());
		}
	}
}

const TMap<FString, FString>& DroneSim::Texts(bool bEnglish)
{
	return GTexts[bEnglish];
}

void DroneSim::SetEnglish(bool bEnglish)
{
	GEnglish = bEnglish;
}

bool DroneSim::IsEnglish()
{
	return GEnglish;
}

FString DroneSim::Said(const TCHAR* Key, bool bEnglish, const FTextValues& Values)
{
	const FString* Text = GTexts[bEnglish].Find(Key);
	if (!Text)
	{
		UE_LOG(LogDroneSim, Error, TEXT("Texte absent : %s"), Key);
		return Key;
	}
	if (!Values.Num())
	{
		return *Text;
	}
	FStringFormatNamedArguments Args;
	for (const auto& [Name, Value] : Values)
	{
		Args.Add(Name, Value);
	}
	return FString::Format(**Text, Args);
}

/** Texte de chaque bit levé, dans l'ordre des clés. */
static FString EachBit(uint32 Bits, TConstArrayView<const TCHAR*> Keys, const TCHAR* Between, bool bEnglish)
{
	TArray<FString> Out;
	for (int32 i = 0; i < 32; ++i)
	{
		if (Bits & (1u << i))
		{
			Out.Add(DroneSim::Said(Keys.IsValidIndex(i) ? Keys[i] : TEXT("armement.inconnu"), bEnglish));
		}
	}
	return FString::Join(Out, Between);
}

FString DroneSim::ArmingText(uint32 Blocks, bool bEnglish)
{
	// Un bit par raison, dans l'ordre de Betaflight.
	static const TCHAR* const Keys[] = {
		TEXT("armement.gyroscope"), TEXT("armement.failsafe"), TEXT("armement.radio"), TEXT("armement.radio_revenue"), TEXT("armement.interrupteur_failsafe"),
		TEXT("armement.decollage"), TEXT("armement.crash"), TEXT("armement.gaz"), TEXT("armement.incline"), TEXT("armement.demarrage"),
		TEXT("armement.prearmement"), TEXT("armement.processeur"), TEXT("armement.etalonnage"), TEXT("armement.cli"), TEXT("armement.menu"),
		TEXT("armement.telemetrie"), TEXT("armement.configurator"), TEXT("armement.paralysie"), TEXT("armement.gps"), TEXT("armement.retour_gps"),
		TEXT("armement.dshot"), TEXT("armement.redemarrage"), TEXT("armement.dshot_defaut"), TEXT("armement.accelerometre"), TEXT("armement.protocole"),
		TEXT("armement.tortue"), TEXT("armement.altitude"), TEXT("armement.position"), TEXT("armement.pilote_auto"), TEXT("armement.interrupteur"),
	};
	return EachBit(Blocks, Keys, TEXT(", "), bEnglish);
}

FString DroneSim::UnrankedText(uint32 Bits, bool bEnglish)
{
	// Dans l'ordre des bits `DS_UNRANKED_*`.
	static const TCHAR* const Keys[] = { TEXT("classe.ralentie"), TEXT("classe.gelee"), TEXT("classe.degats"), TEXT("classe.meteo"),
		TEXT("classe.monde"), TEXT("classe.appareil"), TEXT("classe.mode"), TEXT("classe.drone") };
	return EachBit(Bits, Keys, TEXT(" ; "), bEnglish);
}

FString DroneSim::RefusalText(int32 Code, const TCHAR* Otherwise, bool bEnglish, const FString& Name)
{
	auto Key = [&]
	{
		switch (Code)
		{
		case DS_ERROR_INTERNAL:
			return TEXT("refus.interne");
		case DS_ERROR_RACE_WIND:
			return TEXT("refus.course.vent");
		case DS_ERROR_RACE_CONTENT:
			return TEXT("refus.course.contenu");
		case DS_ERROR_RACE_WEATHER:
			return TEXT("refus.course.meteo");
		case DS_ERROR_RACE_PROGRAM:
			return TEXT("refus.course.programme");
		case DS_ERROR_AIR:
			return TEXT("refus.air");
		case DS_ERROR_WIND:
			return TEXT("refus.vent");
		case DS_ERROR_LESSON:
			return TEXT("refus.lecon");
		case DS_ERROR_NETWORK:
			return TEXT("refus.reseau");
		default:
			return Otherwise;
		}
	};
	return Said(Key(), bEnglish, { { TEXT("nom"), Name } });
}

static FString DamageText(const DsEvent& Event, bool bEnglish)
{
	const bool bBroken = Event.data[1] >= 1;
	// Le rang du rotor suit le numéro de la pièce, sauf pour le châssis et la batterie.
	const bool bRotor = Event.object < DS_PART_FRAME;
	static const TCHAR* const Rotors[] = { TEXT("rotor.arriere_droite"), TEXT("rotor.avant_droite"), TEXT("rotor.arriere_gauche"), TEXT("rotor.avant_gauche") };
	const TCHAR* Key;
	switch (bRotor ? Event.object / DS_PART_MOTOR * DS_PART_MOTOR : Event.object)
	{
	case DS_PART_BLADE:
		Key = bBroken ? TEXT("degat.pale_perdue") : TEXT("degat.pale");
		break;
	case DS_PART_MOTOR:
		Key = bBroken ? TEXT("degat.moteur_bloque") : TEXT("degat.moteur");
		break;
	case DS_PART_ARM:
		Key = bBroken ? TEXT("degat.bras_rompu") : TEXT("degat.bras");
		break;
	case DS_PART_FRAME:
		Key = bBroken ? TEXT("degat.chassis_casse") : TEXT("degat.chassis");
		break;
	case DS_PART_CELLS:
		Key = bBroken ? TEXT("degat.batterie_detruite") : TEXT("degat.batterie");
		break;
	default:
		Key = bBroken ? TEXT("degat.batterie_ejectee") : TEXT("degat.sangle");
		break;
	}
	return DroneSim::Said(Key, bEnglish, { { TEXT("rotor"), bRotor ? DroneSim::Said(Rotors[Event.object % 4], bEnglish) : FString() }, { TEXT("part"), FString::Printf(TEXT("%.0f"), 100 * Event.data[1]) } });
}

FString DroneSim::EventText(const DsEvent& Event, bool bEnglish, const FString& Name)
{
	const FTextValues Named = { { TEXT("nom"), Name } };
	switch (Event.kind)
	{
	case DS_EVENT_PHASE:
		return Event.data[0] == DS_RETURN_UNSTABLE ? Said(TEXT("evenement.instable"), bEnglish)
			: Event.data[0] == DS_RETURN_FELL	   ? Said(TEXT("evenement.tombe"), bEnglish)
												   : FString();
	case DS_EVENT_DAMAGE:
		return DamageText(Event, bEnglish);
	case DS_EVENT_REFUSED:
		return Said(TEXT("evenement.desarmer"), bEnglish);
	case DS_EVENT_FC_CRASHED:
		return Said(TEXT("evenement.betaflight_arrete"), bEnglish);
	case DS_EVENT_FC_SILENT:
		return Said(TEXT("evenement.betaflight_muet"), bEnglish);
	case DS_EVENT_SETTINGS:
		return Said(TEXT("evenement.reglages"), bEnglish);
	case DS_EVENT_RECORDING_STOPPED:
		return Said(TEXT("evenement.enregistrement"), bEnglish);
	case DS_EVENT_FAILED:
		return Said(TEXT("evenement.arrete"), bEnglish);
	case DS_EVENT_REQUEST_FAILED:
		return Said(TEXT("evenement.carte"), bEnglish);
	case DS_EVENT_WORLD:
		return Said(Event.object == DS_WORLD_NO_AIR ? TEXT("evenement.sans_air") : TEXT("evenement.reglages_gardes"), bEnglish, Named);
	case DS_EVENT_WEATHER:
		// Sans texte : le vent demandé souffle, rien à dire.
		return Event.text[0] ? Said(TEXT("evenement.vent_simplifie"), bEnglish) : FString();
	case DS_EVENT_NETWORK:
		return Said(Event.object == DS_NETWORK_OPEN ? TEXT("evenement.reseau_ouvert") : TEXT("evenement.sans_configurator"), bEnglish);
	case DS_EVENT_RADIO:
		return Said(Event.object == DS_RADIO_CALIBRATED ? TEXT("radio.etalonnee") : Event.object == DS_RADIO_DEFAULT ? TEXT("radio.defaut") : TEXT("radio.probleme"), bEnglish, Named);
	case DS_EVENT_RECORD:
	{
		// Dans l'ordre de `DS_NOTE_*`. Un record battu ou un essai gardé s'affichent ailleurs.
		static const TCHAR* const Notes[] = { TEXT("record.fichier"), TEXT("record.non_ecrit"), TEXT("record.disque"), TEXT("record.ralenti"), TEXT("record.sans_fantome"), TEXT("record.appareil") };
		const int32 Note = FMath::Clamp(int32(Event.data[0]), 0, int32(UE_ARRAY_COUNT(Notes)) - 1);
		return Event.object == DS_RECORD_NOTE ? Said(Notes[Note], bEnglish) : FString();
	}
	case DS_EVENT_GAME:
		switch (Event.object)
		{
		case DS_GAME_LEFT_MAP:
			return Said(TEXT("evenement.sorti"), bEnglish);
		case DS_GAME_UPRIGHT:
			return Said(Event.data[0] > 0 ? TEXT("evenement.redresse_tour") : TEXT("evenement.redresse"), bEnglish, { { TEXT("secondes"), FString::Printf(TEXT("%.0f"), Event.data[0]) } });
		case DS_GAME_NO_ROOM:
			return Said(TEXT("evenement.pas_de_place"), bEnglish);
		default:
			break;
		}
		break;
	case DS_EVENT_RACE:
	case DS_EVENT_DUEL:
		return FString();
	default:
		break;
	}
	// Un événement plus récent que ce fichier : son texte brut vaut mieux que le silence.
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Event.text));
}
