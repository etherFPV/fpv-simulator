// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneUiLessons.h"
#include "DroneUiPrefs.h"
#include "DroneUiStick.h"
#include "DroneUiTexts.h"

/** Flight : rien n'est dessiné, le jeu a les commandes. */
enum class EDroneUiScreen : uint8 { Home, PreFlight, Settings, Flight, Pause, Lessons, Hangar, Controls, Image, Sound, Betaflight, Osd, Access, Wizard, Rates, Angle, Versions, Problems, Bench, Workshop, Details };
constexpr int32 DroneUiScreens = 21;
/** Écran « Ton drone » : le choisir, voler, ou le préparer. */
enum class EDroneUiHangar : uint8 { Drone, Fly, Hardware, Betaflight, Controls };
constexpr int32 DroneUiHangarRows = 5;
enum class EDroneUiSetting : uint8 { Theme, Language };
constexpr int32 DroneUiSettings = 2;
/** Établi : le logiciel, les réglages rapides, l'état, puis l'aide. */
enum class EDroneUiBenchRow : uint8 { Web, App, Quick, Usb, Link, Save, Motors, Works, Absent };
constexpr int32 DroneUiBenchRows = 9;
/** Puis six écrans, de Controls à Access. Huit lignes en tout : la place d'un écran. */
constexpr int32 DroneUiMoreScreens = 6;
/** Lignes de la pause. Les quatre premières toujours ; les autres selon le vol, voir `PauseRows`. Tuning ne fait rien : il dit où régler Betaflight. Preset : seulement si le vol garde des réglages qui ne suivent plus le préréglage de son monde. */
enum class EDroneUiPause : uint8 { Resume, Respawn, Leave, Tuning, Preset, TurnOver, Mend };
/** Dernier appareil utilisé : il décide de la ligne d'aide. */
enum class EDroneUiInput : uint8 { Radio, Gamepad, Keyboard, Mouse };

/** Un nom vient d'un fichier ou d'un appareil : une seule ligne, coupée à une longueur fixe. */
DRONEUIMODEL_API FString DroneUiShortName(const FString& Name, int32 Max = 28);

class FDroneUiExtensionsScreen;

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
		/** Grisée : à lire, rien à choisir. */
		bool bOff = false;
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
	/** Le bouton, la touche ou la souris qui validait est relâché : un geste risqué trop court ne fait rien. */
	void Release();
	/** À chaque image : lit la radio et l'avancement d'un vol demandé. */
	void Tick(double Now);

	/** Change à chaque modification visible, sauf l'avancement d'un chargement, à relire dans `Verdict`. */
	uint32 Revision() const { return Changes; }
	EDroneUiScreen Screen() const { return Current; }
	int32 Selected() const { return School ? School->Selected() : Chosen[(int32)Current]; }
	bool IsEditing() const { return BeforeEdit.IsSet(); }
	bool IsLoading() const { return bLoading; }
	/** Fiche du drone montré à côté de « Ton drone ». */
	TArray<FPair> Sheet() const;
	/** Page « Extensions », ouverte par-dessus l'accueil ; nulle sinon. Les gestes passent toujours par ce modèle. */
	TSharedPtr<FDroneUiExtensionsScreen> Extensions() const { return bExtensions ? Page : nullptr; }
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
	/** Leçons : progression, limites du simulateur, puis conseil après un essai ; ou vide. */
	FString Note() const { return School ? School->Note() : FString(); }
	/** Accueil : état de l'appareil et de Betaflight. */
	TArray<FPair> Status() const;
	/** Avant le vol : ce que change la ligne choisie. Atelier : message, refus ou explication, à côté des lignes. */
	FString Effect() const;
	/** Écran Commandes : appareil lu, et ce que règle la ligne choisie : voie de 0 à 3, FDroneUiControls::Both ou INDEX_NONE. */
	const FDroneUiControls& Controls() const { return Live; }
	/** Drone à dessiner, gardé ou brouillon ; nul sans fiches de pièces, ou pas encore lu. */
	TSharedPtr<const FDroneSimModel> Drawing(bool bKept) const;
	/** Débuts des emplacements que règle la ligne choisie, comme « motor. ». */
	TArray<FString> ChosenPieces() const;
	/** Atelier, sous le dessin : avis, répartition du poids et vivacité par rapport au drone gardé. */
	FString ShopFigures() const;
	FString Say(const TCHAR* Key) const { return Texts.Get(Key); }
	int32 ControlsFocus() const;
	/** Avant le vol : classement et record, refus, ou chargement. */
	FPair Verdict() const;
	/** Gestes du dernier appareil utilisé. Le dernier est toujours le retour. */
	TArray<FPair> Help() const;

private:
	int32 RowCount() const;
	/** Suit l'écran des leçons ouvert, ou revient à l'accueil. */
	void SyncSchool();

	/** Ouverts depuis les réglages ou l'accueil : DroneUiSettingsScreens.cpp. */
	bool IsMore() const { return Current >= EDroneUiScreen::Controls; }
	int32 MoreCount() const;
	TArray<FString> MoreOptions(int32 Row) const;
	int32 MoreRank(int32 Row) const;
	void SetMoreRank(int32 Row, int32 Rank);
	void OpenMore(EDroneUiScreen Screen);
	void MoreAccept();
	void MoreBack();
	/** Réglages, sur la ligne de cet écran. */
	void BackToSettings();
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
	/** Betaflight et Problèmes : DroneUiTuningScreens.cpp. */
	bool IsDeep() const { return Current == EDroneUiScreen::Betaflight || (Current >= EDroneUiScreen::Rates && Current <= EDroneUiScreen::Bench); }
	int32 DeepCount() const;
	TArray<FString> DeepOptions(int32 Row) const;
	int32 DeepRank(int32 Row) const;
	void SetDeepRank(int32 Row, int32 Rank);
	FString DeepLabel(int32 Row) const;
	FString DeepValue(int32 Row) const;
	FString DeepTitle() const;
	FString DeepSubtitle() const;
	void DeepAccept();
	void DeepBack();
	/** Rang, dans un réglage, du nombre que montre une ligne. */
	int32 Place(int32 Row) const;
	/** Valeurs proposées pour ce nombre. */
	TArray<int32> Numbers(int32 Row) const;
	/** Voies proposées pour le mode Angle, 0 pour aucune. */
	TArray<int32> Switches() const;
	/** Réparer, restaurer, revenir à l'origine ou au préréglage d'un monde : à tenir une seconde. */
	bool IsRisky(int32 Row) const;
	TArray<EDroneUiPause> PauseRows() const;
	/** Ligne choisie de la pause. */
	EDroneUiPause PauseRow(int32 Row) const;
	bool IsDraft() const { return Tuner.bHasTuning && !(Wanted == Tuner.Now); }
	void KeepTuner(bool bKeep);
	void SyncTuner();
	/** Établi : DroneUiBenchScreen.cpp. */
	void KeepBench(bool bKeep);
	void SyncBench();
	FString BenchValue(int32 Row) const;
	const TCHAR* FailureKey() const;
	FString BenchSubtitle() const;
	void BenchAccept();
	void BenchBack();
	void TickHold(double Now);
	/** Manche d'une radio ou d'une manette, qui valide aussi ou relâche un geste tenu. */
	void Steer(FDroneUiStick& Stick, const FVector2D& At, double Now, EDroneUiInput From);
	/** Atelier et ses détails : DroneUiWorkshopScreens.cpp. */
	bool IsShop() const { return Current >= EDroneUiScreen::Workshop; }
	int32 ShopCount() const;
	/** Ce que règle une ligne, selon l'onglet. */
	int32 ShopRow(int32 Row) const;
	/** Valeurs proposées, dans l'ordre. */
	TArray<double> SizeValues(EDroneUiSize Size) const;
	FString SizeText(EDroneUiSize Size, double Value) const;
	TArray<FString> ShopOptions(int32 Row) const;
	int32 ShopRank(int32 Row) const;
	void SetShopRank(int32 Row, int32 Rank);
	FString ShopLabel(int32 Row) const;
	FString ShopValue(int32 Row) const;
	FString ShopSubtitle() const;
	FString ShopEffect() const;
	void ShopAccept();
	void ShopBack();
	void KeepShop(bool bKeep);
	void SyncShop();
	/** Une pièce ou la forme n'est plus celle du drone gardé. */
	bool IsShopDraft() const;
	/** Le montage affiché n'est pas encore calculé. */
	bool IsShopLate() const { return bShopAsk || (Shop.bBusy && !Shop.bFlying); }
	/** Montre ce drone tel qu'il est gardé, et demande son calcul. */
	void TakeDrone(int32 Drone);
	/** Drone livré que « D'origine » reprend. */
	int32 ShopModel() const;
	bool IsShopOriginal() const;
	const FDroneUiFinding* ShopRefusal() const;
	/** « 706 → 732 » tant que le montage n'est pas gardé, sinon « 706 ». */
	FString ShopPair(TFunctionRef<FString(const FDroneUiReport&)> Text) const;
	FString ShopSource() const;
	/** « 7 à 13 » : toujours deux nombres différents. */
	FString ShopRange(const FVector2D& Range, double Factor) const;
	FString PartText(int32 Slot, int32 Part) const;
	FString FindingText(const FDroneUiFinding& Finding) const;

	struct FProblem
	{
		/** Textes « probleme.Key » et « probleme.Key.detail ». */
		FString Key;
		/** Écran où agir. */
		EDroneUiScreen Go;
	};
	TArray<FProblem> Problems() const;
	/** Texte que le pilote peut envoyer. */
	FString Summary() const;

	/** Ce geste est pour l'étalonnage, pas pour les menus. */
	bool IsForWizard(EDroneUiInput From) const { return Current == EDroneUiScreen::Wizard && Live.Step != EDroneUiStep::Done && (From == EDroneUiInput::Radio || From == EDroneUiInput::Gamepad); }

	/** « Ton drone » : DroneUiHangarScreen.cpp. */
	FString HangarLabel(int32 Row) const;
	FString HangarValue(int32 Row) const;
	FString HangarSubtitle() const;
	void HangarAccept();
	/** Le drone est choisi d'abord : le monde le suit. */
	void FollowDrone();
	/** Relit l'état des réglages quand le drone montré change. */
	void SyncHangar(bool bAgain);
	/** Monde gardé s'il convient au drone, sinon le premier qui convient. */
	FString WorldFor(const FDroneUiDrone& One) const;

	/** Prêt à voler : appareil étalonné, et Betaflight en ordre. */
	bool IsReady() const { return LastDevice != EDroneUiDevice::None && bLastCalibrated && (LastBetaflight == EDroneUiBetaflight::Ready || LastBetaflight == EDroneUiBetaflight::Installed); }
	/** Relit l'état du jeu. Un premier choix, vide, devient le premier de sa liste ; un choix disparu reste tel quel. */
	void Refresh();
	/** Contenus d'une ligne : mondes sans la Terre, cartes, drones ou météos. */
	TArray<const FDroneUiContent*> Contents(EDroneUiRow Row) const;
	FString& ChosenId(EDroneUiRow Row) { return Row == EDroneUiRow::Map ? Pilot.Choice.Map : Row == EDroneUiRow::Drone ? Pilot.Choice.Drone : Row == EDroneUiRow::World ? Pilot.Choice.World : Pilot.Choice.Weather; }
	const FString& ChosenId(EDroneUiRow Row) const { return const_cast<FDroneUiModel*>(this)->ChosenId(Row); }
	/** Contenu choisi ; nul s'il a disparu. */
	const FDroneUiContent* Find(EDroneUiRow Row) const;
	/** Noms à choisir, avec leurs mentions. */
	TArray<FString> ContentNames(EDroneUiRow Row) const;
	/** Monde choisi ; nul : la Terre, ou un monde disparu. */
	const FDroneUiWorld* OtherWorld() const { return static_cast<const FDroneUiWorld*>(Find(EDroneUiRow::World)); }
	/** Ce qui ne convient pas au monde choisi, avec quoi prendre à la place, ou vide. */
	TOptional<FDroneUiMessage> Unfit() const;
	/** Ambiances possibles avec cette carte et cette météo, jamais vide. */
	TArray<FString> Looks() const;
	FString NameOf(const FDroneUiContent& Content) const;
	/** Problème du contenu choisi, ou vide. */
	TOptional<FDroneUiMessage> Problem(EDroneUiRow Row) const;
	FDroneUiVerdict Judge() const;
	/** Pourquoi l'ordinateur ne peut pas voler ces choix, avec ceux qui conviennent. */
	TOptional<FDroneUiMessage> NoRivals() const;
	/** Même chose pour le duel : sa carte, et un drone que l'ordinateur vole. */
	TOptional<FDroneUiMessage> NoDuel() const;
	/** Contenus disponibles qui conviennent, par leur nom ; vide s'il n'y en a pas. */
	FString Named(EDroneUiRow Row, TFunctionRef<bool(const FString&)> Fits) const;
	/** Cartes où l'ordinateur vole ce drone. */
	FString MapsFor(const FString& Drone) const;
	FDroneUiMessage OtherDrones() const;
	/** Contre l'ordinateur : la pause propose la revanche. */
	bool IsAgainst() const { return Pilot.Choice.Mode == EDroneUiMode::Versus || Pilot.Choice.Mode == EDroneUiMode::Duel; }
	/** Rang de la valeur choisie, ou INDEX_NONE. */
	int32 Rank(int32 Row) const;
	void SetRank(int32 Row, int32 Rank);
	/** Le mode décide des dégâts tant que le pilote ne les a pas choisis. */
	void Follow();
	bool HasGates() const { return Map().Gates.Num() > 0; }
	/** Drone pour lequel la carte est faite, si ce n'est pas celui du pilote. */
	FString OtherDrone() const;
	/** Phrase d'une ligne dont le contenu n'est pas dans la liste. */
	FString Unlisted(EDroneUiRow Row) const;
	void Resume();
	/** Demande le vol choisi, sauf refus. */
	void Launch();
	/** Avant la première course dans la liste des modes. */
	int32 PlainModes() const { return Backend->HasTimeTrial() ? 2 : 1; }
	/** Avant le premier duel : après les neuf courses, s'il y en a. */
	int32 FirstDuel() const { return PlainModes() + (Backend->HasVersus() ? 9 : 0); }
	void SetLanguage(const FString& Language);
	/** Valeurs possibles d'une ligne de l'écran. */
	TArray<FString> Options(int32 Row) const;
	void ChangeValue(int32 Step);
	/** Une liste a pu raccourcir : la ligne choisie existe toujours. */
	void KeepRow();
	void Accept();
	void Back();
	void Open(EDroneUiScreen Screen);
	void OpenExtensions();
	/** `bStays` faux : le pilote quitte la page. */
	void StayOnPage(bool bStays);
	FString Number(double Value, int32 Decimals) const;
	/** Un nombre des rates, comme Betaflight Configurator l'écrit pour le type choisi. */
	FString RateText(int32 Which, int32 Raw) const;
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
	/** Écran de préparation ouvert depuis « Ton drone » : il y revient. */
	bool bFromHangar = false;
	EDroneUiPrepared Prepared = EDroneUiPrepared::Unknown;
	/** Drone et monde dont `Prepared` parle. */
	FString PreparedFor;
	/** Leçons ouvertes : elles répondent à la place des autres menus, vol et pause compris. */
	TSharedPtr<FDroneUiLessonsModel> School;
	EDroneUiLessonScreen SchoolAt = EDroneUiLessonScreen::List;
	uint32 SchoolSeen = 0;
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
	/** Réglages lus, et brouillon du pilote : rien ne part vers Betaflight avant « Appliquer ». */
	bool bTuner = false;
	FDroneUiTuner Tuner;
	FDroneUiTuning Wanted, BeforeWanted;
	int32 Axis = 0, BeforeAxis = 0;
	bool bBench = false;
	FDroneUiBench Plugged;
	/** Atelier lu, et montage affiché : il part dès que l'atelier est libre. */
	bool bShop = false, bShopAsk = false, bShopOpened = false;
	FDroneUiWorkshop Shop;
	FDroneUiDraft Drawn, BeforeDrawn;
	/** Onglet Forme ; sinon, onglet Pièces. */
	bool bShapeTab = false, bBeforeTab = false;
	/** Refus ou avertissement montré dans les détails. */
	int32 ShopFinding = 0;
	/** Demande dont le résultat est à dire ; `bShopCopy` : elle fait une copie d'un modèle. */
	TOptional<EDroneUiWorkshopAction> ShopAsked;
	bool bShopCopy = false;
	/** Quitter avec un brouillon demande un second retour. */
	bool bLeaveDraft = false;
	/** Fin d'un geste tenu ; 0 avant la première image. */
	TOptional<double> HoldEnd;
	bool bHoldStick = false;
	/** Pour « Problèmes ». */
	int32 LastTuneProblem = 0;
	bool bFlightFailed = false;
	/** Ce que montraient les listes : un contenu peut disparaître ou être refusé. */
	TArray<int32> Seen;
	/** Dernier verdict montré : un record finit de se lire sans aucun geste. */
	FString Said;
	/** `Changes` au dernier verdict, et s'il attendait encore les records. */
	uint32 JudgedAt = MAX_uint32;
	bool bReading = false;

	/** Gardée une fois quittée : une installation continue. */
	TSharedPtr<FDroneUiExtensionsScreen> Page;
	FString PageLanguage;
	bool bExtensions = false;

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
