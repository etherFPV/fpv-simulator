// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneLessons.h"

#include "Async/Async.h"
#include "DroneSimLibrary.h"

static_assert((uint32)EDroneLessonFlight::Angle == DS_WANTED_ANGLE && (uint32)EDroneLessonFlight::Acro == DS_WANTED_ACRO);

namespace
{
template <typename T, size_t N>
FString FromRust(const T (&Text)[N])
{
	return UTF8_TO_TCHAR(reinterpret_cast<const char*>(Text));
}

/** Attend le disque. Tout thread, tant que le catalogue reste ouvert. */
TArray<FDroneLesson> ReadAll(const DsCatalog& Catalog, const FString& Folder, const FString& Profile)
{
	const DsApi* Api = DroneSim::Api();
	TArray<FDroneLesson> Out;
	DsCatalogView View = {};
	if (!Api || Api->catalog_view(&Catalog, &View) != DS_OK)
	{
		return Out;
	}
	for (const DsContent& One : MakeArrayView(View.contents, View.count))
	{
		if (FCStringAnsi::Strcmp(One.kind, "lesson") != 0)
		{
			continue;
		}
		FDroneLesson& New = Out.AddDefaulted_GetRef();
		New.Id = UTF8_TO_TCHAR(One.id);
		New.TitleFr = UTF8_TO_TCHAR(One.title_fr);
		New.TitleEn = UTF8_TO_TCHAR(One.title_en);
		New.Problem = UTF8_TO_TCHAR(One.problem);
		DsModeInfo Info = {};
		char Why[512] = {};
		if (One.state != DS_CONTENT_AVAILABLE)
		{
			continue;
		}
		if (Api->mode_info(&Catalog, One.id, &Info, Why, sizeof(Why)) != DS_OK)
		{
			New.Problem = UTF8_TO_TCHAR(Why);
			continue;
		}
		New.GoalFr = FromRust(Info.text.fr);
		New.GoalEn = FromRust(Info.text.en);
		New.Map = FromRust(Info.map);
		New.Drone = FromRust(Info.drone);
		New.Weather = FromRust(Info.weather);
		New.Requires = FromRust(Info.prerequisite);
		New.Flight = EDroneLessonFlight(Info.flight_mode);
		New.Needed = Info.needed;
		New.Last = Info.last;
		if (Folder.IsEmpty())
		{
			continue;
		}
		for (const uint32 Device : { DS_DEVICE_RADIO, DS_DEVICE_GAMEPAD })
		{
			DsProgress Found = {};
			const bool bRead = Api->progress_get(&Catalog, TCHAR_TO_UTF8(*Folder), TCHAR_TO_UTF8(*Profile), One.id, Device, &Found, Why, sizeof(Why)) == DS_OK;
			if (!bRead)
			{
				New.Unread = UTF8_TO_TCHAR(Why);
				break;
			}
			if (Why[0])
			{
				New.Note = UTF8_TO_TCHAR(Why);
			}
			(Device == DS_DEVICE_RADIO ? New.Radio : New.Gamepad) = { int32(Found.successes), int32(Found.tries), int32(Found.total), Found.done != 0 };
		}
	}
	return Out;
}
}

FDroneLessonReader::~FDroneLessonReader()
{
	if (Reading.IsValid())
	{
		// Elle lit encore le catalogue.
		Reading.Wait();
	}
}

const TArray<FDroneLesson>* FDroneLessonReader::Get(const DsCatalog& Catalog, const FString& Folder, const FString& Profile)
{
	if (Reading.IsValid() && Reading.IsReady())
	{
		Lessons = Reading.Consume();
	}
	if (Reading.IsValid())
	{
		return nullptr;
	}
	if (!bFresh)
	{
		// `Forget` pendant une lecture en redemande une autre.
		bFresh = true;
		Reading = Async(EAsyncExecution::Thread, [Read = &Catalog, Folder, Profile] { return ReadAll(*Read, Folder, Profile); });
		return nullptr;
	}
	return &Lessons;
}
