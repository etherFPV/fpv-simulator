// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiModel.h"

#include "Algo/Transform.h"
#include "DroneUiExtensions.h"
#include "DroneUiWorlds.h"
#include "Misc/Paths.h"

static const TCHAR* EntryKey(EDroneUiEntry Entry)
{
	static const TCHAR* Keys[] = { TEXT("accueil.voler"), TEXT("accueil.lecons"), TEXT("accueil.atelier"), TEXT("accueil.formation"), TEXT("accueil.reglages"), TEXT("accueil.quitter"), TEXT("accueil.problemes"), TEXT("accueil.extensions") };
	return Keys[(int32)Entry];
}

/** Lignes qui choisissent un contenu du catalogue. */
static constexpr EDroneUiRow ContentRows[] = { EDroneUiRow::World, EDroneUiRow::Map, EDroneUiRow::Drone, EDroneUiRow::Weather };

FString DroneUiShortName(const FString& Name, int32 Max)
{
	FString Out;
	for (const TCHAR C : Name)
	{
		Out += FChar::IsControl(C) ? TEXT(' ') : C;
	}
	return Out.Len() > Max ? Out.Left(Max - 1) + TEXT("…") : Out;
}

FDroneUiModel::FDroneUiModel(TSharedRef<IDroneUiBackend> InBackend, FDroneUiTexts InTexts, FDroneUiPrefs InPrefs)
	: Backend(InBackend), Texts(MoveTemp(InTexts)), Entries(InBackend->Entries()), Pilot(MoveTemp(InPrefs))
{
	Saved = Pilot;
	Applied = Pilot.Options;
	Backend->ApplyOptions(Applied);
	Backend->RestoreWindow(Pilot.Window);
	Follow();
	Refresh();
	if (LastDevice == EDroneUiDevice::Radio || LastDevice == EDroneUiDevice::Gamepad)
	{
		LastInput = LastDevice == EDroneUiDevice::Radio ? EDroneUiInput::Radio : EDroneUiInput::Gamepad;
	}
}

void FDroneUiModel::Notify(const FDroneUiMessage& Message)
{
	++Changes;
	bStopped = false;
	Notice = Message;
}

void FDroneUiModel::Follow()
{
	const EDroneUiMode Mode = Pilot.Choice.Mode;
	if (Mode == EDroneUiMode::Versus ? !Backend->HasVersus() : Mode == EDroneUiMode::Duel ? !Backend->HasDuel() : !Backend->HasTimeTrial())
	{
		Pilot.Choice.Mode = EDroneUiMode::Free;
	}
	if (!Pilot.bDamageChosen)
	{
		Pilot.Choice.Damage = Pilot.Choice.Mode == EDroneUiMode::Free || Pilot.Choice.Mode == EDroneUiMode::Duel ? EDroneUiDamage::Realistic : EDroneUiDamage::Off;
	}
}

void FDroneUiModel::Refresh()
{
	// En vol, rien de tout cela n'est montré.
	if (Current == EDroneUiScreen::Flight)
	{
		return;
	}
	const EDroneUiDevice Device = Backend->Device();
	const bool bCalibrated = Backend->IsCalibrated();
	const EDroneUiBetaflight Betaflight = Backend->Betaflight();
	if (Device != LastDevice || bCalibrated != bLastCalibrated || Betaflight != LastBetaflight)
	{
		LastDevice = Device;
		bLastCalibrated = bCalibrated;
		LastBetaflight = Betaflight;
		++Changes;
	}
	TArray<int32> Lists;
	for (const EDroneUiRow Row : ContentRows)
	{
		const TArray<const FDroneUiContent*> All = Contents(Row);
		FString& Id = ChosenId(Row);
		// Aucun monde choisi : la Terre.
		if (Id.IsEmpty() && All.Num() && Row != EDroneUiRow::World)
		{
			Id = All[0]->Id;
		}
		const FDroneUiContent* One = Find(Row);
		Lists.Append({ All.Num(), All.IndexOfByKey(One), One ? (int32)One->State : -1 });
	}
	// Relu après l'atelier : même drone, autre montage.
	Lists.Append({ FMath::RoundToInt32(1000 * Drone().Mass), Drone().Cells, (int32)Drone().bCheckFailed });
	const bool bRelisted = Lists != Seen;
	if (bRelisted)
	{
		Seen = MoveTemp(Lists);
		++Changes;
	}
	SyncHangar(bRelisted);
	// Le verdict ne dépend que de ce qui est compté ci-dessus, sauf les records, dont la réponse vient d'elle-même.
	if (Changes == JudgedAt && !bReading)
	{
		return;
	}
	const FDroneUiVerdict Judged = Current == EDroneUiScreen::PreFlight && !bLoading ? Judge() : FDroneUiVerdict();
	bReading = Judged.Records == FDroneUiVerdict::ERecords::Reading || Judged.Walls == FDroneUiVerdict::EWalls::Reading;
	const FPair Now = bLoading ? FPair() : Verdict();
	if (FString Text = Now.Name + TEXT("\n") + Now.Detail + TEXT("\n") + LexToString((int32)Judged.Walls); Text != Said)
	{
		Said = MoveTemp(Text);
		++Changes;
	}
	JudgedAt = Changes;
}

TArray<const FDroneUiContent*> FDroneUiModel::Contents(EDroneUiRow Row) const
{
	TArray<const FDroneUiContent*> Out;
	if (Row == EDroneUiRow::Map)
	{
		Algo::Transform(Backend->Maps(), Out, [](const FDroneUiMap& M) { return &M; });
	}
	else if (Row == EDroneUiRow::World)
	{
		Algo::Transform(Backend->Worlds(), Out, [](const FDroneUiWorld& W) { return &W; });
	}
	else if (Row == EDroneUiRow::Weather)
	{
		Algo::Transform(Backend->Weathers(), Out, [](const FDroneUiWeather& W) { return &W; });
	}
	else
	{
		Algo::Transform(Backend->Drones(), Out, [](const FDroneUiDrone& D) { return &D; });
	}
	return Out;
}

const FDroneUiContent* FDroneUiModel::Find(EDroneUiRow Row) const
{
	const TArray<const FDroneUiContent*> All = Contents(Row);
	const auto* One = All.FindByPredicate([&](const FDroneUiContent* C) { return C->Id.Equals(ChosenId(Row), ESearchCase::CaseSensitive); });
	return One ? *One : nullptr;
}

const FDroneUiMap& FDroneUiModel::Map() const
{
	static const FDroneUiMap None{};
	const FDroneUiContent* One = Find(EDroneUiRow::Map);
	return One ? static_cast<const FDroneUiMap&>(*One) : None;
}

const FDroneUiDrone& FDroneUiModel::Drone() const
{
	static const FDroneUiDrone None{};
	const FDroneUiContent* One = Find(EDroneUiRow::Drone);
	return One ? static_cast<const FDroneUiDrone&>(*One) : None;
}

const FDroneUiWeather& FDroneUiModel::Weather() const
{
	static const FDroneUiWeather None{};
	const FDroneUiContent* One = Find(EDroneUiRow::Weather);
	return One ? static_cast<const FDroneUiWeather&>(*One) : None;
}

TArray<FString> FDroneUiModel::Looks() const
{
	TArray<FString> Out;
	// Un autre monde a son propre ciel.
	if (!Weather().bOwnSky && Pilot.Choice.World.IsEmpty())
	{
		// Une ambiance plus récente que ce jeu n'est pas proposée.
		Out = Map().Looks.FilterByPredicate([](const FString& One) { return One == TEXT("clear") || One == TEXT("overcast") || One == TEXT("evening") || One == TEXT("night"); });
	}
	return Out.IsEmpty() ? TArray<FString>{ TEXT("clear") } : Out;
}

FString FDroneUiModel::Look() const
{
	const TArray<FString> All = Looks();
	const FString* Kept = Pilot.Looks.Find(Pilot.Choice.Map);
	return Kept && All.Contains(*Kept) ? *Kept : All[0];
}

FString FDroneUiModel::NameOf(const FDroneUiContent& Content) const
{
	return DroneUiShortName(Pilot.Language == TEXT("en") && !Content.NameEn.IsEmpty() ? Content.NameEn : Content.Name);
}

TOptional<FDroneUiMessage> FDroneUiModel::Problem(EDroneUiRow Row) const
{
	const FDroneUiContent* One = Find(Row);
	const FString& Id = ChosenId(Row);
	if (Id.IsEmpty() || (One && One->State == EDroneUiContent::Available))
	{
		return {};
	}
	if (!One)
	{
		return FDroneUiMessage{ TEXT("refus.manquant"), { { TEXT("nom"), DroneUiShortName(Id, 80) } } };
	}
	return FDroneUiMessage{ TEXT("refus.texte"), { { TEXT("texte"), DroneUiShortName(One->Problem, 160) } } };
}

FDroneUiVerdict FDroneUiModel::Judge() const
{
	// Avant toute question au jeu, qui lirait des fichiers en train de changer.
	if (Page && Page->IsChanging())
	{
		return { FDroneUiVerdict::EKind::Refused, { TEXT("refus.extensions"), {} } };
	}
	for (const EDroneUiRow Row : ContentRows)
	{
		if (const TOptional<FDroneUiMessage> Why = Problem(Row))
		{
			return { FDroneUiVerdict::EKind::Refused, *Why };
		}
	}
	if (const TOptional<FDroneUiMessage> Why = Unfit())
	{
		return { FDroneUiVerdict::EKind::Refused, *Why };
	}
	const FDroneUiVerdict Verdict = Backend->Check(Pilot.Choice);
	if (const bool bDuel = Pilot.Choice.Mode == EDroneUiMode::Duel; Verdict.Kind == FDroneUiVerdict::EKind::Versus || Verdict.Kind == FDroneUiVerdict::EKind::Duel)
	{
		if (const TOptional<FDroneUiMessage> Why = bDuel ? NoDuel() : NoRivals())
		{
			return { FDroneUiVerdict::EKind::Refused, *Why };
		}
	}
	return Verdict;
}

TOptional<FDroneUiMessage> FDroneUiModel::NoRivals() const
{
	const FDroneUiChoice& Choice = Pilot.Choice;
	if (Backend->RivalsFly(Choice.Map, Choice.Drone))
	{
		return {};
	}
	if (const FString Maps = MapsFor(Choice.Drone); !Maps.IsEmpty())
	{
		return FDroneUiMessage{ TEXT("refus.course.carte"), { { TEXT("cartes"), Maps } } };
	}
	return OtherDrones();
}

FString FDroneUiModel::Named(EDroneUiRow Row, TFunctionRef<bool(const FString&)> Fits) const
{
	TArray<FString> Names;
	for (const FDroneUiContent* One : Contents(Row))
	{
		if (One->State == EDroneUiContent::Available && Fits(One->Id))
		{
			Names.Add(NameOf(*One));
		}
	}
	return FString::Join(Names, TEXT(", "));
}

FString FDroneUiModel::MapsFor(const FString& Drone) const
{
	return Named(EDroneUiRow::Map, [&](const FString& Map) { return Backend->RivalsFly(Map, Drone); });
}

FDroneUiMessage FDroneUiModel::OtherDrones() const
{
	const FString Drones = Named(EDroneUiRow::Drone, [&](const FString& Drone) { return !MapsFor(Drone).IsEmpty(); });
	// Un drone de l'atelier n'a jamais de tracé : ce n'est pas une panne, et aucune carte n'y changera rien.
	const TCHAR* const Why = Pilot.Choice.Drone.StartsWith(TEXT("local/")) ? TEXT("refus.course.atelier") : TEXT("refus.course.drone");
	return Drones.IsEmpty() ? FDroneUiMessage{ TEXT("refus.course.aucun"), {} } : FDroneUiMessage{ Why, { { TEXT("drones"), Drones } } };
}

TOptional<FDroneUiMessage> FDroneUiModel::NoDuel() const
{
	const FString Arena = Backend->DuelMap();
	if (!Pilot.Choice.Map.Equals(Arena, ESearchCase::CaseSensitive))
	{
		const FString Name = Named(EDroneUiRow::Map, [&](const FString& Map) { return Map.Equals(Arena, ESearchCase::CaseSensitive); });
		return Name.IsEmpty() ? FDroneUiMessage{ TEXT("refus.duel.absent"), {} } : FDroneUiMessage{ TEXT("refus.duel.carte"), { { TEXT("carte"), Name } } };
	}
	// L'ordinateur ne vole que les drones dont il a un tracé, quelle que soit la carte.
	return MapsFor(Pilot.Choice.Drone).IsEmpty() ? OtherDrones() : TOptional<FDroneUiMessage>();
}

TOptional<FDroneUiMessage> FDroneUiModel::Unfit() const
{
	const FDroneUiWorld* World = OtherWorld();
	const FString Name = World ? NameOf(*World) : FString();
	if (Find(EDroneUiRow::Drone) && !DroneUiWorlds::Allows(World, Drone()))
	{
		auto Fits = [&](const FDroneUiDrone& D) { return D.State == EDroneUiContent::Available && DroneUiWorlds::Allows(World, D); };
		// Celui de la carte d'abord : un autre pourrait y être refusé.
		const FDroneUiDrone* Better = Backend->Drones().FindByPredicate([&](const FDroneUiDrone& D) { return D.Id == Map().Drone && Fits(D); });
		Better = Better ? Better : Backend->Drones().FindByPredicate(Fits);
		return FDroneUiMessage{ World ? TEXT("refus.monde.drone") : TEXT("refus.terre.drone"), { { TEXT("monde"), Name }, { TEXT("raison"), DroneUiShortName(Drone().EarthProblem, 120) }, { TEXT("conseil"), Better ? NameOf(*Better) : World ? DroneUiShortName(World->Drone, 60) : Texts.Get(TEXT("commun.vide")) } } };
	}
	if (!DroneUiWorlds::Allows(World, Pilot.Choice.Mode))
	{
		return FDroneUiMessage{ IsAgainst() ? TEXT("refus.monde.course") : TEXT("refus.monde.air"), {} };
	}
	if (!DroneUiWorlds::Allows(World, Weather()))
	{
		return FDroneUiMessage{ TEXT("refus.monde.meteo"), { { TEXT("monde"), Name }, { TEXT("vent"), Number(World->WindMax, 0) } } };
	}
	return {};
}

int32 FDroneUiModel::RowCount() const
{
	if (School)
	{
		return School->Rows().Num();
	}
	if (IsMore())
	{
		return MoreCount();
	}
	switch (Current)
	{
	case EDroneUiScreen::Home:
		return Entries.Num();
	case EDroneUiScreen::PreFlight:
		return DroneUiChoiceRows + 1;
	case EDroneUiScreen::Hangar:
		return DroneUiHangarRows;
	case EDroneUiScreen::Settings:
		return DroneUiSettings + DroneUiMoreScreens;
	case EDroneUiScreen::Pause:
		return PauseRows().Num();
	default:
		return 0;
	}
}

TArray<FString> FDroneUiModel::ContentNames(EDroneUiRow Row) const
{
	TArray<FString> Out;
	if (Row == EDroneUiRow::World)
	{
		Out.Add(Texts.Get(TEXT("vol.monde.terre")));
	}
	for (const FDroneUiContent* One : Contents(Row))
	{
		FString Name = NameOf(*One);
		if (One->State != EDroneUiContent::Available)
		{
			Name = Texts.Get(One->State == EDroneUiContent::Missing ? TEXT("vol.manquant") : TEXT("vol.refuse"), { { TEXT("nom"), Name } });
		}
		if (Row == EDroneUiRow::Map && !static_cast<const FDroneUiMap*>(One)->bValidated)
		{
			Name = Texts.Get(TEXT("vol.non_controlee"), { { TEXT("nom"), Name } });
		}
		if (Row == EDroneUiRow::World)
		{
			Name = Texts.Get(TEXT("vol.non_cale"), { { TEXT("nom"), Name } });
		}
		if (Row == EDroneUiRow::Drone && !static_cast<const FDroneUiDrone*>(One)->bCalibrated)
		{
			Name = Texts.Get(TEXT("vol.non_cale"), { { TEXT("nom"), Name } });
		}
		if (Row == EDroneUiRow::Weather && !static_cast<const FDroneUiWeather*>(One)->IsCalm())
		{
			Name = Texts.Get(TEXT("vol.turbulence"), { { TEXT("nom"), Name } });
		}
		if (One->bCommunity)
		{
			Name = Texts.Get(TEXT("vol.communaute"), { { TEXT("nom"), Name } });
		}
		Out.Add(Name);
	}
	return Out;
}

TArray<FString> FDroneUiModel::Options(int32 Row) const
{
	if (IsMore())
	{
		return MoreOptions(Row);
	}
	if (Current == EDroneUiScreen::Settings)
	{
		if (Row >= DroneUiSettings)
		{
			return {};
		}
		static const TCHAR* Values[DroneUiSettings][2] = { { TEXT("reglages.theme.nuit"), TEXT("reglages.theme.jour") }, { TEXT("reglages.langue.fr"), TEXT("reglages.langue.en") } };
		return { Texts.Get(Values[Row][0]), Texts.Get(Values[Row][1]) };
	}
	if (Current == EDroneUiScreen::Hangar)
	{
		return Row == (int32)EDroneUiHangar::Drone ? ContentNames(EDroneUiRow::Drone) : TArray<FString>();
	}
	if (Current != EDroneUiScreen::PreFlight)
	{
		return {};
	}
	switch ((EDroneUiRow)Row)
	{
	case EDroneUiRow::World:
	case EDroneUiRow::Map:
	case EDroneUiRow::Weather:
		return ContentNames((EDroneUiRow)Row);
	case EDroneUiRow::Drone:
	{
		// Choisi sur l'écran d'avant : ici, il se lit.
		const FDroneUiContent* One = Find(EDroneUiRow::Drone);
		return One ? TArray<FString>{ ContentNames(EDroneUiRow::Drone)[Contents(EDroneUiRow::Drone).IndexOfByKey(One)] } : TArray<FString>();
	}
	case EDroneUiRow::Look:
	{
		TArray<FString> Out;
		Algo::Transform(Looks(), Out, [this](const FString& One) { return Texts.Get(TEXT("vol.ambiance.") + One); });
		return Out;
	}
	case EDroneUiRow::Mode:
	{
		TArray<FString> Out;
		if (Backend->HasTimeTrial())
		{
			Out.Add(Texts.Get(TEXT("vol.mode.chrono")));
		}
		Out.Add(Texts.Get(TEXT("vol.mode.libre")));
		// Niveau et nombre dans la même liste : l'écran n'a pas la place d'une ligne de plus.
		static const TCHAR* Levels[] = { TEXT("vol.niveau.debutant"), TEXT("vol.niveau.moyen"), TEXT("vol.niveau.bon") };
		for (int32 i = 0; Backend->HasVersus() && i < 9; ++i)
		{
			Out.Add(Texts.Get(TEXT("vol.mode.course"), { { TEXT("n"), LexToString(i % 3 + 1) }, { TEXT("niveau"), Texts.Get(Levels[i / 3]) } }));
		}
		for (int32 i = 0; Backend->HasDuel() && i < 9; ++i)
		{
			static const TCHAR* Cones[] = { TEXT("vol.visee.large"), TEXT("vol.visee.normale"), TEXT("vol.visee.fine") };
			Out.Add(Texts.Get(TEXT("vol.mode.duel"), { { TEXT("niveau"), Texts.Get(Levels[i / 3]) }, { TEXT("visee"), Texts.Get(Cones[i % 3]) } }));
		}
		return Out;
	}
	case EDroneUiRow::Damage:
		return { Texts.Get(TEXT("vol.degats.non")), Texts.Get(TEXT("vol.degats.simples")), Texts.Get(TEXT("vol.degats.realistes")) };
	default:
		return {};
	}
}

int32 FDroneUiModel::Rank(int32 Row) const
{
	if (IsMore())
	{
		return MoreRank(Row);
	}
	if (Current == EDroneUiScreen::Settings)
	{
		return (EDroneUiSetting)Row == EDroneUiSetting::Theme ? !Pilot.bNight : Pilot.Language == TEXT("en");
	}
	if (Current == EDroneUiScreen::Hangar)
	{
		return Row == (int32)EDroneUiHangar::Drone ? Contents(EDroneUiRow::Drone).IndexOfByKey(Find(EDroneUiRow::Drone)) : 0;
	}
	switch ((EDroneUiRow)Row)
	{
	case EDroneUiRow::World:
	{
		// La Terre d'abord, puis les mondes du catalogue.
		const int32 At = Contents(EDroneUiRow::World).IndexOfByKey(Find(EDroneUiRow::World));
		return Pilot.Choice.World.IsEmpty() ? 0 : At == INDEX_NONE ? INDEX_NONE : At + 1;
	}
	case EDroneUiRow::Drone:
		return Find(EDroneUiRow::Drone) ? 0 : INDEX_NONE;
	case EDroneUiRow::Map:
	case EDroneUiRow::Weather:
		return Contents((EDroneUiRow)Row).IndexOfByKey(Find((EDroneUiRow)Row));
	case EDroneUiRow::Look:
		return Looks().IndexOfByKey(Look());
	case EDroneUiRow::Mode:
		return Pilot.Choice.Mode == EDroneUiMode::Versus ? PlainModes() + 3 * Pilot.Choice.Level + Pilot.Choice.Rivals - 1
			: Pilot.Choice.Mode == EDroneUiMode::Duel ? FirstDuel() + 3 * Pilot.Choice.Level + Pilot.Choice.Cone
			: Pilot.Choice.Mode == EDroneUiMode::Free ? PlainModes() - 1
													  : 0;
	case EDroneUiRow::Damage:
		return (int32)Pilot.Choice.Damage;
	default:
		return 0;
	}
}

void FDroneUiModel::SetRank(int32 Row, int32 To)
{
	if (IsMore())
	{
		SetMoreRank(Row, To);
		return;
	}
	if (Current == EDroneUiScreen::Settings)
	{
		if ((EDroneUiSetting)Row == EDroneUiSetting::Theme)
		{
			Pilot.bNight = To == 0;
		}
		else
		{
			SetLanguage(To == 0 ? TEXT("fr") : TEXT("en"));
		}
		return;
	}
	if (Current == EDroneUiScreen::Hangar)
	{
		Pilot.Choice.Drone = Contents(EDroneUiRow::Drone)[To]->Id;
		return;
	}
	switch ((EDroneUiRow)Row)
	{
	case EDroneUiRow::World:
		Pilot.Choice.World = To == 0 ? FString() : Contents(EDroneUiRow::World)[To - 1]->Id;
		break;
	case EDroneUiRow::Map:
	case EDroneUiRow::Weather:
		ChosenId((EDroneUiRow)Row) = Contents((EDroneUiRow)Row)[To]->Id;
		break;
	case EDroneUiRow::Look:
		// Seulement un vrai choix : le ciel imposé par une météo n'efface pas celui du pilote.
		if (const TArray<FString> All = Looks(); All.Num() > 1)
		{
			Pilot.Looks.Add(Pilot.Choice.Map, All[To]);
		}
		break;
	case EDroneUiRow::Mode:
		if (const int32 Duel = To - FirstDuel(); Duel >= 0)
		{
			Pilot.Choice.Mode = EDroneUiMode::Duel;
			Pilot.Choice.Level = Duel / 3;
			Pilot.Choice.Cone = Duel % 3;
		}
		else if (const int32 Race = To - PlainModes(); Race >= 0)
		{
			Pilot.Choice.Mode = EDroneUiMode::Versus;
			Pilot.Choice.Level = Race / 3;
			Pilot.Choice.Rivals = Race % 3 + 1;
		}
		else
		{
			Pilot.Choice.Mode = To == PlainModes() - 1 ? EDroneUiMode::Free : EDroneUiMode::TimeTrial;
		}
		break;
	case EDroneUiRow::Damage:
		Pilot.Choice.Damage = (EDroneUiDamage)To;
		Pilot.bDamageChosen = true;
		break;
	default:
		break;
	}
	Follow();
}

void FDroneUiModel::SetLanguage(const FString& Language)
{
	if (Pilot.Language != Language)
	{
		Pilot.Language = Language;
		if (LoadTexts)
		{
			Texts = LoadTexts(Language);
		}
	}
}

void FDroneUiModel::Do(EDroneUiAction Action, EDroneUiInput From)
{
	if (Current == EDroneUiScreen::Flight || IsForWizard(From))
	{
		return;
	}
	if (bExtensions)
	{
		LastInput = From;
		StayOnPage(Page->Do(Action));
		return;
	}
	++Changes;
	LastInput = From;
	Notice.Reset();
	Release();
	bLeaveDraft &= Action == EDroneUiAction::Back;
	if (School)
	{
		// Une leçon part aussi en vol : jamais pendant que des fichiers changent.
		if (Action == EDroneUiAction::Accept && School->Screen() == EDroneUiLessonScreen::List && Page && Page->IsChanging())
		{
			School->Notify({ TEXT("refus.extensions"), {} });
		}
		else
		{
			School->Do(Action);
		}
		SyncSchool();
		Refresh();
		return;
	}
	if (bLoading && Action != EDroneUiAction::Back)
	{
		return;
	}
	const int32 Step = Action == EDroneUiAction::Up || Action == EDroneUiAction::Left ? -1 : 1;
	switch (Action)
	{
	case EDroneUiAction::Up:
	case EDroneUiAction::Down:
		if (IsEditing())
		{
			ChangeValue(Step);
		}
		else
		{
			int32& Row = Chosen[(int32)Current];
			Row = FMath::Clamp(Row + Step, 0, RowCount() - 1);
		}
		break;
	case EDroneUiAction::Left:
	case EDroneUiAction::Right:
		ChangeValue(Step);
		break;
	case EDroneUiAction::Accept:
		Accept();
		break;
	case EDroneUiAction::Back:
		Back();
		break;
	}
	SyncMore();
	Refresh();
	if (!IsEditing() && !(Pilot == Saved))
	{
		bUnsaved = OnPrefs && !OnPrefs(Pilot);
		if (!bUnsaved)
		{
			Saved = Pilot;
		}
	}
	KeepRow();
}

void FDroneUiModel::KeepRow()
{
	int32& Row = Chosen[(int32)Current];
	Row = FMath::Clamp(Row, 0, FMath::Max(0, RowCount() - 1));
}

void FDroneUiModel::ChangeValue(int32 Step)
{
	const int32 Count = Options(Selected()).Num(), From = Rank(Selected());
	// Un choix disparu n'a pas de rang : avancer donne le premier, reculer le dernier.
	if (Count >= (From == INDEX_NONE ? 1 : 2))
	{
		SetRank(Selected(), From == INDEX_NONE ? (Step > 0 ? 0 : Count - 1) : (From + Step + Count) % Count);
	}
}

void FDroneUiModel::Accept()
{
	if (IsMore())
	{
		MoreAccept();
	}
	else if (Current == EDroneUiScreen::Settings && Selected() >= DroneUiSettings)
	{
		OpenMore(EDroneUiScreen((int32)EDroneUiScreen::Controls + Selected() - DroneUiSettings));
	}
	else if (Current == EDroneUiScreen::Home)
	{
		switch (Entries[Selected()])
		{
		case EDroneUiEntry::Fly:
			Open(EDroneUiScreen::Hangar);
			break;
		case EDroneUiEntry::Lessons:
			School = MakeShared<FDroneUiLessonsModel>(Backend, Texts, Pilot);
			SchoolAt = School->Screen();
			Open(EDroneUiScreen::Lessons);
			break;
		case EDroneUiEntry::Settings:
			Open(EDroneUiScreen::Settings);
			break;
		case EDroneUiEntry::Problems:
			OpenMore(EDroneUiScreen::Problems);
			break;
		case EDroneUiEntry::Extensions:
			OpenExtensions();
			break;
		case EDroneUiEntry::Workshop:
			OpenMore(EDroneUiScreen::Workshop);
			break;
		case EDroneUiEntry::Quit:
			Backend->Quit();
			break;
		default:
			Notify({ TEXT("accueil.absent"), {} });
		}
	}
	else if (Current == EDroneUiScreen::Pause)
	{
		switch (PauseRow(Selected()))
		{
		// Le pilote va à son drone : fait dès que le vol a repris, drone désarmé et arrêté.
		case EDroneUiPause::TurnOver:
			Backend->TurnOver();
			Resume();
			break;
		case EDroneUiPause::Mend:
			Backend->Mend();
			Resume();
			break;
		case EDroneUiPause::Respawn:
			if (IsAgainst())
			{
				// Revanche : mêmes choix, départ refait pour tous. Baisser l'interrupteur suffit pour réapparaître.
				Backend->EndFlight();
				Open(EDroneUiScreen::PreFlight);
				Launch();
				break;
			}
			Backend->Respawn();
			Stuck.Reset();
			[[fallthrough]];
		case EDroneUiPause::Resume:
			Resume();
			break;
		case EDroneUiPause::Leave:
			Backend->EndFlight();
			Open(EDroneUiScreen::PreFlight);
			break;
		case EDroneUiPause::Tuning:
			break;
		case EDroneUiPause::Preset:
			HoldEnd = 0;
			break;
		}
	}
	else if (IsEditing())
	{
		BeforeEdit.Reset();
	}
	else if (Current == EDroneUiScreen::Hangar && Selected() != (int32)EDroneUiHangar::Drone)
	{
		HangarAccept();
	}
	else if (Current == EDroneUiScreen::PreFlight && (EDroneUiRow)Selected() == EDroneUiRow::Drone)
	{
		Open(EDroneUiScreen::Hangar);
	}
	else if (Current != EDroneUiScreen::PreFlight || (EDroneUiRow)Selected() != EDroneUiRow::Go)
	{
		if (Options(Selected()).Num() > (Rank(Selected()) == INDEX_NONE ? 0 : 1))
		{
			BeforeEdit = Pilot;
		}
	}
	else
	{
		Launch();
	}
}

void FDroneUiModel::Launch()
{
	if (Judge().Kind != FDroneUiVerdict::EKind::Refused)
	{
		bLoading = true;
		Progress = -1;
		LoadingStep = {};
		Backend->StartFlight(Pilot, Look());
	}
}

void FDroneUiModel::SyncSchool()
{
	if (School->IsClosed())
	{
		School.Reset();
		Open(EDroneUiScreen::Home);
		return;
	}
	if (const EDroneUiLessonScreen Now = School->Screen(); Now != SchoolAt)
	{
		SchoolAt = Now;
		Open(Now == EDroneUiLessonScreen::Flight ? EDroneUiScreen::Flight : Now == EDroneUiLessonScreen::Pause ? EDroneUiScreen::Pause : EDroneUiScreen::Lessons);
	}
	if (SchoolSeen != School->Revision())
	{
		SchoolSeen = School->Revision();
		++Changes;
	}
}

void FDroneUiModel::Resume()
{
	if (Stuck)
	{
		return;
	}
	Backend->SetPaused(false);
	Open(EDroneUiScreen::Flight);
}

void FDroneUiModel::Back()
{
	if (bLoading)
	{
		bLoading = false;
		Backend->EndFlight();
	}
	else if (IsEditing())
	{
		const FDroneUiPrefs Before = *BeforeEdit;
		BeforeEdit.Reset();
		SetLanguage(Before.Language);
		Pilot = Before;
		Draft = BeforeDraft;
		if (IsDeep())
		{
			Wanted = BeforeWanted;
			Axis = BeforeAxis;
		}
		else if (Current == EDroneUiScreen::Workshop)
		{
			bShopAsk |= !(Drawn == BeforeDrawn);
			Drawn = BeforeDrawn;
			bShapeTab = bBeforeTab;
		}
	}
	else if (IsMore())
	{
		MoreBack();
	}
	else if (Current == EDroneUiScreen::Pause)
	{
		Resume();
	}
	else if (Current != EDroneUiScreen::Home)
	{
		if (Current == EDroneUiScreen::Hangar)
		{
			FollowDrone();
		}
		Open(Current == EDroneUiScreen::PreFlight ? EDroneUiScreen::Hangar : EDroneUiScreen::Home);
	}
}

void FDroneUiModel::Open(EDroneUiScreen Screen)
{
	++Changes;
	Current = Screen;
	Stuck.Reset();
	bFromHangar &= IsMore() && Screen != EDroneUiScreen::Problems;
	PreparedFor.Reset();
	// Une radio est réservée tant que ces deux écrans la lisent : la rendre avant un vol.
	if (const bool bKeep = Screen == EDroneUiScreen::Controls || Screen == EDroneUiScreen::Wizard; bKeep != bControls)
	{
		bControls = bKeep;
		Live = {};
		ChosenDevice = Pilot.Device;
		Backend->KeepControls(bKeep, ChosenDevice);
	}
	Release();
	// Le même Betaflight : rendu par l'un avant d'être pris par l'autre.
	const bool bPlug = Screen == EDroneUiScreen::Bench;
	if (!bPlug)
	{
		KeepBench(false);
	}
	KeepTuner(IsDeep() && Screen != EDroneUiScreen::Problems && !bPlug);
	KeepBench(bPlug);
	KeepShop(IsShop());
	if (Screen == EDroneUiScreen::Pause || Screen == EDroneUiScreen::Settings)
	{
		Chosen[(int32)Screen] = 0;
	}
	// Le geste qui a ouvert l'écran ne doit pas agir dessus.
	Radio.Reset();
	Pad.Reset();
}

void FDroneUiModel::OpenExtensions()
{
	const TSharedPtr<IDroneUiExtensions> Game = Backend->Extensions();
	if (!Game)
	{
		Notify({ TEXT("accueil.absent"), {} });
		return;
	}
	// Une installation en cours garde sa page, même si la langue a changé.
	if (!Page || (!Page->IsBusy() && PageLanguage != Pilot.Language))
	{
		PageLanguage = Pilot.Language;
		Page = MakeShared<FDroneUiExtensionsScreen>(Game.ToSharedRef(), LoadTexts ? LoadTexts(TEXT("extensions.") + PageLanguage) : FDroneUiTexts(), PageLanguage == TEXT("en"));
	}
	bExtensions = true;
	Page->Open();
	Open(EDroneUiScreen::Home);
}

void FDroneUiModel::StayOnPage(bool bStays)
{
	if (!bStays)
	{
		bExtensions = false;
		Open(EDroneUiScreen::Home);
	}
}

void FDroneUiModel::Hover(int32 Row)
{
	if (bExtensions)
	{
		Page->Hover(Row);
		return;
	}
	if (bLoading || Row == Selected() || Row < 0 || Row >= RowCount())
	{
		return;
	}
	++Changes;
	LastInput = EDroneUiInput::Mouse;
	if (School)
	{
		School->Hover(Row);
		return;
	}
	Notice.Reset();
	BeforeEdit.Reset();
	Release();
	Chosen[(int32)Current] = Row;
}

void FDroneUiModel::Click(int32 Row)
{
	if (bExtensions)
	{
		StayOnPage(Page->Click(Row));
		return;
	}
	Hover(Row);
	const bool bValue = Options(Selected()).Num() > 0 && !(Current == EDroneUiScreen::PreFlight && (EDroneUiRow)Selected() == EDroneUiRow::Drone);
	Do(bValue ? EDroneUiAction::Right : EDroneUiAction::Accept, EDroneUiInput::Mouse);
}

void FDroneUiModel::PadStick(const FVector2D& Stick, double Now)
{
	// L'écran Commandes et l'établi montrent les manches : les bouger ne doit rien y changer. À l'atelier, le manche tourne le drone.
	if (Current == EDroneUiScreen::Controls || Current == EDroneUiScreen::Bench || Current == EDroneUiScreen::Workshop)
	{
		return;
	}
	Steer(Pad, Stick, Now, EDroneUiInput::Gamepad);
}

void FDroneUiModel::Steer(FDroneUiStick& Stick, const FVector2D& At, double Now, EDroneUiInput From)
{
	const TOptional<EDroneUiAction> Action = Stick.Update(At, Now);
	if (Action)
	{
		Do(*Action, From);
		bHoldStick = HoldEnd.IsSet();
	}
	else if (bHoldStick && LastInput == From && At.GetAbsMax() < 0.5)
	{
		Release();
	}
}

void FDroneUiModel::Tick(double Now)
{
	if (Page)
	{
		const bool bBefore = Page->IsChanging();
		Page->Tick();
		// Le refus de voler ne vaut plus.
		Changes += bBefore && !Page->IsChanging();
	}
	if (const TOptional<FVector2D> Stick = Current == EDroneUiScreen::Controls || Current == EDroneUiScreen::Bench ? TOptional<FVector2D>() : Backend->Stick())
	{
		Steer(Radio, *Stick, Now, EDroneUiInput::Radio);
	}
	else
	{
		Radio.Reset();
		if (bHoldStick && LastInput == EDroneUiInput::Radio)
		{
			Release();
		}
	}
	SyncMore();
	TickTrial(Now);
	TickHold(Now);
	Refresh();
	if (School)
	{
		School->Tick();
		bFlightFailed = School->HasFailed().Get(bFlightFailed);
		SyncSchool();
		return;
	}
	KeepRow();
	const bool bFlight = Current == EDroneUiScreen::Flight || Current == EDroneUiScreen::Pause;
	const TOptional<FDroneUiFlightEvent> Event = bLoading || bFlight ? Backend->Poll() : TOptional<FDroneUiFlightEvent>();
	if (!Event)
	{
		return;
	}
	switch (Event->Kind)
	{
	case FDroneUiFlightEvent::EKind::Loading:
		Progress = Event->Progress;
		LoadingStep = Event->Message;
		break;
	case FDroneUiFlightEvent::EKind::Flying:
		if (bLoading)
		{
			bLoading = bFlightFailed = false;
			Open(EDroneUiScreen::Flight);
		}
		break;
	case FDroneUiFlightEvent::EKind::PauseAsked:
		if (Current == EDroneUiScreen::Flight)
		{
			Backend->SetPaused(true);
			Open(EDroneUiScreen::Pause);
		}
		if (!Stuck && !Event->Message.Key.IsEmpty())
		{
			++Changes;
			Stuck = Event->Message;
		}
		break;
	case FDroneUiFlightEvent::EKind::Ended:
		++Changes;
		bLoading = false;
		if (bFlight)
		{
			Open(EDroneUiScreen::PreFlight);
		}
		if (!Event->Message.Key.IsEmpty())
		{
			Notify(Event->Message);
			bStopped = bFlight;
			bFlightFailed = true;
		}
		break;
	}
}

FString FDroneUiModel::Number(double Value, int32 Decimals) const
{
	return FString::Printf(TEXT("%.*f"), Decimals, Value).Replace(TEXT("."), *Texts.Get(TEXT("nombre.virgule")));
}

FString FDroneUiModel::RecordText(const FDroneUiVerdict& Verdict) const
{
	using ERecords = FDroneUiVerdict::ERecords;
	if (Verdict.Records == ERecords::Hidden)
	{
		return {};
	}
	if (Verdict.Records != ERecords::Read || !Verdict.Best.Num())
	{
		return Texts.Get(Verdict.Records == ERecords::Reading ? TEXT("verdict.record.lecture") : Verdict.Records == ERecords::Failed ? TEXT("verdict.record.illisible") : Verdict.bOtherMap ? TEXT("verdict.record.autre_carte") : TEXT("verdict.record.aucun"), { { TEXT("raison"), DroneUiShortName(Verdict.Problem, 120) } });
	}
	TArray<FString> All;
	for (const FDroneUiRecord& One : Verdict.Best)
	{
		const int32 Minutes = int32(One.Seconds / 60);
		const FString Rest = Number(One.Seconds - 60 * Minutes, 3);
		const FString Time = Minutes ? FString::Printf(TEXT("%d:%s%s"), Minutes, Rest.Len() < 6 ? TEXT("0") : TEXT(""), *Rest) : Rest + TEXT(" s");
		All.Add(Texts.Get(FString(One.bAssisted ? TEXT("verdict.record.assiste") : TEXT("verdict.record.acro")) + (One.bGamepad ? TEXT(".manette") : TEXT(".radio")), { { TEXT("temps"), Time } }));
	}
	return Texts.Get(TEXT("verdict.record"), { { TEXT("records"), FString::Join(All, TEXT(" ; ")) } });
}

FString FDroneUiModel::Title() const
{
	if (School)
	{
		return School->Title();
	}
	if (IsMore())
	{
		return MoreTitle();
	}
	switch (Current)
	{
	case EDroneUiScreen::PreFlight:
		return Texts.Get(TEXT("vol.titre"));
	case EDroneUiScreen::Hangar:
		return Texts.Get(TEXT("hangar.titre"));
	case EDroneUiScreen::Settings:
		return Texts.Get(TEXT("reglages.titre"));
	case EDroneUiScreen::Pause:
		return Texts.Get(TEXT("pause.titre"));
	default:
		return Texts.Get(IsReady() ? TEXT("accueil.titre") : TEXT("accueil.titre.attente"));
	}
}

FString FDroneUiModel::Banner() const
{
	const FString Demo = Backend->IsDemo() ? Texts.Get(TEXT("commun.demo")) : FString();
	if (IsShop())
	{
		// Aucun état de l'atelier ne cache cette mention, pas même « vérifié ».
		return Texts.Get(TEXT("atelier.non_cale")) + (Demo.IsEmpty() ? FString() : TEXT(" · ") + Demo);
	}
	if (Current == EDroneUiScreen::Bench)
	{
		return Texts.Get(TEXT("etabli.mention")) + (Demo.IsEmpty() ? FString() : TEXT(" · ") + Demo);
	}
	return bUnsaved ? Texts.Get(TEXT("reglages.perdus")) : Demo;
}

FString FDroneUiModel::Subtitle() const
{
	auto NameOr = [this](EDroneUiRow Row)
	{
		if (const FDroneUiContent* One = Find(Row))
		{
			const bool bUnproven = Row == EDroneUiRow::Drone ? !Drone().bCalibrated : Row == EDroneUiRow::Map ? !Map().bValidated : !Weather().IsCalm();
			const FString Name = Row == EDroneUiRow::Map && Current == EDroneUiScreen::Home && !Map().Description.IsEmpty() ? DroneUiShortName(Map().Description) : NameOf(*One);
			return bUnproven ? Texts.Get(Row == EDroneUiRow::Drone ? TEXT("commun.non_cale") : Row == EDroneUiRow::Map ? TEXT("commun.non_controlee") : TEXT("commun.turbulence"), { { TEXT("nom"), Name } }) : Name;
		}
		return ChosenId(Row).IsEmpty() ? Texts.Get(TEXT("commun.vide")) : DroneUiShortName(ChosenId(Row));
	};
	if (School)
	{
		return School->Subtitle();
	}
	// Hors de la Terre, le monde et sa mention passent devant, à l'accueil comme en pause.
	auto Where = [&](const FString& Rest)
	{
		if (Pilot.Choice.World.IsEmpty())
		{
			return Rest;
		}
		const FDroneUiWorld* World = OtherWorld();
		const FString Name = World ? Texts.Get(TEXT("commun.non_cale"), { { TEXT("nom"), NameOf(*World) } }) : DroneUiShortName(Pilot.Choice.World);
		return Texts.Get(TEXT("commun.monde"), { { TEXT("monde"), Name }, { TEXT("suite"), Rest } });
	};
	if (IsMore())
	{
		return MoreSubtitle();
	}
	if (Current == EDroneUiScreen::PreFlight)
	{
		return Texts.Get(Drone().bCheckFailed ? TEXT("vol.verification_ratee") : TEXT("vol.sous_titre"));
	}
	if (Current == EDroneUiScreen::Hangar)
	{
		return HangarSubtitle();
	}
	if (Current == EDroneUiScreen::Settings)
	{
		return Texts.Get(TEXT("reglages.sous_titre"));
	}
	if (Current == EDroneUiScreen::Pause)
	{
		if (IsRisky(Selected()))
		{
			return Texts.Get(TEXT("pause.prereglage.detail"));
		}
		if (PauseRow(Selected()) == EDroneUiPause::TurnOver)
		{
			return Texts.Get(TEXT("pause.retourner.detail"));
		}
		if (PauseRow(Selected()) == EDroneUiPause::Mend)
		{
			return Texts.Get(TEXT("pause.reparer.detail"));
		}
		if (PauseRow(Selected()) == EDroneUiPause::Tuning)
		{
			return Texts.Get(TEXT("pause.betaflight.detail"));
		}
		// Le même mot que le bouton du dessous.
		const bool bRematch = Stuck && Stuck->Key == TEXT("pause.manette") && IsAgainst();
		const FString Why = Stuck ? Texts.Get(bRematch ? FString(TEXT("pause.manette.revanche")) : Stuck->Key, Stuck->Values) + TEXT("\n") : FString();
		return Why + Where(Texts.Get(TEXT("pause.sous_titre"), { { TEXT("carte"), NameOr(EDroneUiRow::Map) }, { TEXT("drone"), NameOr(EDroneUiRow::Drone) }, { TEXT("meteo"), NameOr(EDroneUiRow::Weather) } }));
	}
	if (Notice)
	{
		return Texts.Get(Notice->Key, Notice->Values);
	}
	const EDroneUiEntry Entry = Entries[Chosen[(int32)EDroneUiScreen::Home]];
	const FString Key = FString(EntryKey(Entry)) + TEXT(".detail");
	if (Entry != EDroneUiEntry::Fly)
	{
		return Texts.Get(Key);
	}
	return Where(Texts.Get(Key, { { TEXT("carte"), NameOr(EDroneUiRow::Map) }, { TEXT("drone"), NameOr(EDroneUiRow::Drone) },
								{ TEXT("meteo"), NameOr(EDroneUiRow::Weather) } }));
}

TArray<FDroneUiModel::FRow> FDroneUiModel::Rows() const
{
	TArray<FRow> Out;
	if (School)
	{
		Algo::Transform(School->Rows(), Out, [](const FDroneUiLessonsModel::FRow& One) { return FRow{ One.Label, One.Value }; });
		return Out;
	}
	if (Current == EDroneUiScreen::Home)
	{
		for (const EDroneUiEntry Entry : Entries)
		{
			Out.Add({ Texts.Get(EntryKey(Entry)) });
		}
		return Out;
	}
	if (Current == EDroneUiScreen::Pause)
	{
		Out = { { Texts.Get(TEXT("pause.reprendre")) }, { Texts.Get(IsAgainst() ? TEXT("pause.revanche") : TEXT("pause.reapparaitre")) }, { Texts.Get(TEXT("pause.quitter")) }, { Texts.Get(TEXT("pause.betaflight")), {}, {}, true } };
		for (const EDroneUiPause Row : PauseRows())
		{
			if (Row == EDroneUiPause::Preset)
			{
				Out.Add({ Texts.Get(TEXT("pause.prereglage")), Texts.Get(TEXT("commun.maintenir")), HoldEnd ? Texts.Get(TEXT("commun.tenu")) : FString() });
			}
			else if (Row == EDroneUiPause::TurnOver || Row == EDroneUiPause::Mend)
			{
				Out.Add({ Texts.Get(Row == EDroneUiPause::Mend ? TEXT("pause.reparer") : TEXT("pause.retourner")) });
			}
		}
		return Out;
	}
	static const TCHAR* FlightLabels[] = { TEXT("vol.monde"), TEXT("vol.carte"), TEXT("vol.drone"), TEXT("vol.meteo"), TEXT("vol.mode"), TEXT("vol.degats"), TEXT("vol.ambiance"), TEXT("vol.voler") };
	static const TCHAR* SettingLabels[] = { TEXT("reglages.theme"), TEXT("reglages.langue"), TEXT("reglages.commandes"), TEXT("reglages.image"), TEXT("reglages.son"), TEXT("reglages.betaflight"), TEXT("reglages.osd"), TEXT("reglages.acces") };
	for (int32 i = 0; i < RowCount(); ++i)
	{
		FRow& Row = Out.AddDefaulted_GetRef();
		const bool bHangar = Current == EDroneUiScreen::Hangar;
		// Ligne d'un contenu du catalogue, quel que soit l'écran qui la montre.
		const EDroneUiRow Kind = bHangar ? EDroneUiRow::Drone : (EDroneUiRow)i;
		Row.Label = IsMore() ? MoreLabel(i) : bHangar ? HangarLabel(i) : Texts.Get(Current == EDroneUiScreen::Settings ? SettingLabels[i] : FlightLabels[i]);
		const bool bContent = bHangar ? i == (int32)EDroneUiHangar::Drone : Current == EDroneUiScreen::PreFlight && MakeArrayView(ContentRows).Contains(Kind);
		const TArray<FString> All = Options(i);
		if (!All.Num() && !bContent)
		{
			Row.Value = Current == EDroneUiScreen::PreFlight ? FString() : bHangar ? HangarValue(i) : MoreValue(i);
			Row.Count = HoldEnd && i == Selected() ? Texts.Get(TEXT("commun.tenu")) : Current == EDroneUiScreen::Details && i < RowCount() - 2 ? ShopSource() : FString();
			continue;
		}
		const int32 At = Rank(i);
		if (All.IsValidIndex(At))
		{
			Row.Value = All[At];
		}
		else if (IsMore())
		{
			Row.Value = Texts.Get(IsDeep() ? TEXT("rates.force.perso") : IsShop() ? (bShapeTab ? TEXT("atelier.chassis.autre") : TEXT("atelier.piece.inconnue")) : TEXT("commandes.absent"));
		}
		else
		{
			// Seul l'identifiant reste d'un contenu disparu.
			const FString& Id = ChosenId(Kind);
			Row.Value = Id.IsEmpty() ? Texts.Get(TEXT("commun.vide")) : Texts.Get(TEXT("vol.manquant"), { { TEXT("nom"), DroneUiShortName(FPaths::GetCleanFilename(Id)) } });
		}
		if (IsEditing() && i == Selected())
		{
			Row.Count = TEXT("↑ ↓");
		}
		else if (const FString Stick = StickText(i); !Stick.IsEmpty())
		{
			Row.Count = Stick;
		}
		else if (At != INDEX_NONE && All.Num() > 1)
		{
			Row.Count = Texts.Get(TEXT("vol.position"), { { TEXT("n"), LexToString(At + 1) }, { TEXT("total"), LexToString(All.Num()) } });
		}
	}
	return Out;
}

TArray<FDroneUiModel::FPair> FDroneUiModel::Status() const
{
	static const TCHAR* Devices[] = { TEXT("etat.appareil"), TEXT("etat.radio"), TEXT("etat.manette"), TEXT("etat.au_vol") };
	const FString Device = Devices[(int32)LastDevice];
	static const TCHAR* Betaflight[] = { TEXT("etat.betaflight.detail"), TEXT("etat.betaflight.arrete"), TEXT("etat.betaflight.reglage"), TEXT("etat.betaflight.installe"), TEXT("etat.betaflight.absent") };
	const bool bCalibrate = LastDevice != EDroneUiDevice::None && !bLastCalibrated;
	return { { Texts.Get(Device), Texts.Get(bCalibrate ? FString(TEXT("etat.appareil.non_etalonne")) : Device + TEXT(".detail")) }, { Texts.Get(TEXT("etat.betaflight")), Texts.Get(Betaflight[(int32)LastBetaflight]) } };
}

FString FDroneUiModel::Effect() const
{
	if (IsShop())
	{
		return ShopEffect();
	}
	if (Current != EDroneUiScreen::PreFlight)
	{
		return {};
	}
	switch ((EDroneUiRow)Selected())
	{
	case EDroneUiRow::World:
	{
		if (Pilot.Choice.World.IsEmpty())
		{
			return Texts.Get(TEXT("effet.monde"));
		}
		const FDroneUiWorld* World = OtherWorld();
		if (!World || World->State != EDroneUiContent::Available)
		{
			return Unlisted(EDroneUiRow::World);
		}
		return Texts.Get(World->bAir ? TEXT("effet.monde.autre") : TEXT("effet.monde.sans_air"), { { TEXT("gravite"), Number(World->Gravity, 2) }, { TEXT("vent"), Number(World->WindMax, 0) }, { TEXT("phrase"), Pilot.Language == TEXT("en") ? World->AboutEn : World->AboutFr } });
	}
	case EDroneUiRow::Map:
	{
		const FDroneUiContent* One = Find(EDroneUiRow::Map);
		if (!One)
		{
			return Unlisted(EDroneUiRow::Map);
		}
		// Les vols de contrôle ont eu lieu sur Terre.
		const FString Elsewhere = Map().bValidated && !Pilot.Choice.World.IsEmpty() ? Texts.Get(TEXT("effet.carte.monde")) : FString();
		// Conseillé, jamais imposé.
		const FString Better = OtherDrone();
		const FString Advice = Better.IsEmpty() ? FString() : Better + TEXT(". ");
		if (!Map().bKnown)
		{
			return Advice + Texts.Get(Map().bValidated ? TEXT("effet.contenu") : TEXT("effet.contenu.non_controle"), { { TEXT("id"), DroneUiShortName(One->Id, 60) }, { TEXT("version"), DroneUiShortName(One->Version) } }) + Elsewhere;
		}
		const FString Gates = LexToString(Map().Gates.Num());
		const FString Out = Map().LapLength > 0
			? Texts.Get(TEXT("effet.carte.tour"), { { TEXT("longueur"), Number(Map().LapLength, 0) }, { TEXT("portiques"), Gates } })
			: Texts.Get(TEXT("effet.carte.taille"), { { TEXT("x"), Number(Map().Size.X, 0) }, { TEXT("y"), Number(Map().Size.Y, 0) }, { TEXT("portiques"), Gates } });
		return Advice + Out + Elsewhere;
	}
	case EDroneUiRow::Drone:
	{
		if (!Find(EDroneUiRow::Drone))
		{
			return Unlisted(EDroneUiRow::Drone);
		}
		if (const FString Better = OtherDrone(); !Better.IsEmpty())
		{
			return Better;
		}
		if (Drone().Mass <= 0 || Drone().Cells <= 0)
		{
			return Texts.Get(Drone().bCalibrated ? TEXT("effet.drone.cale_seul") : TEXT("effet.drone.non_cale_seul"));
		}
		return Texts.Get(Drone().bCalibrated ? TEXT("effet.drone") : TEXT("effet.drone.non_cale"), { { TEXT("masse"), Number(Drone().Mass * 1000, 0) }, { TEXT("elements"), LexToString(Drone().Cells) } });
	}
	case EDroneUiRow::Weather:
	{
		if (!Find(EDroneUiRow::Weather))
		{
			return ChosenId(EDroneUiRow::Weather).IsEmpty() ? Texts.Get(TEXT("effet.meteo")) : Unlisted(EDroneUiRow::Weather);
		}
		const FDroneUiWeather& Now = Weather();
		FString Out = Now.IsCalm() ? Texts.Get(TEXT("effet.meteo")) : Texts.Get(TEXT("effet.meteo.vent"), { { TEXT("vent"), Number(Now.Wind, 0) }, { TEXT("rafale"), Number(Now.Gust, 0) } });
		if (Now.Visibility < 10000)
		{
			Out += Texts.Get(TEXT("effet.meteo.brume"), { { TEXT("distance"), Number(Now.Visibility / 1000, 1) } });
		}
		// L'air normal est celui de 15 °C, au niveau de la mer.
		// Ailleurs, l'air vient du monde, pas de la météo.
		if (const double More = 100 * (Now.Density / 1.225 - 1); FMath::Abs(More) >= 1 && Pilot.Choice.World.IsEmpty())
		{
			Out += Texts.Get(More > 0 ? TEXT("effet.meteo.air_dense") : TEXT("effet.meteo.air_leger"), { { TEXT("pourcent"), Number(FMath::Abs(More), 0) } });
			// Un air froid est plus dense : sans ce rappel, le drone semblerait plus fort qu'en vrai.
			Out += More > 0 ? Texts.Get(TEXT("effet.meteo.batterie")) : FString();
		}
		if (Now.Fall != FDroneUiWeather::EFall::None && Pilot.Choice.World.IsEmpty())
		{
			Out += Texts.Get(Now.Fall == FDroneUiWeather::EFall::Rain ? TEXT("effet.meteo.pluie") : TEXT("effet.meteo.neige"), { { TEXT("force"), Number(Now.FallRate, 0) } });
		}
		static const TCHAR* Walls[] = { nullptr, TEXT("effet.meteo.murs.calcul"), TEXT("effet.meteo.murs.sans"), TEXT("effet.meteo.murs") };
		if (Now.IsCalm())
		{
			return Out;
		}
		Out += Texts.Get(TEXT("effet.meteo.non_calee"));
		const FDroneUiVerdict::EWalls Blown = Judge().Walls;
		if (const TCHAR* Wall = Walls[(int32)Blown])
		{
			Out += Texts.Get(Wall);
		}
		return Blown == FDroneUiVerdict::EWalls::Felt ? Out + Texts.Get(TEXT("effet.meteo.murs.limite")) : Out;
	}
	case EDroneUiRow::Look:
		return Texts.Get(!Pilot.Choice.World.IsEmpty() ? TEXT("effet.ambiance.monde") : Weather().bOwnSky ? TEXT("effet.ambiance.meteo") : Look() == TEXT("night") ? TEXT("effet.ambiance.nuit") : TEXT("effet.ambiance"));
	case EDroneUiRow::Mode:
	{
		const FString Mode = Pilot.Choice.Mode == EDroneUiMode::Free ? Texts.Get(TEXT("effet.mode.libre"))
			: Pilot.Choice.Mode == EDroneUiMode::Duel ? Texts.Get(TEXT("effet.mode.duel"))
			: Pilot.Choice.Mode == EDroneUiMode::Versus && (!Map().bKnown || HasGates()) ? Texts.Get(TEXT("effet.mode.course"))
			: !Map().bKnown															? Texts.Get(TEXT("effet.mode.chrono.ligne"))
			: !HasGates()																? Texts.Get(TEXT("refus.portiques"))
																						: Texts.Get(TEXT("effet.mode.chrono"), { { TEXT("tours"), LexToString(Map().Laps) } });
		// Changer de mode a aussi changé les dégâts : l'écrire.
		return Pilot.bDamageChosen || (Pilot.Choice.Mode != EDroneUiMode::Free && Pilot.Choice.Mode != EDroneUiMode::Duel && Map().bKnown && !HasGates()) ? Mode : Texts.Get(TEXT("effet.mode.degats"), { { TEXT("effet"), Mode }, { TEXT("degats"), Options((int32)EDroneUiRow::Damage)[(int32)Pilot.Choice.Damage].ToLower() } });
	}
	case EDroneUiRow::Damage:
		return Texts.Get(Pilot.Choice.Damage == EDroneUiDamage::Off ? TEXT("effet.degats.non")
			: Pilot.Choice.Damage == EDroneUiDamage::Simplified ? TEXT("effet.degats.simples")
																: TEXT("effet.degats.realistes"));
	default:
		return Texts.Get(TEXT("effet.voler"));
	}
}

FString FDroneUiModel::OtherDrone() const
{
	const FString& Advised = Map().Drone;
	if (Advised.IsEmpty() || Advised == Drone().Id)
	{
		return {};
	}
	const FDroneUiDrone* Fit = Backend->Drones().FindByPredicate([&](const FDroneUiDrone& D) { return D.Id == Advised; });
	return Texts.Get(TEXT("effet.drone.autre"), { { TEXT("nom"), Fit ? NameOf(*Fit) : DroneUiShortName(Advised) } });
}

FString FDroneUiModel::Unlisted(EDroneUiRow Row) const
{
	const TOptional<FDroneUiMessage> Why = Problem(Row);
	return Why ? Texts.Get(Why->Key, Why->Values) : Texts.Get(TEXT("commun.vide"));
}

FDroneUiModel::FPair FDroneUiModel::Verdict() const
{
	if (Current != EDroneUiScreen::PreFlight)
	{
		return {};
	}
	if (bLoading)
	{
		if (Progress < 0)
		{
			return { Texts.Get(TEXT("verdict.chargement")), Texts.Get(TEXT("verdict.chargement.etape"), { { TEXT("etape"), Texts.Get(LoadingStep.Key.IsEmpty() ? FString(TEXT("chargement.carte")) : LoadingStep.Key, LoadingStep.Values) } }) };
		}
		return { Texts.Get(TEXT("verdict.chargement")), Texts.Get(TEXT("verdict.chargement.detail"), { { TEXT("pourcent"), Number(Progress * 100, 0) } }) };
	}
	// Une raison peut venir du simulateur, donc de plusieurs lignes d'un journal.
	auto OneLine = [this](const FString& Key, const auto& Values) { return DroneUiShortName(Texts.Get(Key, Values), 200); };
	if (Notice)
	{
		return { Texts.Get(bStopped ? TEXT("verdict.arret") : TEXT("verdict.refus")), OneLine(Notice->Key, Notice->Values) };
	}
	const FDroneUiVerdict Verdict = Judge();
	const FString Record = RecordText(Verdict);
	auto With = [&](const FString& Why) { return Why.IsEmpty() || Record.IsEmpty() ? Why + Record : Why + TEXT(" ") + Record; };
	switch (Verdict.Kind)
	{
	case FDroneUiVerdict::EKind::Refused:
		return { Texts.Get(TEXT("verdict.refus")), OneLine(Verdict.Reason.Key, Verdict.Reason.Values) };
	case FDroneUiVerdict::EKind::Free:
		return { Texts.Get(TEXT("verdict.libre")), Texts.Get(TEXT("verdict.libre.detail")) };
	case FDroneUiVerdict::EKind::Versus:
		return { Texts.Get(TEXT("verdict.course")), Texts.Get(Weather().IsCalm() ? TEXT("verdict.course.detail") : TEXT("verdict.course.vent")) };
	case FDroneUiVerdict::EKind::Duel:
		return { Texts.Get(TEXT("verdict.duel")), Texts.Get(TEXT("verdict.duel.detail")) };
	case FDroneUiVerdict::EKind::Unranked:
		return { Texts.Get(TEXT("verdict.non_classe")), With(Texts.Get(Verdict.Reason.Key.IsEmpty() ? FString(TEXT("verdict.non_classe.detail")) : Verdict.Reason.Key, Verdict.Reason.Values)) };
	default:
		return { Texts.Get(TEXT("verdict.classe")), With(Verdict.Reason.Key.IsEmpty() ? FString() : Texts.Get(Verdict.Reason.Key, Verdict.Reason.Values)) };
	}
}

TArray<FDroneUiModel::FPair> FDroneUiModel::Help() const
{
	static const TCHAR* Devices[] = { TEXT("aide.radio."), TEXT("aide.manette."), TEXT("aide.clavier."), TEXT("aide.souris.") };
	const FString Device = Devices[(int32)LastInput];
	auto Gesture = [&](const TCHAR* Name, const TCHAR* Meaning) { return FPair{ Texts.Get(Device + Name), Texts.Get(FString(TEXT("aide.")) + Meaning) }; };
	if (IsForWizard(LastInput))
	{
		return { { Texts.Get(TEXT("aide.geste")), Texts.Get(TEXT("aide.valider")) }, { Texts.Get(LastInput == EDroneUiInput::Gamepad ? TEXT("aide.manette.pause") : TEXT("aide.clavier.retour")), Texts.Get(TEXT("aide.annuler")) } };
	}
	const bool bEdit = IsEditing();
	TArray<FPair> Out = { Gesture(TEXT("choisir"), bEdit ? TEXT("changer") : TEXT("choisir")), Gesture(TEXT("valider"), bEdit ? TEXT("garder") : TEXT("valider")) };
	// Au manche d'une radio, gauche et droite valident ou reviennent.
	const bool bValues = Current == EDroneUiScreen::PreFlight || Current == EDroneUiScreen::Hangar || Current == EDroneUiScreen::Settings || IsMore();
	if (LastInput != EDroneUiInput::Radio && !bEdit && bValues && Options(Selected()).Num() > 1)
	{
		Out.Add(Gesture(TEXT("changer"), TEXT("changer")));
	}
	if (Current == EDroneUiScreen::Workshop && LastInput != EDroneUiInput::Radio && !bEdit)
	{
		if (LastInput != EDroneUiInput::Keyboard)
		{
			Out.Add(Gesture(TEXT("tourner"), TEXT("tourner")));
		}
		Out.Add(Gesture(TEXT("eclater"), TEXT("eclater")));
	}
	Out.Add(Gesture(TEXT("retour"), bEdit ? TEXT("annuler") : TEXT("retour")));
	return Out;
}

TArray<EDroneUiPause> FDroneUiModel::PauseRows() const
{
	TArray<EDroneUiPause> Out = { EDroneUiPause::Resume, EDroneUiPause::Respawn, EDroneUiPause::Leave, EDroneUiPause::Tuning };
	if (Backend->AreWorldSettingsKept())
	{
		Out.Add(EDroneUiPause::Preset);
	}
	// Après une chute en vol libre : à la manette comme au clavier, sans bouton de plus.
	if (Backend->CanTurnOver())
	{
		Out.Add(EDroneUiPause::TurnOver);
	}
	if (Backend->CanMend())
	{
		Out.Add(EDroneUiPause::Mend);
	}
	return Out;
}

EDroneUiPause FDroneUiModel::PauseRow(int32 Row) const
{
	const TArray<EDroneUiPause> Rows = PauseRows();
	return Rows.IsValidIndex(Row) ? Rows[Row] : EDroneUiPause::Resume;
}
