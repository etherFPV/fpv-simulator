// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneUiTexts.h"

#include "Dom/JsonObject.h"
#include "Misc/FileHelper.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

DEFINE_LOG_CATEGORY_STATIC(LogDroneUiTexts, Log, All);

bool FDroneUiTexts::Load(const FString& File)
{
	Table.Reset();
	FString Content;
	TSharedPtr<FJsonObject> Json;
	if (!FFileHelper::LoadFileToString(Content, *File) || !FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Content), Json) || !Json)
	{
		UE_LOG(LogDroneUiTexts, Error, TEXT("Textes illisibles : %s"), *File);
		return false;
	}
	for (const auto& Entry : Json->Values)
	{
		Table.Add(FString(Entry.Key), Entry.Value->AsString());
	}
	return true;
}

FString FDroneUiTexts::Get(const FString& Key, const TMap<FString, FString>& Values) const
{
	const FString* Text = Table.Find(Key);
	if (!Text)
	{
		UE_LOG(LogDroneUiTexts, Error, TEXT("Texte absent : %s"), *Key);
		return Key;
	}
	FStringFormatNamedArguments Args;
	for (const auto& [Name, Value] : Values)
	{
		Args.Add(Name, Value);
	}
	return FString::Format(**Text, Args);
}

TArray<FString> FDroneUiTexts::Differences(const FDroneUiTexts& A, const FDroneUiTexts& B)
{
	TArray<FString> Out;
	for (const auto& [Key, Text] : A.Table)
	{
		if (!B.Table.Contains(Key))
		{
			Out.Add(Key);
		}
	}
	for (const auto& [Key, Text] : B.Table)
	{
		if (!A.Table.Contains(Key))
		{
			Out.Add(Key);
		}
	}
	return Out;
}
