// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Async/Future.h"
#include "CoreMinimal.h"

struct DsCatalog;
struct DsSession;

/** Établi : le drone est posé, USB branché, batterie débranchée. Son Betaflight tourne et son vrai logiciel peut s'y connecter ; aucun moteur ne tourne. Détruire cet objet avant un vol. Aucun appel n'attend. */
class DRONESIM_API FDroneSimBench
{
public:
	/** Mêmes valeurs que `DS_APP_*`. */
	enum class EApp : uint8 { Unknown, Free, Connected };
	/** Mêmes valeurs que `DS_SAVED_*`. */
	enum class ESaved : uint8 { Unchanged, Kept, Restored };
	struct FView
	{
		/** `bFailed` : rien ne tourne, la raison est au journal. */
		bool bFailed = false;
		/** Betaflight répond. Faux au départ, et le temps d'un redémarrage. */
		bool bReady = false;
		EApp App = EApp::Unknown;
		/** Ce que Betaflight demande à chaque moteur, de 0 à 1. */
		float Motors[4] = {};
		/** Compte ce que Betaflight a laissé de ses réglages, le dernier étant `Last` : sauvegarde, reprise après une coupure, ou redémarrage sans rien. */
		int32 News = 0;
		ESaved Last = ESaved::Unchanged;
		/** Heure ici de la dernière sauvegarde gardée ; 0 : aucune. */
		FDateTime When = FDateTime(0);
		/** Un réglage nécessaire au vol manque depuis la dernière sauvegarde. */
		bool bRepair = false;
		/** Interrupteur d'armement levé depuis l'ouverture : les manches n'iront à Betaflight qu'une fois baissé. */
		bool bSwitch = false;
		/** Le port du logiciel est déjà pris sur cette machine. */
		bool bShut = false;
		/** Betaflight n'a pas pu être isolé : tout le réseau local peut le joindre. */
		bool bOpenNetwork = false;
	};
	struct FSetup
	{
		const DsCatalog* Catalog = nullptr;
		/** `World` : vide pour la Terre. `Device` : radio ou manette du pilote, vide pour la première. */
		FString Drone, World, Device;
		FString Betaflight, Workdir, Calibrations;
	};

	/** S'ouvre dans un autre fil, après Before. À la destruction, OnClose reçoit la fin de l'arrêt de Betaflight. */
	static TUniquePtr<FDroneSimBench> Open(const FSetup& Setup, const TSharedFuture<void>& Before, TFunction<void(const TSharedFuture<void>&)> OnClose);
	const TSharedFuture<DsSession*>& GetOpening() const { return Opening; }
	~FDroneSimBench();
	FDroneSimBench(const FDroneSimBench&) = delete;
	FDroneSimBench& operator=(const FDroneSimBench&) = delete;

	/** À chaque image : prend aussi les nouvelles de Betaflight. */
	const FView& Read();

	/** Le logiciel officiel installé sur cette machine, ou vide. `DRONE_BETAFLIGHT_APP` le donne s'il est ailleurs. Lit le disque. */
	static FString FindApp();
	/** Le jeu ne l'arrête jamais, et ne change aucune de ses options. */
	static bool OpenApp(const FString& App, const FString& Arguments = FString());
	/** Ouvre cette adresse dans le navigateur. Faux : aucun moyen de l'ouvrir. */
	static bool OpenSite(const FString& Address);

private:
	FDroneSimBench() = default;
	/** Nul tant que rien n'est ouvert, ou après un échec. */
	DsSession* Session() const { return Opening.IsReady() ? Opening.Get() : nullptr; }
	TSharedFuture<DsSession*> Opening;
	TFunction<void(const TSharedFuture<void>&)> OnClose;
	double NextOwnerRequest = 0;
	FView View;
};
