// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimExtensions.h"

#include "Async/Async.h"
#include "DroneSimLibrary.h"

namespace
{
constexpr int32 WhySize = 1024;

TArray<FDroneExtension> Copy(const DsExtensionsView& View)
{
	TArray<FDroneExtension> Out;
	for (const DsExtension& One : MakeArrayView(View.extensions, View.count))
	{
		FDroneExtension& New = Out.AddDefaulted_GetRef();
		New.Id = UTF8_TO_TCHAR(One.id);
		New.TitleFr = UTF8_TO_TCHAR(One.title_fr);
		New.TitleEn = UTF8_TO_TCHAR(One.title_en);
		New.Author = UTF8_TO_TCHAR(One.author);
		New.Version = UTF8_TO_TCHAR(One.version);
		New.Backup = UTF8_TO_TCHAR(One.backup);
		New.Problem = UTF8_TO_TCHAR(One.problem);
		New.Newer = UTF8_TO_TCHAR(One.newer);
		New.Archive = UTF8_TO_TCHAR(One.archive);
		New.State = One.state <= DS_CONTENT_DAMAGED ? EDroneExtensionState(One.state) : EDroneExtensionState::Refused;
		New.Maker = One.status <= DS_EXTENSION_UNKNOWN ? EDroneExtensionMaker(One.status) : EDroneExtensionMaker::Unknown;
		New.Bytes = One.bytes;
		New.Shown.Append(One.shown, sizeof(One.shown));
		for (const DsContent& Added : MakeArrayView(One.contents, One.content_count))
		{
			New.Adds.Add({ UTF8_TO_TCHAR(Added.kind), UTF8_TO_TCHAR(Added.title_fr), UTF8_TO_TCHAR(Added.title_en) });
		}
	}
	return Out;
}

/** Relit les deux listes. Attend le disque. */
void Fill(const DsApi& Api, const FString& Root, const FString& Drop, FDroneExtensionAnswer& Out)
{
	char Why[WhySize] = {};
	auto Note = [&]
	{
		if (Out.Problem.IsEmpty())
		{
			Out.Problem = UTF8_TO_TCHAR(Why);
		}
	};
	DsExtensionsView View = {};
	DsOffers* Offers = nullptr;
	if (Api.list_offers(TCHAR_TO_UTF8(*Drop), TCHAR_TO_UTF8(*Root), &Offers, Why, sizeof(Why)) == DS_OK && Api.offers_view(Offers, &View) == DS_OK)
	{
		Out.Offers = Copy(View);
	}
	else
	{
		Note();
	}
	Api.close_offers(Offers);

	DsCatalog* Catalog = nullptr;
	if (Api.open_library(TCHAR_TO_UTF8(*DroneSim::GameFile(DroneSim::EGameFile::Base)), TCHAR_TO_UTF8(*Root), &Catalog, Why, sizeof(Why)) == DS_OK && Api.catalog_extensions(Catalog, &View) == DS_OK)
	{
		Out.Installed = Copy(View);
	}
	else
	{
		Note();
	}
	Api.close_catalog(Catalog);
}
}

FDroneExtensions::~FDroneExtensions()
{
	if (Answer.IsValid())
	{
		Answer.Wait();
	}
}

void FDroneExtensions::Ask(TUniqueFunction<FString()> Work)
{
	if (IsBusy())
	{
		return;
	}
	Answer = Async(EAsyncExecution::Thread, [Root = Root, Drop = Drop, Work = MoveTemp(Work)]
	{
		FDroneExtensionAnswer Out;
		const DsApi* Api = DroneSim::Api();
		if (!Api)
		{
			Out.Problem = DroneSim::LoadError();
			return Out;
		}
		Out.Problem = Work();
		Fill(*Api, Root, Drop, Out);
		if (!Out.Problem.IsEmpty())
		{
			// Avec le numéro de l'erreur du système, s'il y en a une.
			UE_LOG(LogDroneSim, Warning, TEXT("Extensions : %s"), *Out.Problem);
		}
		return Out;
	});
}

void FDroneExtensions::Read()
{
	Ask([] { return FString(); });
}

void FDroneExtensions::Install(const FDroneExtension& Offer, bool bOlderConfirmed)
{
	Ask([Root = Root, Archive = Offer.Archive, Shown = Offer.Shown, bOlderConfirmed]
	{
		char Why[WhySize] = {};
		const bool bRight = Shown.Num() == sizeof(DsExtension::shown);
		DroneSim::Api()->install_extension(TCHAR_TO_UTF8(*Archive), TCHAR_TO_UTF8(*Root), bRight ? Shown.GetData() : nullptr, bOlderConfirmed, Why, sizeof(Why));
		return FString(UTF8_TO_TCHAR(Why));
	});
}

void FDroneExtensions::Remove(const FString& Id)
{
	Ask([Root = Root, Id]
	{
		char Why[WhySize] = {};
		DroneSim::Api()->remove_extension(TCHAR_TO_UTF8(*Root), TCHAR_TO_UTF8(*Id), Why, sizeof(Why));
		return FString(UTF8_TO_TCHAR(Why));
	});
}

void FDroneExtensions::Restore(const FString& Id)
{
	Ask([Root = Root, Id]
	{
		char Why[WhySize] = {};
		DroneSim::Api()->restore_extension(TCHAR_TO_UTF8(*Root), TCHAR_TO_UTF8(*Id), Why, sizeof(Why));
		return FString(UTF8_TO_TCHAR(Why));
	});
}

TOptional<FDroneExtensionAnswer> FDroneExtensions::Poll()
{
	if (!Answer.IsValid() || !Answer.IsReady())
	{
		return {};
	}
	FDroneExtensionAnswer Out = Answer.Get();
	Answer.Reset();
	return Out;
}
