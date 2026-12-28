// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiSimExtensions.h"

#include "Algo/Transform.h"
#include "Misc/Paths.h"

static_assert((int32)EDroneUiExtensionState::Damaged == (int32)EDroneExtensionState::Damaged && (int32)EDroneUiMaker::Unknown == (int32)EDroneExtensionMaker::Unknown);

static TArray<FDroneUiExtension> Convert(const TArray<FDroneExtension>& All)
{
	TArray<FDroneUiExtension> Out;
	for (const FDroneExtension& One : All)
	{
		FDroneUiExtension& New = Out.AddDefaulted_GetRef();
		New.Id = One.Id;
		New.File = FPaths::GetCleanFilename(One.Archive);
		New.Name = One.TitleFr;
		New.NameEn = One.TitleEn;
		New.Author = One.Author;
		New.Version = One.Version;
		New.Backup = One.Backup;
		New.Newer = One.Newer;
		New.Problem = One.Problem;
		New.Maker = (EDroneUiMaker)One.Maker;
		New.State = (EDroneUiExtensionState)One.State;
		New.Bytes = One.Bytes;
		New.Archive = One.Archive;
		New.Shown = One.Shown;
		Algo::Transform(One.Adds, New.Adds, [](const FDroneExtension::FAdded& Added) { return FDroneUiExtension::FAdded{ Added.Kind, Added.TitleFr, Added.TitleEn }; });
	}
	return Out;
}

void FDroneUiSimExtensions::Read()
{
	bChanges = false;
	Sim.Read();
}

void FDroneUiSimExtensions::Install(const FDroneUiExtension& Offer, bool bOlderConfirmed)
{
	bChanges = true;
	FDroneExtension Same;
	Same.Archive = Offer.Archive;
	Same.Shown = Offer.Shown;
	Sim.Install(Same, bOlderConfirmed);
}

void FDroneUiSimExtensions::Remove(const FString& Id)
{
	bChanges = true;
	Sim.Remove(Id);
}

void FDroneUiSimExtensions::Restore(const FString& Id)
{
	bChanges = true;
	Sim.Restore(Id);
}

TOptional<FString> FDroneUiSimExtensions::Poll()
{
	if (!Answer)
	{
		Answer = Sim.Poll();
	}
	if (!Answer || (bChanges && !Reopen()))
	{
		return {};
	}
	Found = Convert(Answer->Offers);
	Present = Convert(Answer->Installed);
	const FString Problem = Answer->Problem;
	Answer.Reset();
	return Problem;
}
