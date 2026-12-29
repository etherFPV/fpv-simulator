// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "Modules/ModuleManager.h"

#if !WITH_EDITOR
#include "IPlatformFilePak.h"
#include "Misc/DelayedAutoRegister.h"

/** Unreal charge seul tout conteneur posé dans `Saved/Paks`, dans le dossier du joueur. Ici, il ne regarde que ceux livrés
 * avec le jeu : le motif s'applique au chemin entier, et tout autre dossier a un chemin qui commence autrement.
 * Essai : `scripts/essai-paquet.sh`, partie `saved-paks`. */
static FDelayedAutoRegisterHelper OnlyOurPaks(EDelayedRegisterRunPhase::StartOfEnginePreInit, []
	{ FPakPlatformFile::SetMountStartupPaksWildCard(TEXT("../../../DroneSimul/Content/Paks/*.pak")); });
#endif

IMPLEMENT_PRIMARY_GAME_MODULE(FDefaultGameModuleImpl, DroneSimul, "DroneSimul");
