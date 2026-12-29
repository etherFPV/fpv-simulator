// Copyright 2026 etherFPV contributors. Apache-2.0.
/** « Établi » : le drone posé, USB branché, et le vrai logiciel Betaflight qui s'y connecte. */
#include "DroneUiModel.h"

/** Où prendre le logiciel officiel : le jeu ne le télécharge jamais. */
static const TCHAR* const OfficialAddress = TEXT("https://github.com/betaflight/betaflight-app/releases");
/** Le site officiel, qui se connecte seul à l'adresse donnée. Le relais du jeu n'accepte que ce site : `drone-bf-link/src/web.rs`. */
static const TCHAR* const OfficialSite = TEXT("https://app.betaflight.com/?connect=ws://127.0.0.1:5761");

FString FDroneUiModel::BenchValue(int32 Row) const
{
	switch ((EDroneUiBenchRow)Row)
	{
	case EDroneUiBenchRow::App:
		return Texts.Get(Plugged.bInstalled ? TEXT("reglages.ouvrir") : TEXT("etabli.installer"));
	case EDroneUiBenchRow::Web:
	case EDroneUiBenchRow::Quick:
		return Texts.Get(TEXT("reglages.ouvrir"));
	case EDroneUiBenchRow::Usb:
		return Texts.Get(Plugged.bFailed ? TEXT("etabli.echec") : Plugged.bReady ? TEXT("etabli.branche") : TEXT("etabli.branchement"));
	case EDroneUiBenchRow::Link:
		return Texts.Get(Plugged.bShut ? TEXT("etabli.occupe") : Plugged.App == EDroneUiApp::Connected ? TEXT("etabli.connecte") : Plugged.App == EDroneUiApp::Free ? TEXT("etabli.libre") : TEXT("commun.vide"));
	case EDroneUiBenchRow::Save:
		return Plugged.When.GetTicks() ? Plugged.When.ToString(TEXT("%H:%M:%S")) : Texts.Get(TEXT("etabli.aucune"));
	case EDroneUiBenchRow::Motors:
		return FString::Printf(TEXT("%d · %d · %d · %d %%"), Plugged.Motors[0], Plugged.Motors[1], Plugged.Motors[2], Plugged.Motors[3]);
	default:
		return Texts.Get(FString::Printf(TEXT("etabli.%d.valeur"), Row));
	}
}

const TCHAR* FDroneUiModel::FailureKey() const
{
	return Plugged.Last == EDroneUiSaved::Restored ? TEXT("etabli.reprise.arret") : TEXT("etabli.echec.detail");
}

FString FDroneUiModel::BenchSubtitle() const
{
	const EDroneUiBenchRow Row = (EDroneUiBenchRow)Selected();
	const TCHAR* Key = Row == EDroneUiBenchRow::App && !Plugged.bInstalled ? TEXT("etabli.installer.detail")
		: Row == EDroneUiBenchRow::Web && Plugged.bShut					   ? TEXT("etabli.occupe.detail")
		: Row == EDroneUiBenchRow::Web && Plugged.bOpenNetwork			   ? TEXT("etabli.site.ferme")
		: Row == EDroneUiBenchRow::Usb && Plugged.bFailed				   ? FailureKey()
		: Row == EDroneUiBenchRow::Link && Plugged.bShut				   ? TEXT("etabli.occupe.detail")
		: Row == EDroneUiBenchRow::Link && Plugged.bOpenNetwork			   ? TEXT("betaflight.reseau")
		: Row == EDroneUiBenchRow::Motors && Plugged.bSwitch			   ? TEXT("etabli.interrupteur")
																		   : nullptr;
	return Texts.Get(Key ? FString(Key) : FString::Printf(TEXT("etabli.%d.detail"), Selected()));
}

void FDroneUiModel::BenchAccept()
{
	const EDroneUiBenchRow Row = (EDroneUiBenchRow)Selected();
	const bool bConnected = Plugged.App == EDroneUiApp::Connected;
	if (Row == EDroneUiBenchRow::Quick)
	{
		if (bConnected)
		{
			// Ouvrir ces réglages débranche l'USB.
			Notify({ TEXT("etabli.encore"), {} });
			return;
		}
		OpenMore(EDroneUiScreen::Betaflight);
	}
	else if (Row == EDroneUiBenchRow::Web)
	{
		if (!bConnected && (Plugged.bShut || Plugged.bOpenNetwork))
		{
			// Sans le relais du jeu, personne ne parle WebSocket sur ce port.
			Notify({ Plugged.bShut ? TEXT("etabli.occupe.detail") : TEXT("etabli.site.ferme"), {} });
			return;
		}
		const bool bOpened = !bConnected && Backend->OpenSite(OfficialSite);
		if (!bConnected && !bOpened)
		{
			Backend->Copy(OfficialSite);
		}
		Notify({ bConnected ? TEXT("etabli.deja") : bOpened ? TEXT("etabli.site") : TEXT("etabli.site.refuse"), {} });
	}
	else if (Row == EDroneUiBenchRow::App)
	{
		if (!Plugged.bInstalled && !bConnected)
		{
			Plugged.bInstalled = Backend->FindApp();
		}
		if (!Plugged.bInstalled)
		{
			Backend->Copy(OfficialAddress);
		}
		Notify({ bConnected ? TEXT("etabli.deja") : !Plugged.bInstalled ? TEXT("etabli.copie") : Backend->OpenApp() ? TEXT("etabli.ouvert") : TEXT("etabli.refuse"), {} });
	}
}

void FDroneUiModel::BenchBack()
{
	if (Plugged.App == EDroneUiApp::Connected && !bLeaveDraft)
	{
		bLeaveDraft = true;
		Notify({ TEXT("etabli.quitter"), {} });
	}
	else if (bFromHangar)
	{
		BackToSettings();
	}
	else
	{
		Open(EDroneUiScreen::Betaflight);
	}
}

void FDroneUiModel::KeepBench(bool bKeep)
{
	if (bKeep == bBench)
	{
		return;
	}
	bBench = bKeep;
	Plugged = {};
	bLeaveDraft = false;
	const FDroneUiWorld* World = OtherWorld();
	Backend->KeepBench(bKeep, World ? World->Drone : Pilot.Choice.Drone, Pilot.Choice.World, Pilot.Device);
}

void FDroneUiModel::SyncBench()
{
	if (!bBench)
	{
		return;
	}
	const FDroneUiBench Now = Backend->Bench(), Before = Plugged;
	if (Now == Before)
	{
		return;
	}
	++Changes;
	Plugged = Now;
	if (Now.bFailed && !Before.bFailed)
	{
		Notify({ FailureKey(), {} });
	}
	else if (Now.bRepair && !Before.bRepair)
	{
		Notify({ TEXT("etabli.reparer"), {} });
	}
	else if (Now.News > Before.News)
	{
		Notify({ Now.Last == EDroneUiSaved::Restored ? TEXT("etabli.reprise") : Now.Last == EDroneUiSaved::Kept ? TEXT("etabli.gardee") : TEXT("etabli.identique"), {} });
	}
	else if (Now.bSwitch && !Before.bSwitch)
	{
		Notify({ TEXT("etabli.interrupteur"), {} });
	}
	else if (Now.bShut && !Before.bShut)
	{
		Notify({ TEXT("etabli.occupe.detail"), {} });
	}
	else if (Now.bOpenNetwork && !Before.bOpenNetwork)
	{
		Notify({ TEXT("betaflight.reseau"), {} });
	}
}
