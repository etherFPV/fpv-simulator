// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiPrefs.h"
#include "DroneUiStick.h"
#include "DroneUiTexts.h"

/** Flight : rien n'est dessiné, le jeu a les commandes. */
enum class EDroneUiScreen : uint8 { Home, PreFlight, Settings, Flight, Pause, Controls, Image, Sound, Wizard };
constexpr int32 DroneUiScreens = 9;
enum class EDroneUiSetting : uint8 { Theme, Language, Ghost };
constexpr int32 DroneUiSettings = 3;
/** Puis trois écrans : commandes, image et son. */
constexpr int32 DroneUiMoreScreens = 3;
enum class EDroneUiPause : uint8 { Resume, Respawn, Leave };
/** Dernier appareil utilisé : il décide de la ligne d'aide. */
enum class EDroneUiInput : uint8 { Radio, Gamepad, Keyboard, Mouse };

/** Un nom vient d'un fichier ou d'un appareil : une seule ligne, coupée à une longueur fixe. */
DRONEUIMODEL_API FString DroneUiShortName(const FString& Name, int32 Max = 28);

/** Nouvelle fenêtre à l'essai. */
struct FDroneUiTrial
{
	FDroneUiWindow Before;
	/** 0 avant la première image. */
	double End = 0;
	int32 Left = 15;
};

/** Écrans, choix et textes, sans aucun affichage. Quatre actions suffisent partout : haut, bas, valider, retour. */
class DRONEUIMODEL_API FDroneUiModel
{
public:
	struct FRow
	{
		FString Label, Value, Count;
	};
	struct FPair
	{
		FString Name, Detail;
	};

	FDroneUiModel(TSharedRef<IDroneUiBackend> InBackend, FDroneUiTexts InTexts, FDroneUiPrefs InPrefs = {});

	/** Textes d'une langue ; sans cela, la langue change sans que les textes suivent. */
	TFunction<FDroneUiTexts(const FString& Language)> LoadTexts;
	/** Un choix ou un réglage vient de changer : à enregistrer. Faux si c'est raté : le pilote est prévenu, et l'action suivante réessaie. */
	TFunction<bool(const FDroneUiPrefs&)> OnPrefs;
	/** Message montré jusqu'à la prochaine action. */
	void Notify(const FDroneUiMessage& Message);


	void Do(EDroneUiAction Action, EDroneUiInput From);
	/** Souris : survol, puis clic sur une ligne. */
	void Hover(int32 Row);
	void Click(int32 Row);
	/** Manche droit d'une manette vue par Unreal. */
	void PadStick(const FVector2D& Stick, double Now);
	/** Faux avec une radio : Unreal peut la voir comme une manette, et le geste compterait deux fois. */
	bool UsesPad() const { return LastDevice != EDroneUiDevice::Radio; }
	/** Pendant l'étalonnage, les gestes d'une manette ne vont pas aux menus : son bouton Options abandonne. Faux sur un autre écran. */
	bool CancelWizard();
	/** À chaque image : lit la radio et l'avancement d'un vol demandé. */
	void Tick(double Now);

	/** Change à chaque modification visible, sauf l'avancement d'un chargement, à relire dans `Verdict`. */
	uint32 Revision() const { return Changes; }
	EDroneUiScreen Screen() const { return Current; }
	int32 Selected() const { return Chosen[(int32)Current]; }
	bool IsEditing() const { return BeforeEdit.IsSet(); }
	bool IsLoading() const { return bLoading; }
	const FDroneUiPrefs& Prefs() const { return Pilot; }
	const FDroneUiChoice& Choice() const { return Pilot.Choice; }
	/** Contenus choisis ; vides s'ils ne sont pas dans la liste. */
	const FDroneUiMap& Map() const;
	const FDroneUiDrone& Drone() const;
	const FDroneUiWeather& Weather() const;
	/** Ambiance du vol à venir : choisie pour cette carte, ou sa première. « clear » si la météo impose le ciel. */
	FString Look() const;

	FString Title() const;
	/** Mention permanente quand les données sont inventées, vide sinon. */
	FString Banner() const;
	FString Subtitle() const;
	TArray<FRow> Rows() const;
	/** Accueil : état de l'appareil et de Betaflight. */
	TArray<FPair> Status() const;
	/** Avant le vol : ce que change la ligne choisie. */
	FString Effect() const;
	/** Avant le vol : classement et record, refus, ou chargement. */
	FPair Verdict() const;
	/** Gestes du dernier appareil utilisé. Le dernier est toujours le retour. */
	TArray<FPair> Help() const;

private:
	int32 RowCount() const;

	/** Commandes, étalonnage, image et son : DroneUiSettingsScreens.cpp. */
	bool IsMore() const { return Current >= EDroneUiScreen::Controls; }
	int32 MoreCount() const;
	TArray<FString> MoreOptions(int32 Row) const;
	int32 MoreRank(int32 Row) const;
	void SetMoreRank(int32 Row, int32 Rank);
	void OpenMore(EDroneUiScreen Screen);
	void MoreAccept();
	void MoreBack();
	/** Passe les réglages au jeu, et relit les appareils. */
	void SyncMore();
	FString MoreLabel(int32 Row) const;
	/** Valeur d'une ligne sans choix. */
	FString MoreValue(int32 Row) const;
	/** Position lue d'un manche, ou vide. */
	FString StickText(int32 Row) const;
	FString MoreTitle() const;
	FString MoreSubtitle() const;
	/** Définitions proposées, avec celle en cours. */
	TArray<FIntPoint> Sizes() const;
	void TickTrial(double Now);
	/** Revient à l'image d'avant l'essai. */
	void EndTrial();
	/** Ce geste est pour l'étalonnage, pas pour les menus. */
	bool IsForWizard(EDroneUiInput From) const { return Current == EDroneUiScreen::Wizard && Live.Step != EDroneUiStep::Done && (From == EDroneUiInput::Radio || From == EDroneUiInput::Gamepad); }

	/** Prêt à voler : appareil étalonné, et Betaflight en ordre. */
	bool IsReady() const { return LastDevice != EDroneUiDevice::None && bLastCalibrated && (LastBetaflight == EDroneUiBetaflight::Ready || LastBetaflight == EDroneUiBetaflight::Installed); }
	/** Relit l'état du jeu. Un premier choix, vide, devient le premier de sa liste ; un choix disparu reste tel quel. */
	void Refresh();
	/** Contenus d'une ligne : cartes, drones ou météos. */
	TArray<const FDroneUiContent*> Contents(EDroneUiRow Row) const;
	FString& ChosenId(EDroneUiRow Row) { return Row == EDroneUiRow::Map ? Pilot.Choice.Map : Row == EDroneUiRow::Drone ? Pilot.Choice.Drone : Pilot.Choice.Weather; }
	const FString& ChosenId(EDroneUiRow Row) const { return const_cast<FDroneUiModel*>(this)->ChosenId(Row); }
	/** Contenu choisi ; nul s'il a disparu. */
	const FDroneUiContent* Find(EDroneUiRow Row) const;
	/** Ambiances possibles avec cette carte et cette météo, jamais vide. */
	TArray<FString> Looks() const;
	FString NameOf(const FDroneUiContent& Content) const;
	/** Problème du contenu choisi, ou vide. */
	TOptional<FDroneUiMessage> Problem(EDroneUiRow Row) const;
	FDroneUiVerdict Judge() const;
	/** Rang de la valeur choisie, ou INDEX_NONE. */
	int32 Rank(int32 Row) const;
	void SetRank(int32 Row, int32 Rank);
	/** Le mode décide des dégâts tant que le pilote ne les a pas choisis. */
	void Follow();
	bool HasGates() const { return Map().Gates.Num() > 0; }
	/** Phrase d'une ligne dont le contenu n'est pas dans la liste. */
	FString Unlisted(EDroneUiRow Row) const;
	void Resume();
	void SetLanguage(const FString& Language);
	/** Valeurs possibles d'une ligne de l'écran. */
	TArray<FString> Options(int32 Row) const;
	void ChangeValue(int32 Step);
	void Accept();
	void Back();
	void Open(EDroneUiScreen Screen);
	FString Number(double Value, int32 Decimals) const;
	/** Records à battre, ou pourquoi il n'y en a pas ; vide si le verdict n'en parle pas. */
	FString RecordText(const FDroneUiVerdict& Verdict) const;

	TSharedRef<IDroneUiBackend> Backend;
	FDroneUiTexts Texts;
	TArray<EDroneUiEntry> Entries;
	FDroneUiStick Radio{ true };
	FDroneUiStick Pad{ false };
	EDroneUiInput LastInput = EDroneUiInput::Keyboard;
	EDroneUiDevice LastDevice = EDroneUiDevice::None;
	bool bLastCalibrated = false;
	EDroneUiBetaflight LastBetaflight = EDroneUiBetaflight::Stopped;
	EDroneUiScreen Current = EDroneUiScreen::Home;
	/** Ligne choisie de chaque écran. */
	int32 Chosen[DroneUiScreens] = {};

	/** Choix et réglages du pilote, et leur dernière version enregistrée. */
	FDroneUiPrefs Pilot, Saved;
	bool bUnsaved = false;
	/** Ce qu'il y avait avant la modification en cours. */
	TOptional<FDroneUiPrefs> BeforeEdit;
	/** Derniers appareils lus, et ce que le jeu a déjà reçu. */
	FDroneUiControls Live;
	FString ChosenDevice;
	bool bControls = false;
	FDroneUiOptions Applied;
	/** Fenêtre composée à l'écran, pas encore essayée. */
	FDroneUiWindow Draft, BeforeDraft;
	TOptional<FDroneUiTrial> Trial;
	/** Ce que montraient les listes : un contenu peut disparaître ou être refusé. */
	TArray<int32> Seen;
	/** Dernier verdict montré : un record finit de se lire sans aucun geste. */
	FString Said;

	bool bLoading = false;
	double Progress = 0;
	FDroneUiMessage LoadingStep;
	/** Message ponctuel, effacé à l'action suivante. */
	TOptional<FDroneUiMessage> Notice;
	/** Pourquoi le vol en pause ne peut plus reprendre. */
	TOptional<FDroneUiMessage> Stuck;
	/** Le message vient d'un vol commencé, pas d'un refus. */
	bool bStopped = false;
	uint32 Changes = 0;
};
