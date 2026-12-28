// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiSimBackend.h"

#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "GameFramework/PlayerController.h"
#include "Widgets/SWidget.h"

static const TCHAR* const TimeTrialId = TEXT("etherfpv.base/contre-la-montre");
static const TCHAR* const FreeId = TEXT("etherfpv.base/vol-libre");
static const TCHAR* const CalmId = TEXT("etherfpv.base/calme");

static APlayerController* FirstPlayer()
{
	return GEngine && GEngine->GameViewport ? GEngine->GetFirstLocalPlayerController(GEngine->GameViewport->GetWorld()) : nullptr;
}

FDroneUiSimBackend::FDroneUiSimBackend(IDroneSimFlight& InSim)
	: Sim(InSim), bBetaflight(InSim.HasBetaflight())
{
	ReadContents();
}

void FDroneUiSimBackend::ReadContents()
{
	SimMaps.Reset();
	SimDrones.Reset();
	SimWeathers.Reset();
	bTimeTrial = false;
	for (const FDroneContent& One : Sim.GetContents())
	{
		auto Fill = [&](FDroneUiContent& Out)
		{
			Out.Id = One.Id;
			Out.Name = One.TitleFr;
			Out.NameEn = One.TitleEn;
			Out.Version = One.Version;
			Out.State = One.State == EDroneContentState::Available ? EDroneUiContent::Available : One.State == EDroneContentState::Missing ? EDroneUiContent::Missing : EDroneUiContent::Refused;
			Out.Problem = One.Problem;
		};
		if (One.Kind == TEXT("map"))
		{
			FDroneUiMap& Map = SimMaps.AddDefaulted_GetRef();
			Fill(Map);
			Map.bValidated = One.bValidated;
		}
		else if (One.Kind == TEXT("drone"))
		{
			FDroneUiDrone& Drone = SimDrones.AddDefaulted_GetRef();
			Fill(Drone);
			Drone.bCalibrated = One.bCalibrated;
		}
		else if (One.Kind == TEXT("weather"))
		{
			FDroneUiWeather& Weather = SimWeathers.AddDefaulted_GetRef();
			Fill(Weather);
			Weather.Wind = One.Wind;
			Weather.Gust = One.Gust;
			Weather.Visibility = One.Visibility;
			Weather.Density = One.Density;
		}
		else if (One.Kind == TEXT("mode") && One.Id == TimeTrialId)
		{
			bTimeTrial = One.State == EDroneContentState::Available;
		}
	}
}

FDroneUiVerdict FDroneUiSimBackend::Check(const FDroneUiChoice& Choice) const
{
	using EKind = FDroneUiVerdict::EKind;
	if (!Sim.GetCatalogError().IsEmpty())
	{
		return { EKind::Refused, 0, { TEXT("refus.texte"), { { TEXT("texte"), Sim.GetCatalogError() } } } };
	}
	if (!SimMaps.Num() || !SimDrones.Num())
	{
		return { EKind::Refused, 0, { TEXT("refus.liste"), {} } };
	}
	if (!bBetaflight)
	{
		return { EKind::Refused, 0, { TEXT("refus.betaflight.absent"), {} } };
	}
	if (Choice.Mode == EDroneUiMode::Free)
	{
		return { EKind::Free };
	}
	// Mêmes règles que `Referee::judge`, qui décide pendant le vol. Ni l'appareil ni le parcours ne sont encore
	// connus ici : le texte ne promet rien. Un parcours d'un seul passage est refusé au lancement, avec sa raison.
	if (Choice.Damage != EDroneUiDamage::Off)
	{
		return { EKind::Unranked };
	}
	if (!Choice.Weather.IsEmpty() && Choice.Weather != CalmId)
	{
		return { EKind::Unranked, 0, { TEXT("verdict.non_classe.meteo"), {} } };
	}
	return { EKind::Ranked, 0, { TEXT("verdict.classe.non_garde"), {} } };
}

void FDroneUiSimBackend::StartFlight(const FDroneUiChoice& Choice)
{
	Sim.Fly(Choice.Drone, Choice.Map, Choice.Weather, Choice.Mode == EDroneUiMode::TimeTrial ? TimeTrialId : FreeId, (int32)Choice.Damage);
}

void FDroneUiSimBackend::EndFlight()
{
	Owner = EOwner::Menu;
	Sim.Leave();
}

void FDroneUiSimBackend::SetPaused(bool bInPaused)
{
	Owner = bInPaused ? EOwner::Pause : EOwner::Flight;
	Sim.SetPaused(bInPaused);
}

TOptional<FDroneUiFlightEvent> FDroneUiSimBackend::Poll()
{
	using EKind = FDroneUiFlightEvent::EKind;
	auto Loading = [](const TCHAR* Key) { return FDroneUiFlightEvent{ EKind::Loading, -1, { Key, {} } }; };
	switch (Sim.Advance())
	{
	case EDroneFlightStep::Reading:
		return Loading(TEXT("chargement.carte"));
	case EDroneFlightStep::Building:
		return Loading(TEXT("chargement.decor"));
	case EDroneFlightStep::Starting:
		return Loading(TEXT("chargement.betaflight"));
	case EDroneFlightStep::Flying:
	{
		if (Owner == EOwner::Menu)
		{
			Owner = EOwner::Flight;
			// La carte vient d'être lue : son contrôle est connu.
			ReadContents();
			return FDroneUiFlightEvent{ EKind::Flying };
		}
		if (Sim.IsStickLost())
		{
			return FDroneUiFlightEvent{ EKind::PauseAsked, -1, { TEXT("pause.manette"), {} } };
		}
		// Une radio est réservée au vol, pas une manette : Options arrive toujours ici.
		const APlayerController* Player = FirstPlayer();
		auto Pressed = [Player](const FKey& Key) { return Player->WasInputKeyJustPressed(Key); };
		const bool bAsked = Owner == EOwner::Flight && Player && (Pressed(EKeys::Escape) || Pressed(EKeys::P) || Pressed(EKeys::Gamepad_Special_Right));
		return FDroneUiFlightEvent{ bAsked ? EKind::PauseAsked : EKind::Flying };
	}
	case EDroneFlightStep::Failed:
		Owner = EOwner::Menu;
		ReadContents();
		return FDroneUiFlightEvent{ EKind::Ended, 1, { TEXT("refus.texte"), { { TEXT("texte"), Sim.GetFailure() } } } };
	default:
		Owner = EOwner::Menu;
		return FDroneUiFlightEvent{ EKind::Ended };
	}
}

void FDroneUiSimBackend::ShareInput(const TSharedRef<SWidget>& Ui)
{
	APlayerController* Player = FirstPlayer();
	if (!Player || (Given == Owner && GivenTo == Player))
	{
		return;
	}
	Given = Owner;
	GivenTo = Player;
	// Une touche tenue pendant le changement ne doit pas rester enfoncée pour le drone.
	Player->FlushPressedKeys();
	if (Owner == EOwner::Flight)
	{
		Player->SetInputMode(FInputModeGameOnly());
	}
	else
	{
		Player->SetInputMode(FInputModeUIOnly().SetWidgetToFocus(Ui));
	}
	Player->bShowMouseCursor = Owner != EOwner::Flight;
	// Rien à voir derrière les menus, sauf le vol en pause.
	GEngine->GameViewport->bDisableWorldRendering = Owner == EOwner::Menu;
}
