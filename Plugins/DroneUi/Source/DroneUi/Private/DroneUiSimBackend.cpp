// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiSimBackend.h"

#include "DroneSimControls.h"
#include "DroneSimBench.h"
#include "DroneSimTuner.h"
#include "DroneSimWorkshop.h"
#include "DroneUiPrefs.h"
#include "DroneUiSimExtensions.h"
#include "DroneUiStyle.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "GameFramework/PlayerController.h"
#include "Widgets/SWidget.h"

static const TCHAR* const TimeTrialId = TEXT("etherfpv.base/contre-la-montre");
static const TCHAR* const VersusId = TEXT("etherfpv.base/course-ordinateur");
static const TCHAR* const DuelId = TEXT("etherfpv.base/duel-ordinateur");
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
	SimWorlds.Reset();
	bTimeTrial = bVersus = bDuel = false;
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
			Out.bCommunity = One.bCommunity;
		};
		if (One.Kind == TEXT("map"))
		{
			FDroneUiMap& Map = SimMaps.AddDefaulted_GetRef();
			Fill(Map);
			Map.bValidated = One.bValidated;
			Map.Looks = One.Looks;
			Map.Drone = One.Drone;
		}
		else if (One.Kind == TEXT("drone"))
		{
			FDroneUiDrone& Drone = SimDrones.AddDefaulted_GetRef();
			Fill(Drone);
			Drone.bCalibrated = One.bCalibrated;
			Drone.EarthProblem = One.EarthProblem;
			Drone.Mass = One.Mass;
			Drone.Cells = One.Cells;
			Drone.Width = One.Width;
			Drone.bCheckFailed = One.bCheckFailed;
		}
		else if (One.Kind == TEXT("weather"))
		{
			FDroneUiWeather& Weather = SimWeathers.AddDefaulted_GetRef();
			Fill(Weather);
			Weather.Wind = One.Wind;
			Weather.Gust = One.Gust;
			Weather.Visibility = One.Visibility;
			Weather.Density = One.Density;
			Weather.bOwnSky = One.bOwnSky;
			Weather.Fall = One.Precipitation == 1 ? FDroneUiWeather::EFall::Rain : One.Precipitation == 2 ? FDroneUiWeather::EFall::Snow : FDroneUiWeather::EFall::None;
			Weather.FallRate = One.PrecipitationRate;
		}
		else if (One.Kind == TEXT("world"))
		{
			FDroneUiWorld& World = SimWorlds.AddDefaulted_GetRef();
			Fill(World);
			World.Drone = One.World.Drone;
			World.AboutFr = One.World.AboutFr;
			World.AboutEn = One.World.AboutEn;
			World.Gravity = One.World.Gravity;
			World.WindMax = One.World.WindMax;
			World.bAir = One.World.Density > 0;
		}
		else if (One.Kind == TEXT("mode") && One.Id == TimeTrialId)
		{
			bTimeTrial = One.State == EDroneContentState::Available;
		}
		else if (One.Kind == TEXT("mode") && One.Id == VersusId)
		{
			bVersus = One.State == EDroneContentState::Available && Sim.HasRivals();
		}
		else if (One.Kind == TEXT("mode") && One.Id == DuelId)
		{
			bDuel = One.State == EDroneContentState::Available && Sim.HasRivals();
			Arena = bDuel ? Sim.DuelMap() : FString();
		}
	}
}

TSharedPtr<IDroneUiExtensions> FDroneUiSimBackend::Extensions()
{
	if (!Library)
	{
		// Le modèle garde cette page et ce pont ensemble : `this` vit au moins aussi longtemps qu'elle.
		Library = MakeShared<FDroneUiSimExtensions>(Sim.GetPlayerFolder(), [this] { return Owner == EOwner::Menu && !bStarting; }, [this]
			{
				if (!Sim.ReopenContents())
				{
					return false;
				}
				ReadContents();
				return true;
			});
	}
	return Library;
}

static FDroneFlightChoice ForSim(const FDroneUiChoice& Choice)
{
	FDroneFlightChoice Out{ Choice.Drone, Choice.Map, Choice.Weather, Choice.Mode == EDroneUiMode::TimeTrial ? TimeTrialId : FreeId, (int32)Choice.Damage };
	if (Choice.Mode == EDroneUiMode::Versus)
	{
		Out.Mode = VersusId;
		Out.Rivals = Choice.Rivals;
		Out.Level = Choice.Level;
	}
	else if (Choice.Mode == EDroneUiMode::Duel)
	{
		Out.Mode = DuelId;
		Out.Rivals = 1;
		Out.Level = Choice.Level;
		Out.Cone = Choice.Cone;
		// « Calme » est la seule météo permise, et le simulateur n'en veut aucune.
		Out.Weather.Reset();
	}
	Out.World = Choice.World;
	return Out;
}

bool FDroneUiSimBackend::RivalsFly(const FString& Map, const FString& Drone) const
{
	return Sim.RivalsFly(Map, Drone);
}

FDroneUiVerdict FDroneUiSimBackend::Check(const FDroneUiChoice& Choice) const
{
	using EKind = FDroneUiVerdict::EKind;
	if (!Sim.GetCatalogError().IsEmpty())
	{
		return { EKind::Refused, { TEXT("refus.texte"), { { TEXT("texte"), Sim.GetCatalogError() } } } };
	}
	if (!SimMaps.Num() || !SimDrones.Num())
	{
		return { EKind::Refused, { TEXT("refus.liste"), {} } };
	}
	if (!bBetaflight)
	{
		return { EKind::Refused, { TEXT("refus.betaflight.absent"), {} } };
	}
	if (Choice.Mode == EDroneUiMode::Duel)
	{
		return Choice.Weather.IsEmpty() || Choice.Weather == CalmId ? FDroneUiVerdict{ EKind::Duel } : FDroneUiVerdict{ EKind::Refused, { TEXT("refus.duel.meteo"), {} } };
	}
	const bool bFree = Choice.Mode == EDroneUiMode::Free;
	const FDroneUiWeather* Weather = SimWeathers.FindByPredicate([&](const FDroneUiWeather& W) { return W.Id == Choice.Weather; });
	const bool bWindy = Weather && !Weather->IsCalm();
	if (bFree && !bWindy)
	{
		return { EKind::Free };
	}
	// Une course n'a pas de record : la même lecture ne sert qu'au vent des murs.
	FDroneUiChoice Asked = Choice;
	if (Choice.Mode == EDroneUiMode::Versus)
	{
		Asked.Mode = EDroneUiMode::TimeTrial;
	}
	// Nul tant que la carte et les records se lisent : le menu redemande à chaque image.
	const FDroneRecords* Found = Sim.ReadRecords(ForSim(Asked));
	using EWalls = FDroneUiVerdict::EWalls;
	const EWalls Walls = !bWindy ? EWalls::Hidden : !Found ? EWalls::Reading : Found->bWallWind ? EWalls::Felt : Found->Error.IsEmpty() ? EWalls::Open : EWalls::Hidden;
	if (bFree)
	{
		FDroneUiVerdict Out{ EKind::Free };
		Out.Walls = Walls;
		return Out;
	}
	if (Choice.Mode == EDroneUiMode::Versus)
	{
		// Le menu refuse lui-même les cartes sans tracé, donc sans parcours, et nomme les autres.
		FDroneUiVerdict Out{ EKind::Versus };
		Out.Walls = Walls;
		return Out;
	}
	if (Found && !Found->bHasCourse)
	{
		return { EKind::Refused, { TEXT("refus.parcours"), {} } };
	}
	if (Found && Found->bTooBig)
	{
		return { EKind::Refused, { TEXT("refus.trop_grand"), {} } };
	}
	// Mêmes règles que `Referee::judge`, qui décide pendant le vol. L'appareil n'est pas encore connu ici :
	// le texte ne promet rien.
	FDroneUiVerdict Out{ EKind::Ranked, { TEXT("verdict.classe.appareil"), {} } };
	if (Choice.Damage != EDroneUiDamage::Off && (!Found || Found->bCanBeDamaged))
	{
		Out = { EKind::Unranked };
	}
	else if (!Choice.Weather.IsEmpty() && Choice.Weather != CalmId)
	{
		Out = { EKind::Unranked, { TEXT("verdict.non_classe.meteo"), {} } };
	}
	else if (const FDroneUiWorld* World = SimWorlds.FindByPredicate([&](const FDroneUiWorld& W) { return W.Id == Choice.World; }); World && World->bCommunity)
	{
		Out = { EKind::Unranked, { TEXT("verdict.non_classe.monde"), {} } };
	}
	else if (!Choice.Drone.StartsWith(TEXT("etherfpv.base/")))
	{
		Out = { EKind::Unranked, { TEXT("verdict.non_classe.drone"), {} } };
	}
	Out.Walls = Walls;
	using ERecords = FDroneUiVerdict::ERecords;
	Out.Records = !Found ? ERecords::Reading : Found->Error.IsEmpty() ? ERecords::Read : ERecords::Failed;
	if (Found)
	{
		Out.Problem = Found->Error;
		Out.bOtherMap = Found->bOtherMap;
		for (const FDroneRecord& One : Found->Best)
		{
			Out.Best.Add({ double(One.Ns / 1000000) / 1000, One.bAssisted, One.bGamepad });
		}
	}
	return Out;
}

void FDroneUiSimBackend::StartFlight(const FDroneUiPrefs& Prefs, const FString& Look)
{
	Sim.SetOptions(ForFlight(Prefs));
	Sim.Fly(ForSim(Prefs.Choice), { Prefs.bGhost ? DroneUiStyle::Theme(Prefs.bNight, Prefs.Options[EDroneUiOption::Colors] == 1).Active : TOptional<FColor>(), Look, Prefs.bManga, Prefs.Language == TEXT("en") });
}

void FDroneUiSimBackend::EndFlight()
{
	Owner = EOwner::Menu;
	bStarting = false;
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
	const EDroneFlightStep Step = Sim.Advance();
	bStarting = Step == EDroneFlightStep::Starting;
	switch (Step)
	{
	case EDroneFlightStep::Reading:
		return Loading(TEXT("chargement.carte"));
	case EDroneFlightStep::Building:
		return Loading(TEXT("chargement.decor"));
	case EDroneFlightStep::Starting:
		return Loading(Sim.IsWindPending() ? TEXT("chargement.vent") : TEXT("chargement.betaflight"));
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
		const bool bSwitch = Sim.TakePauseAsked();
		const bool bAsked = Owner == EOwner::Flight && (bSwitch || (Player && (Pressed(EKeys::Escape) || Pressed(EKeys::P) || Pressed(EKeys::Gamepad_Special_Right))));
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
	if (const int32 Read = Sim.TakeContents(); Read != ContentsRead)
	{
		ContentsRead = Read;
		ReadContents();
	}
	// Rien à voir derrière les menus, sauf le vol en pause.
	GEngine->GameViewport->bDisableWorldRendering = Owner == EOwner::Menu && !bStarting;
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
}
