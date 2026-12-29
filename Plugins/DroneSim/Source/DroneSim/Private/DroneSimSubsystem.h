// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Async/Future.h"
#include "DroneGeneratedMap.h"
#include "DroneLessonFlight.h"
#include "DroneSimFlight.h"
#include "DroneSimLibrary.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "DroneSimSubsystem.generated.h"

namespace DroneSim
{
constexpr const TCHAR* DefaultDrone = TEXT("etherfpv.base/5inch-6s");
/** Dossier de l'extension livrée avec le jeu. */
FString BaseFolder();
/** Copie la liste d'un catalogue ouvert. */
TArray<FDroneContent> ReadContents(const DsCatalog& Catalog);
/** Phrase d'un événement de jeu que le moteur envoie sans texte ; vide s'il n'y a rien à dire. */
FString GameText(const DsEvent& Event, bool bEnglish);
}

/** Appuis sur un interrupteur de la radio, d'après le compteur de `DsRadioState`. */
struct FDronePresses
{
	/** Vrai à un nouvel appui. Le compteur repart de zéro au branchement : ce n'est pas un appui. */
	bool Update(bool bConnected, uint32 Count)
	{
		const bool bPressed = bConnected && Last && Count > *Last;
		Last = bConnected ? TOptional<uint32>(Count) : TOptional<uint32>();
		return bPressed;
	}

private:
	TOptional<uint32> Last;
};

/** Dernier tour fini, à montrer quelques secondes. */
struct FDroneLap
{
	/** 0 : aucun. */
	uint32 Number = 0;
	/** Temps porté par l'événement. */
	uint64 Ns = 0;
	uint32 Unranked = 0;
	double ShownUntil = 0;
	bool bLogged = false;
};

/** Propriétaire du catalogue et de la session de vol, du lancement de la partie à sa fermeture. */
UCLASS()
class UDroneSimSubsystem : public UGameInstanceSubsystem, public IDroneSimFlight
{
	GENERATED_BODY()

public:
	virtual void Initialize(FSubsystemCollectionBase& Collection) override;
	virtual void Deinitialize() override;

	virtual bool IsMenu() const override { return bMenu && bOurLevel; }
	virtual TConstArrayView<FDroneContent> GetContents() const override { return Contents; }
	virtual FString GetCatalogError() const override;
	virtual bool HasBetaflight() const override;
	virtual bool HasRivals() const override;
	virtual bool RivalsFly(const FString& Map, const FString& Drone) const override;
	virtual FString DuelMap() const override;
	virtual FString GetSettingsFolder() const override;
	virtual int32 ReadPrepared(const FString& Drone, const FString& World) const override;
	virtual FString GetPlayerFolder() const override;
	virtual const FString& GetLeftover() const override { return Leftover; }
	virtual bool ReopenContents() override;
	virtual TUniquePtr<FDroneSimTuner> OpenTuner(const FString& Drone, const FString& World, FString& OutError) override;
	virtual TUniquePtr<FDroneSimBench> OpenBench(const FString& Drone, const FString& World, const FString& Device, FString& OutError) override;
	virtual TUniquePtr<FDroneSimWorkshop> OpenWorkshop(FString& OutError) override;
	virtual void CloseWorkshop(TUniquePtr<FDroneSimWorkshop> Workshop) override;
	virtual int32 TakeContents() override;
	virtual const FDroneRecords* ReadRecords(const FDroneFlightChoice& Choice) override;
	virtual const TArray<FDroneLesson>* ReadLessons() override;
	virtual const FDroneLessonEnd* GetLessonEnd() const override { return Lesson.GetEnd(); }
	virtual void Fly(const FDroneFlightChoice& Choice, const FDroneFlightView& View) override;
	virtual void SetOptions(const FDronePilotOptions& In) override { Options = In; }
	const FDronePilotOptions& GetOptions() const { return Options; }
	virtual void Leave() override;
	virtual EDroneFlightStep Advance() override;
	virtual bool IsWindPending() const override { return bWindPending; }
	virtual const FString& GetFailure() const override { return Failure; }
	virtual void SetPaused(bool bPaused) override;
	virtual bool IsStickLost() const override { return bStickLost; }
	virtual bool TakePauseAsked() override { const bool bAsked = bPauseAsked; bPauseAsked = false; return bAsked; }
	virtual void Respawn() override;
	virtual bool AreWorldSettingsKept() const override { return bWorldSettingsKept; }
	virtual bool CanTurnDroneOver() const override { return bFreeFlight && Wear.overturned != 0; }
	virtual bool CanRepairOnSite() const override { return bFreeFlight && bWorn; }
	/** Demandé depuis la pause : fait à la reprise. */
	virtual void TurnDroneOver() override { bTurnAsked = true; }
	virtual void RepairOnSite() override { bRepairAsked = true; }
	virtual void ResetWorldSettings() override { bNewWorldSettings = true; }

	/** Au début de chaque niveau de vol. */
	void EnterLevel() { bOurLevel = true; }
	/** Vol demandé par un menu, dont le niveau s'ouvre. Faux : le niveau reste vide, derrière les menus. */
	bool HasChoice() const { return Step == EDroneFlightStep::Building; }
	/** Carte lue pour ce vol. À appeler une fois. */
	FDroneReadMap TakeMap()
	{
		const FDroneReadMap Read = Wanted.Read;
		Wanted.Read = {};
		return Read;
	}
	/** Lance le drone choisi dans les menus. */
	void StartChosen();

	/** Nul si le contenu de base est absent ou refusé : GetCatalogError l'explique, et le vol est refusé. */
	const DsCatalog* GetCatalog() const { return Catalog; }
	/** Contenu refusé au moment de servir : la liste le montre ensuite. */
	void MarkRefused(const TCHAR* Kind, const FString& Id, const FString& Why);

	/** Prend le drone, court ou complet, exporte le niveau, le charge, puis lance Betaflight. Un échec se lit dans GetFailure, et un nouvel appel recommence. */
	void StartFlight(const FString& Drone);
	/** Arrête le vol et Betaflight, sans attendre. L'échec reste lisible. */
	void StopFlight();
	/** Une fois par image, avant le reste : événements, propriétaire des manches, état du drone. */
	void Update();

	bool IsFlying() const { return Session && bHasState; }
	const DsSeatState& GetState() const { return State; }
	/** Règles et chronomètre, au même instant que GetState. Nul avant le vol. */
	const DsGameState* GetGame() const { return bHasGame ? &Game : nullptr; }
	bool IsLesson() const { return bHasGame && Game.kind == DS_MODE_LESSON; }
	/** Consigne, conseil et zone de la leçon en vol. */
	const FDroneLessonFlight& GetLesson() const { return Lesson; }
	/** Seulement pour mesurer son coût. */
	void FillTrace(int32 Count, const FVector& Middle) { Lesson.FillTrace(Count, Middle); }
	/** Course contre l'ordinateur, au même instant que GetState. Nul dans un autre mode. */
	const DsRace* GetRace() const { return bHasRace ? &Race : nullptr; }
	/** Duel contre l'ordinateur, au même instant que GetState. Nul dans un autre mode. */
	const DsDuel* GetDuel() const { return bHasDuel ? &Duel : nullptr; }
	/** Cette place vient d'être touchée : montrer le faisceau. */
	bool IsBeaming(uint32 Touched) const;
	/** Dernière nouvelle de la course ou du duel, vide après quelques secondes. */
	FString GetRaceNews() const;
	/** Couleur du fantôme de ce vol ; vide : ne pas le montrer. */
	const TOptional<FColor>& GetGhost() const { return Wanted.View.Ghost; }
	/** Style et ambiance : du menu, ou des options d'essai -DroneAmbiance= et -DroneManga. */
	FDroneFlightView GetFlightView() const;
	/** Ambiance vraiment montrée, à noter avec un record : une météo peut avoir imposé le ciel. */
	void SetShownLook(const TCHAR* Id) { ShownLook = *Id ? Id : TEXT("clear"); }
	FDroneLap& GetLap() { return Lap; }
	/** Retours au départ depuis le début du vol. */
	int32 GetRespawns() const { return Respawns; }
	/** Pourquoi un temps n'est pas classé, d'après `DS_UNRANKED_*`. */
	FString GetUnrankedText(uint32 Bits) const;
	/** Drone choisi, connu dès le lancement du vol ; diamètre nul avant. */
	const DsVehicle& GetVehicle() const { return Vehicle; }
	/** Météo de ce vol : choisie dans les menus, ou option -DroneMeteo. Vide : aucune. */
	FString GetWeatherChoice() const;
	/** Carte générée de ce vol : choisie dans les menus, ou option -DroneCarte. */
	FString GetMapChoice() const;
	/** Monde choisi dans les menus ; nul : la Terre. */
	const FDroneContent* FindOtherWorld() const;
	/** Lit une météo du catalogue, sans vol. Faux si elle est refusée : le vol le dira. */
	bool ReadWeather(const FString& Id, DsWeather& Out) const;
	/** Vent aux points donnés, à l'instant de la pose affichée. Points en cm, repère d'Unreal ; vents ENU, en m/s. Vide sans vol. */
	TArray<FVector> SampleWind(TConstArrayView<FVector> Points) const;
	/** Vent à la place du drone, ENU, en m/s. */
	const FVector& GetWind() const { return Wind; }
	/** Vitesse de l'air sur le drone, en m/s. */
	double GetAirSpeed() const;
	/** Le vent annoncé avant le départ, ou vide sans météo. */
	const FString& GetWeatherText() const { return WeatherText; }
	/** Pluie ou neige annoncée, et qu'elle ne change pas le vol ; vide par temps sec. */
	const FString& GetFallText() const { return FallText; }
	/** Les murs et les arbres de la carte changent ce vent. */
	bool HasWallWind() const { return bWallWind; }
	const DsRadioState& GetRadio() const { return Radio; }
	/** Dernier message pour le pilote, vide après quelques secondes. */
	FString GetMessage() const;
	/** État du drone tant qu'il dure : dégâts, drone retourné, et le geste utile. Vide s'il est intact. */
	const FString& GetDamageText() const { return DamageText; }
	/** Vol impossible ou arrêté. Reste vrai jusqu'au vol suivant, quels que soient les messages. */
	bool HasFailed() const { return !Failure.IsEmpty(); }
	bool IsPaused() const { return State.phase == DS_PHASE_PAUSED; }
	/** Reprise demandée : le vol reste arrêté jusqu'à ce que le pilote ait repris les manches. */
	bool IsResuming() const { return bResuming; }
	/** Geste attendu du pilote pour avoir les manches, ou vide. */
	FString GetStickHint() const;

	/** Voies du clavier ; sans effet si une radio est branchée. */
	void SetKeyboard(const uint16 (&Channels)[16]);
	void ResetDrone();
	void TogglePause();
	void LogStats() const;

	/** Portiques passés et chocs depuis le lancement. */
	int32 GetGates() const { return Gates; }
	/** Portiques traversés, dans un sens ou dans l'autre. */
	int32 GetCrossings() const { return Crossings; }
	int32 GetImpacts() const { return Impacts; }

	/** Ce qui n'est pas contrôlé ou calé dans ce vol, ou vide. Toujours visible. */
	FString GetNotice() const;
	/** Altitude du premier portique, en mètres : hauteur du vol d'essai. */
	/** Hauteur au-dessus du départ, comme un vrai OSD. Le sol d'une carte n'est pas à zéro. */
	double GetHeight() const { return State.position_m[2] - StartHeight; }
	double GetFirstGateHeight() const { return FirstGateHeight; }

private:
	/** L'essai donne sa propre météo au vol. */
	friend class FDroneSimWeatherTest;
	friend class FDroneSimStopTest;
	/** Décor du niveau fait à la main, ou de la carte générée s'il y en a une. */
	bool LoadLevel();
	void Launch();
	/** Lance Betaflight, une fois le vent prêt : `start` l'attendrait en figeant l'image. */
	void Start();
	/** Vrai aussi sans météo. */
	bool LoadWeather();
	/** Lit la météo du vol. Vrai aussi sans météo, ou si son vent se calcule encore. */
	bool ReadWind();
	bool LoadMode();
	/** Toujours vrai : un vol part même sans records. */
	bool OpenProfile();
	/** Dans DroneVersus.cpp. `Folder` : début du dossier de travail de chaque adversaire. */
	bool AddRivals(const FString& Folder);
	void HandleRace(const DsEvent& Event, const FString& Text);
	/** Dans DroneDuel.cpp. */
	void HandleDuel(const DsEvent& Event, const FString& Text);
	void HandleGame(const DsEvent& Event);
	void HandleEvent(const DsEvent& Event);
	/** En cas d'erreur, montre l'explication dix secondes ; le vol continue. `Key` : ce qui est refusé, si le code n'en dit pas plus. */
	bool Check(int32 Code, const TCHAR* Key = TEXT("refus.action"));
	/** En cas d'erreur, le vol échoue. */
	bool Require(int32 Code, const TCHAR* Key = TEXT("refus.vol"), const FString& Id = FString());
	/** Texte de `Key` dans la langue du vol. */
	FString Said(const TCHAR* Key, const TMap<FString, FString>& Values = {}) const;
	FString TitleOf(const FDroneContent& Content) const;
	/** Le dernier refus dans la langue du vol. Le détail du simulateur va au journal. */
	FString Refusal(int32 Code, const TCHAR* Key, const FString& Id = FString()) const;
	/** Garde la première raison. Toujours faux. */
	bool Fail(const FString& Why);
	FString LastError() const;
	/** Attend la fin des vols précédents : les ports de Betaflight sont fixes. */
	void WaitClosed();
	/** Recharge le niveau, vide ou avec le vol choisi. */
	void OpenLevel();
	/** Remplace le catalogue et sa liste. Personne ne doit se servir de l'ancien. */
	void UseLibrary(FDroneLibrary&& New);
	/** Une lecture, ou un vol qui se ferme, se sert encore du catalogue. */
	bool IsCatalogRead() const;
	/** Une réponse lue dans l'ancien catalogue ne vaut plus rien. */
	void ForgetReadings();
	/** Lit la carte du vol demandé, dès que le catalogue est prêt. */
	void ReadMap();
	void Say(const FString& Text, double Seconds);

	DsCatalog* Catalog = nullptr;
	/** La base du jeu est refusée. */
	bool bBadCatalog = false;
	FString Leftover;
	TArray<FDroneContent> Contents;
	/** Change avec la liste. */
	int32 ContentsNumber = 0;
	/** Relu après l'atelier. À n'ouvrir que quand `Closing` est fini : son thread le remplit. */
	TSharedPtr<FDroneLibrary> Fresh;
	DsSession* Session = nullptr;
	DsSeatState State = {};
	DsVehicle Vehicle = {};
	/** Identifiant du drone, sans « etherfpv.base/ » : nomme son dossier Betaflight. */
	FString Model;
	DsRadioState Radio = {};
	bool bHasState = false;
	DsGameState Game = {};
	bool bHasGame = false;
	FDroneLessonFlight Lesson;
	DsRace Race = {};
	bool bHasRace = false;
	DsDuel Duel = {};
	bool bHasDuel = false;
	/** Fin du faisceau montré, par place touchée. */
	double BeamEnd[2] = {};
	FString RaceNews;
	double RaceNewsEnd = 0;
	FDroneLap Lap;
	int32 Respawns = 0;
	int32 Gates = 0;
	int32 Crossings = 0;
	int32 Impacts = 0;
	uint32 Source = DS_INPUT_NONE;
	double NextOwnerRequest = 0;
	FDronePresses PausePresses, RespawnPresses;
	bool bPauseAsked = false;
	FString MapNotice;
	/** Betaflight n'a pas pu être isolé du réseau local pendant ce vol. */
	bool bPortsOpen = false;
	FString WeatherText, FallText;
	FString ShownLook = TEXT("clear");
	bool bWindPending = false;
	bool bWallWind = false;
	/** Le vent est turbulent : cette turbulence n'est pas calée. */
	bool bTurbulent = false;
	FVector Wind = FVector::ZeroVector;
	bool bCalibrated = false;
	bool bResuming = false;
	bool bStickLost = false;
	bool bWorldSettingsKept = false;
	/** Demandé pour le vol suivant. */
	bool bNewWorldSettings = false;
	/** Fin du décompte de reprise ; 0 : pas commencé. */
	double ResumeAt = 0;
	double FirstGateHeight = 1.5, StartHeight = 0;
	FString Message;
	double MessageEnd = 0;
	FString DamageText;
	DsDamage Wear = {};
	/** Ni course, ni leçon, ni duel : les gestes de reprise y sont permis. */
	bool bFreeFlight = false;
	/** Hélice abîmée ou batterie éjectée. */
	bool bWorn = false;
	bool bTurnAsked = false, bRepairAsked = false;
	FString Failure;

	FDronePilotOptions Options;
	/** Une option de lancement qui vole directement passe devant les menus. */
	bool bMenu = false;
	bool bOurLevel = false;
	EDroneFlightStep Step = EDroneFlightStep::Idle;
	struct FWanted
	{
		FDroneFlightChoice Choice;
		FDroneFlightView View;
		FDroneReadMap Read;
	} Wanted;
	TFuture<FDroneReadMap> Reading;
	/** Une seule lecture à la fois. `RecordsFor` : ses choix, vide quand la réponse ne vaut plus rien. */
	TFuture<FDroneRecords> ReadingRecords;
	TOptional<FDroneFlightChoice> RecordsFor;
	FDroneRecords Records;
	/** Lit le catalogue : libéré avant lui. */
	TUniquePtr<FDroneLessonReader> LessonReader = MakeUnique<FDroneLessonReader>();
	/** Vols et cartes qui se ferment, hors du thread du jeu. */
	TSharedFuture<void> Closing;
	/** Réglages Betaflight ou établi qui s'ouvrent : ces fils lisent le catalogue. */
	TSharedFuture<DsTuner*> Tuning;
	TSharedFuture<DsSession*> Benching;
	/** Prépare le catalogue pour l'un des deux ; faux si un vol ou un catalogue absent l'interdit. */
	bool ReadyToTune(FString& OutError);
	/** Leur fin s'ajoute à `Closing`. */
	TFunction<void(const TSharedFuture<void>&)> AfterTuning();
	/** Plus longue attente entre deux images pendant le chargement. */
	double LastAdvance = 0;
	double LongestFreeze = 0;
};
