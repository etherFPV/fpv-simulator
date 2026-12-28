// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

struct DsEvent;

namespace DroneSim
{
using FTextValues = TMap<FString, FString>;

/** Au chargement du module, avant tout texte. */
void LoadTexts();
/** Clé et texte d'une langue, lus dans `Resources/Textes`. */
const TMap<FString, FString>& Texts(bool bEnglish);
/** Langue du menu, ou `-DroneAnglais`. Pour ce qui se dit hors d'un vol. Tout thread. */
bool IsEnglish();
/** Texte de la clé, où `{nom}` est remplacé par sa valeur. Clé absente : erreur au journal, et la clé elle-même. */
FString Said(const TCHAR* Key, bool bEnglish, const FTextValues& Values = {});

/** Pourquoi le simulateur a refusé : d'après son code s'il en dit assez, sinon le texte de `Otherwise`, où `{nom}` est `Name`. */
FString RefusalText(int32 Code, const TCHAR* Otherwise, bool bEnglish, const FString& Name = FString());
/** Raisons de Betaflight qui empêchent d'armer. */
FString ArmingText(uint32 Blocks, bool bEnglish);
/** Raisons `DS_UNRANKED_*`. */
FString UnrankedText(uint32 Bits, bool bEnglish);
/** Ce qu'un événement dit au pilote, ou vide. `Name` : la radio, ou le monde. Les nouvelles de course ont leur propre place. */
FString EventText(const DsEvent& Event, bool bEnglish, const FString& Name);
}
