// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiExtensions.h"

#include "Misc/Paths.h"

/** Au-delà, la liste des ajouts se termine par « et 12 autres ». */
static constexpr int32 MostAdded = 6;

/** Une seule ligne, coupée à une longueur fixe. */
static FString Line(const FString& Text, int32 Max)
{
	FString Out;
	for (const TCHAR C : Text.Left(Max + 1))
	{
		Out += FChar::IsControl(C) ? TEXT(' ') : C;
	}
	return Out.Len() > Max ? Out.Left(Max - 1) + TEXT("…") : Out;
}

static bool IsSame(const FString& A, const FString& B)
{
	return A.Equals(B, ESearchCase::CaseSensitive);
}

FDroneUiExtensionsScreen::FDroneUiExtensionsScreen(TSharedRef<IDroneUiExtensions> InGame, FDroneUiTexts InTexts, bool bInEnglish)
	: Game(InGame), Texts(MoveTemp(InTexts)), bEnglish(bInEnglish)
{
}

void FDroneUiExtensionsScreen::Open()
{
	Current = EStep::List;
	Chosen[0] = 0;
	Notice.Reset();
	++Changes;
	// Une installation commencée avant de quitter l'écran se finit d'abord.
	if (!Doing)
	{
		Doing = Say(TEXT("lecture"));
		Success.Reset();
		Game->Read();
	}
}

void FDroneUiExtensionsScreen::Tick()
{
	const TOptional<FString> Answer = Doing ? Game->Poll() : TOptional<FString>();
	if (!Answer)
	{
		return;
	}
	Notice = Answer->IsEmpty() ? Success : Say(TEXT("echec"), { { TEXT("raison"), Line(*Answer, 300) } });
	Doing.Reset();
	// Les listes viennent de changer : une fiche ouverte ne vaut plus rien.
	Go(EStep::List);
}

void FDroneUiExtensionsScreen::Go(EStep Step)
{
	Current = Step;
	int32& Row = Chosen[(int32)Step];
	Row = Step == EStep::List ? FMath::Clamp(Row, 0, RowCount() - 1) : 0;
	++Changes;
}

const FDroneUiExtension* FDroneUiExtensionsScreen::At(int32 Row) const
{
	const TArray<FDroneUiExtension>&Offers = Game->Offers(), &Installed = Game->Installed();
	return Offers.IsValidIndex(Row) ? &Offers[Row] : Installed.IsValidIndex(Row - Offers.Num()) ? &Installed[Row - Offers.Num()] : nullptr;
}

const FDroneUiExtension* FDroneUiExtensionsScreen::InstalledAs(const FString& Id) const
{
	return Game->Installed().FindByPredicate([&](const FDroneUiExtension& One) { return IsSame(One.Id, Id); });
}

TArray<EDroneUiExtensionAct> FDroneUiExtensionsScreen::Acts() const
{
	TArray<EDroneUiExtensionAct> Out;
	if (Subject.IsOffer())
	{
		if (Subject.State == EDroneUiExtensionState::Good)
		{
			Out.Add(EDroneUiExtensionAct::Install);
		}
	}
	else
	{
		if (!Subject.Backup.IsEmpty())
		{
			Out.Add(EDroneUiExtensionAct::Restore);
		}
		Out.Add(EDroneUiExtensionAct::Remove);
	}
	Out.Add(EDroneUiExtensionAct::Back);
	return Out;
}

FString FDroneUiExtensionsScreen::ActText(EDroneUiExtensionAct Act) const
{
	switch (Act)
	{
	case EDroneUiExtensionAct::Install:
	{
		const FDroneUiExtension* Now = InstalledAs(Subject.Id);
		return !Now ? Say(TEXT("installer")) : IsSame(Now->Version, Subject.Version) ? Say(TEXT("reinstaller")) : Say(TEXT("remplacer"), { { TEXT("version"), Line(Now->Version, 20) } });
	}
	case EDroneUiExtensionAct::Restore:
		return Say(TEXT("revenir"), { { TEXT("version"), Line(Subject.Backup, 20) } });
	case EDroneUiExtensionAct::Remove:
		return Say(TEXT("retirer"));
	default:
		return Say(TEXT("retour"));
	}
}

int32 FDroneUiExtensionsScreen::RowCount() const
{
	// Après les extensions : « Chercher de nouveau ». À la confirmation : « Annuler », puis l'action.
	return Current == EStep::List ? Game->Offers().Num() + Game->Installed().Num() + 1 : Current == EStep::Sheet ? Acts().Num() : 2;
}

bool FDroneUiExtensionsScreen::Do(EDroneUiAction Action)
{
	if (Action == EDroneUiAction::Back)
	{
		return Back();
	}
	if (Doing)
	{
		return true;
	}
	Notice.Reset();
	++Changes;
	if (Action == EDroneUiAction::Accept)
	{
		return Accept();
	}
	if (Action == EDroneUiAction::Up || Action == EDroneUiAction::Down)
	{
		int32& Row = Chosen[(int32)Current];
		Row = (Row + (Action == EDroneUiAction::Down ? 1 : RowCount() - 1)) % RowCount();
	}
	return true;
}

void FDroneUiExtensionsScreen::Hover(int32 Row)
{
	if (!Doing && Row >= 0 && Row < RowCount() && Row != Selected())
	{
		Chosen[(int32)Current] = Row;
		++Changes;
	}
}

bool FDroneUiExtensionsScreen::Click(int32 Row)
{
	if (Doing || Row < 0 || Row >= RowCount())
	{
		return true;
	}
	Chosen[(int32)Current] = Row;
	return Do(EDroneUiAction::Accept);
}

bool FDroneUiExtensionsScreen::Back()
{
	// Pendant une installation, la fiche reste derrière : on quitte l'écran, et elle continue.
	if (Current == EStep::List || Doing)
	{
		return false;
	}
	Notice.Reset();
	Go(Current == EStep::Confirm ? EStep::Sheet : EStep::List);
	return true;
}

bool FDroneUiExtensionsScreen::Accept()
{
	if (Current == EStep::List)
	{
		if (const FDroneUiExtension* One = At(Selected()))
		{
			Subject = *One;
			Go(EStep::Sheet);
		}
		else
		{
			Open();
		}
		return true;
	}
	if (Current == EStep::Confirm && Selected() == 0)
	{
		return Back();
	}
	const EDroneUiExtensionAct Act = Current == EStep::Sheet ? Acts()[Selected()] : Wanted;
	if (Act == EDroneUiExtensionAct::Back)
	{
		return Back();
	}
	if (!Game->CanChange())
	{
		Notice = Say(TEXT("en_vol"));
		return true;
	}
	if (Current == EStep::Sheet)
	{
		Wanted = Act;
		bOlderWarned = Act == EDroneUiExtensionAct::Install && !Subject.Newer.IsEmpty();
		Go(EStep::Confirm);
	}
	else
	{
		Start();
	}
	return true;
}

void FDroneUiExtensionsScreen::Start()
{
	const TMap<FString, FString> Names = { { TEXT("nom"), NameOf(Subject) }, { TEXT("version"), Line(Wanted == EDroneUiExtensionAct::Restore ? Subject.Backup : Subject.Version, 20) } };
	if (Wanted == EDroneUiExtensionAct::Install)
	{
		Doing = Say(TEXT("installer.en_cours"), Names);
		Success = Say(TEXT("installer.fait"), Names);
		Game->Install(Subject, bOlderWarned);
	}
	else if (Wanted == EDroneUiExtensionAct::Restore)
	{
		Doing = Say(TEXT("revenir.en_cours"), Names);
		Success = Say(TEXT("revenir.fait"), Names);
		Game->Restore(Subject.Id);
	}
	else
	{
		Doing = Say(TEXT("retirer.en_cours"), Names);
		Success = Say(TEXT("retirer.fait"), Names);
		Game->Remove(Subject.Id);
	}
}

FString FDroneUiExtensionsScreen::NameOf(const FDroneUiExtension& One) const
{
	const FString& Name = bEnglish && !One.NameEn.IsEmpty() ? One.NameEn : One.Name;
	return Line(!Name.IsEmpty() ? Name : !One.Id.IsEmpty() ? One.Id : One.File, 40);
}

FString FDroneUiExtensionsScreen::Title() const
{
	if (Current == EStep::List)
	{
		return Say(TEXT("titre"));
	}
	return Current == EStep::Sheet ? NameOf(Subject) : Say(TEXT("confirmer"), { { TEXT("action"), ActText(Wanted) }, { TEXT("nom"), NameOf(Subject) } });
}

FString FDroneUiExtensionsScreen::Subtitle() const
{
	if (Doing)
	{
		// Une simple lecture n'a rien à dire de plus.
		return Success.IsEmpty() ? *Doing : *Doing + TEXT(" ") + Say(TEXT("en_cours.suite"));
	}
	if (!Notice.IsEmpty())
	{
		return Notice;
	}
	if (Current == EStep::Confirm && bOlderWarned)
	{
		return Say(TEXT("installer.ancienne"), { { TEXT("version"), Line(Subject.Version, 20) }, { TEXT("recente"), Line(Subject.Newer, 20) } });
	}
	if (Current == EStep::Confirm)
	{
		return Wanted == EDroneUiExtensionAct::Remove ? Say(TEXT("retirer.suite")) : Wanted == EDroneUiExtensionAct::Restore ? Say(TEXT("revenir.suite")) : Say(Subject.Maker == EDroneUiMaker::Official ? TEXT("installer.officielle") : TEXT("installer.communaute"));
	}
	return Say(TEXT("dossier"), { { TEXT("dossier"), Game->Folder() } });
}

TArray<FDroneUiModel::FRow> FDroneUiExtensionsScreen::Rows() const
{
	TArray<FDroneUiModel::FRow> Out;
	if (Current == EStep::Sheet)
	{
		for (const EDroneUiExtensionAct Act : Acts())
		{
			Out.Add({ ActText(Act) });
		}
		return Out;
	}
	if (Current == EStep::Confirm)
	{
		return { { Say(TEXT("annuler")) }, { ActText(Wanted) } };
	}
	for (int32 Row = 0; Row < RowCount() - 1; ++Row)
	{
		const FDroneUiExtension& One = *At(Row);
		static const TCHAR* States[] = { TEXT("etat.active"), TEXT("etat.incomplete"), TEXT("etat.refusee"), TEXT("etat.abimee") };
		const bool bNew = One.IsOffer() && One.State == EDroneUiExtensionState::Good;
		Out.Add({ NameOf(One), Say(bNew ? TEXT("etat.trouvee") : States[(int32)One.State]), Line(One.Version, 20) });
	}
	Out.Add({ Say(TEXT("chercher")) });
	return Out;
}

TArray<FString> FDroneUiExtensionsScreen::Details() const
{
	const FDroneUiExtension* One = Aimed();
	if (!One)
	{
		return Game->Offers().Num() + Game->Installed().Num() || Doing ? TArray<FString>() : TArray<FString>{ Say(TEXT("aucune")) };
	}
	TArray<FString> Out;
	static const TCHAR* Makers[] = { TEXT("signature.officielle"), TEXT("signature.communaute"), TEXT("signature.inconnue") };
	Out.Add(Say(Makers[(int32)One->Maker]));
	if (!One->Problem.IsEmpty())
	{
		Out.Add(Line(One->Problem, 300));
		if (!One->IsOffer() && (One->State == EDroneUiExtensionState::Missing || One->State == EDroneUiExtensionState::Damaged))
		{
			Out.Add(Say(TEXT("reparer")));
		}
	}
	if (One->Maker == EDroneUiMaker::Unknown)
	{
		return Out;
	}
	// Sans signature, n'importe qui peut écrire n'importe quel nom.
	Out.Add(Say(One->Maker == EDroneUiMaker::Official ? TEXT("auteur") : TEXT("auteur.annonce"), { { TEXT("nom"), Line(One->Author, 80) } }));
	const bool bSmall = One->Bytes < 1000 * 1000;
	FString Number = bSmall ? LexToString(FMath::DivideAndRoundUp<int64>(One->Bytes, 1000)) : FString::Printf(TEXT("%.1f"), One->Bytes / 1e6);
	Number.ReplaceInline(TEXT("."), *Say(TEXT("virgule")));
	Out.Add(Say(bSmall ? TEXT("taille.ko") : TEXT("taille.mo"), { { TEXT("n"), Number }, { TEXT("version"), Line(One->Version, 20) } }));
	for (int32 i = 0; i < FMath::Min(One->Adds.Num(), MostAdded); ++i)
	{
		const FDroneUiExtension::FAdded& Added = One->Adds[i];
		// Un genre plus récent que ce jeu reste annoncé.
		const FString Kind = TEXT("genre.") + Added.Kind;
		Out.Add(Say(Texts.Table.Contains(Kind) ? *Kind : TEXT("genre.autre"), { { TEXT("nom"), Line(bEnglish && !Added.NameEn.IsEmpty() ? Added.NameEn : Added.Name, 40) } }));
	}
	if (One->Adds.Num() > MostAdded)
	{
		Out.Add(Say(TEXT("genre.suite"), { { TEXT("n"), LexToString(One->Adds.Num() - MostAdded) } }));
	}
	return Out;
}

TArray<FDroneUiModel::FPair> FDroneUiExtensionsScreen::Help() const
{
	TArray<FDroneUiModel::FPair> Out;
	if (!Doing)
	{
		Out.Add({ Say(TEXT("aide.choisir")), Say(TEXT("aide.choisir.detail")) });
		Out.Add({ Say(TEXT("aide.valider")), Say(TEXT("aide.valider.detail")) });
	}
	Out.Add({ Say(TEXT("aide.retour")), Say(Doing ? TEXT("aide.retour.continue") : TEXT("aide.retour.detail")) });
	return Out;
}
