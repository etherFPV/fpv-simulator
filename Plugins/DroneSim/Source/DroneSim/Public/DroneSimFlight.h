// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "Containers/ArrayView.h"
#include "CoreMinimal.h"
#include "DroneLessons.h"
#include "DronePilotOptions.h"
#include "DroneSimBench.h"
#include "DroneSimTuner.h"
#include "DroneSimWorkshop.h"

class UGameInstance;

/** Disponible : présent. Une empreinte fausse n'est vue qu'au choix, et le contenu devient alors refusé. */
enum class EDroneContentState : uint8 { Available, Missing, Refused };

/** Ce qu'un monde impose. La Terre n'en est pas un : aucun monde choisi. */
struct FDroneWorld
{
	/** Identifiant complet du seul drone permis. */
	FString Drone;
	/** Nom du ciel, pour `ShowWorld`. */
	FString Sky;
	/** Ce qui est réaliste, supposé et limité. */
	FString AboutFr, AboutEn;
	double Gravity = 0;
	/** En kg/m³ ; 0 : aucun air, donc vol libre seulement. */
	double Density = 0;
	double SoundSpeed = 0;
	/** Une météo plus forte est refusée, rafales comprises, en m/s. */
	double WindMax = 0;
	/** Hauteur du départ au-dessus de celui de la carte, en mètres. */
	double StartHeight = 0;
};

/** Un contenu du catalogue, prêt pour un menu. */
struct FDroneContent
{
	/** Identifiant complet : c'est lui qui se choisit et s'enregistre, jamais le rang dans la liste. */
	FString Id;
	/** « drone », « map », « weather », « world » ou « mode ». */
	FString Kind;
	FString TitleFr, TitleEn;
	/** Version de l'extension. */
	FString Version;
	EDroneContentState State = EDroneContentState::Available;
	/** Explique un contenu manquant ou refusé. */
	FString Problem;
	/** Drone comparé à de vrais vols ; sinon, afficher « non calé ». */
	bool bCalibrated = false;
	/** Carte au parcours contrôlé. Seul le paquet le dit : faux tant qu'il n'a pas été lu. */
	bool bValidated = false;
	/** Météo : vent hors rafale et avec, à 10 m de haut, en m/s ; visibilité en m ; densité de l'air en kg/m³. */
	double Wind = 0, Gust = 0, Visibility = 0, Density = 0;
	/** Météo : 0 temps sec, 1 pluie, 2 neige (les valeurs `DS_PRECIPITATION_*`), et sa force en mm/h. */
	uint32 Precipitation = 0;
	double PrecipitationRate = 0;
	/** Météo : elle écrit son soleil ou ses nuages, donc impose tout le ciel. */
	bool bOwnSky = false;
	/** Carte : ambiances proposées, la première par défaut. Vide : « clair » seulement. */
	TArray<FString> Looks;
	/** Carte : identifiant complet du drone conseillé. Vide : aucun. Il peut manquer au catalogue. */
	FString Drone;
	/** Personne n'a vérifié son extension. */
	bool bCommunity = false;
	/** Drone : pourquoi il ne part pas de la Terre, par exemple s'il est fait pour un autre air, ou vide. */
	FString EarthProblem;
	/** Drone : masse au décollage en kg et éléments de batterie, ou 0. */
	double Mass = 0;
	int32 Cells = 0;
	/** Drone : hélices comprises, en m. 0 : inconnue. */
	double Width = 0;
	/** Drone de l'atelier : la dernière vérification de ce montage a raté. */
	bool bCheckFailed = false;
	/** Monde seulement. */
	FDroneWorld World;
};

/** Identifiants complets ; météo vide : aucun vent ; mode vide : vol libre. */
struct FDroneFlightChoice
{
	FString Drone, Map, Weather, Mode;
	/** 0 désactivés, 1 simplifiés, 2 réalistes (les valeurs `DS_DAMAGE_*`). */
	int32 Damage = 2;
	/** Course contre l'ordinateur : 1 à 3 adversaires ; duel : un seul ; tous de même niveau (les valeurs `DS_LEVEL_*`). */
	int32 Rivals = 0, Level = 0;
	/** Duel : largeur du tir, la même pour les deux (les valeurs `DS_CONE_*`). */
	int32 Cone = 0;
	/** Vide : la Terre. */
	FString World;

	/** Le catalogue distingue les majuscules, pas l'égalité de FString. */
	bool operator==(const FDroneFlightChoice& O) const
	{
		auto Same = [](const FString& A, const FString& B) { return A.Equals(B, ESearchCase::CaseSensitive); };
		return Same(Drone, O.Drone) && Same(Map, O.Map) && Same(Weather, O.Weather) && Same(Mode, O.Mode) && Damage == O.Damage && Rivals == O.Rivals && Level == O.Level && Cone == O.Cone && Same(World, O.World);
	}
};

/** Ce que le pilote voit pendant un vol, sans effet sur le vol ni sur les records. */
struct FDroneFlightView
{
	/** Couleur du fantôme ; vide pour ne pas le montrer. Sans menu : celle du thème de nuit. */
	TOptional<FColor> Ghost = FColor(0xff, 0x4f, 0xb0);
	/** Ambiance : « overcast », « evening », ou vide pour « clair ». Une ambiance inconnue donne « clair ». */
	FString Look;
	/** Style manga ; sinon, réaliste. */
	bool bManga = false;
	/** Langue du joueur, pour tous les textes du vol ; sinon, français. */
	bool bEnglish = false;
};

/** Meilleur tour d'un pilotage. */
struct FDroneRecord
{
	uint64 Ns = 0;
	bool bAssisted = false;
	bool bGamepad = false;
};

/** Ce qu'il faut savoir avant un contre-la-montre, lu sur le disque. */
struct FDroneRecords
{
	/** Un passage seul ne se chronomètre pas. */
	bool bHasCourse = true;
	/** Faux : la fiche du drone ne décrit pas sa solidité, il vole sans dégâts. */
	bool bCanBeDamaged = true;
	/** Le vent choisi suivra les murs et les arbres de la carte. */
	bool bWallWind = false;
	/** Un record des mêmes choix existe, mais sur une autre version de la carte. */
	bool bOtherMap = false;
	/** Carte faite pour un plus petit drone : pas de course avec celui-ci. */
	bool bTooBig = false;
	/** Pourquoi les records n'ont pas pu être lus, ou vide. */
	FString Error;
	/** Quatre au plus : acro ou assisté, radio ou manette. */
	TArray<FDroneRecord> Best;
};

/** Suite d'un vol demandé. */
enum class EDroneFlightStep : uint8 { Idle, Reading, Building, Starting, Flying, Failed };

namespace DroneSim
{
/** Remplace un fichier du pilote d'un coup, et crée son dossier : le jeu tué au milieu laisse l'ancien ou le nouveau, entiers. */
DRONESIM_API bool SaveFile(const FString& File, const FString& Text);
/** Langue de ce qui se dit hors d'un vol ; en vol, c'est celle de FDroneFlightView. */
DRONESIM_API void SetEnglish(bool bEnglish);
}

/** Ce qu'un menu peut demander au simulateur. Thread du jeu seulement ; aucun appel n'attend. */
class DRONESIM_API IDroneSimFlight
{
public:
	virtual ~IDroneSimFlight() = default;
	static IDroneSimFlight* Get(const UGameInstance* Game);

	/** Le jeu attend le choix d'un pilote : aucune option de lancement ne demande un vol direct. */
	virtual bool IsMenu() const = 0;
	/** Liste déjà en mémoire, dans l'ordre de l'extension. */
	virtual TConstArrayView<FDroneContent> GetContents() const = 0;
	/** Pourquoi la liste est vide. */
	virtual FString GetCatalogError() const = 0;
	virtual bool HasBetaflight() const = 0;
	/** Le programme des adversaires est présent. */
	virtual bool HasRivals() const { return false; }
	/** L'ordinateur a un tracé de cette carte pour ce drone. Ne lit rien sur le disque. */
	virtual bool RivalsFly(const FString& Map, const FString& Drone) const { return false; }
	/** Carte du duel, écrite dans son mode ; vide sans duel. Lit un petit fichier : à garder. */
	virtual FString DuelMap() const { return FString(); }
	/** Dossier des réglages du pilote, avec ses étalonnages. */
	virtual FString GetSettingsFolder() const = 0;
	/** Records et extensions du joueur. */
	virtual FString GetPlayerFolder() const = 0;
	/** Ce qu'une installation coupée a laissé et qui ne s'efface pas, ou vide. */
	virtual const FString& GetLeftover() const = 0;
	/** Relit les extensions du joueur. Faux tant qu'un vol ou une lecture se sert du catalogue : à redemander. */
	virtual bool ReopenContents() = 0;

	/** Réglages Betaflight d'un drone sur un monde, vide pour la Terre, dans le dossier que ses vols utilisent. Attend la fermeture du vol précédent. Nul pendant un vol ou en cas d'échec, expliqué dans OutError. */
	virtual TUniquePtr<FDroneSimTuner> OpenTuner(const FString& Drone, const FString& World, FString& OutError) = 0;

	/** Établi de ce drone : mêmes règles que `OpenTuner`, et jamais les deux ensemble. `Device` : appareil du pilote. */
	virtual TUniquePtr<FDroneSimBench> OpenBench(const FString& Drone, const FString& World, const FString& Device, FString& OutError) = 0;

	/** Les réglages Betaflight d'un drone : mêmes valeurs que `DS_PREPARED_*`, ou INDEX_NONE si ce drone ne se lit pas. `World` : vide pour la Terre. Lit le disque. */
	virtual int32 ReadPrepared(const FString& Drone, const FString& World) const = 0;
	/** Atelier du joueur. Nul sans erreur : le précédent, ou un vol, se ferme encore ; à redemander. */
	virtual TUniquePtr<FDroneSimWorkshop> OpenWorkshop(FString& OutError) = 0;
	/** Annule sa demande, puis le ferme et relit la liste hors du thread du jeu. */
	virtual void CloseWorkshop(TUniquePtr<FDroneSimWorkshop> Workshop) = 0;
	/** À chaque image : prend la liste relue, si rien ne se sert de l'ancienne. Rend un nombre qui change avec elle. */
	virtual int32 TakeContents() = 0;

	/** Records à battre pour ces choix, lus sur un autre thread : nul jusqu'à la réponse, à redemander à chaque image. Relus après un vol. */
	virtual const FDroneRecords* ReadRecords(const FDroneFlightChoice& Choice) = 0;
	/** Leçons et progression, lues de même. Une leçon se vole par `Fly` : son identifiant est le mode. */
	virtual const TArray<FDroneLesson>* ReadLessons() = 0;
	/** Dernier essai fini, jusqu'au décollage suivant ; sinon nul. */
	virtual const FDroneLessonEnd* GetLessonEnd() const = 0;
	/** Pour les vols suivants. */
	virtual void SetOptions(const FDronePilotOptions& Options) = 0;
	/** Lit la carte, construit le décor, puis lance le drone. Sans effet pendant un vol. */
	virtual void Fly(const FDroneFlightChoice& Choice, const FDroneFlightView& View) = 0;
	/** Annule la demande ou quitte le vol : plus de drone, plus de décor. */
	virtual void Leave() = 0;
	/** À appeler à chaque image : fait avancer la demande. Après un échec, le vol est déjà arrêté. */
	virtual EDroneFlightStep Advance() = 0;
	/** Le vent autour des murs se calcule encore : Betaflight démarre juste après. */
	virtual bool IsWindPending() const = 0;
	/** Raison du dernier échec, pour le pilote. */
	virtual const FString& GetFailure() const = 0;

	/** Reprendre attend que le pilote ait les manches : gaz de sa radio remis où ils étaient. Le vol montre quoi faire. */
	virtual void SetPaused(bool bPaused) = 0;
	/** Radio ou manette perdue pendant la pause : le vol ne reprend plus, même rebranchée. Il reste à réapparaître ou à quitter. */
	virtual bool IsStickLost() const = 0;
	/** Interrupteur Pause de la radio actionné depuis la dernière question. */
	virtual bool TakePauseAsked() { return false; }
	/** Remet le drone au départ, désarmé jusqu'à ce que l'interrupteur soit baissé puis relevé. */
	virtual void Respawn() = 0;
	/** Vol libre, drone tombé et trop penché pour que Betaflight arme : le pilote peut aller le retourner. */
	virtual bool CanTurnDroneOver() const { return false; }
	/** Vol libre, hélice abîmée ou batterie éjectée : une réparation de terrain sert à quelque chose. */
	virtual bool CanRepairOnSite() const { return false; }
	/** Gestes du pilote, faits dès que le vol a repris : en pause, rien ne bouge. Un refus est dit à l'écran. */
	virtual void TurnDroneOver() {}
	virtual void RepairOnSite() {}
	/** Ce vol garde des réglages qui ne suivent plus le préréglage de son monde. */
	virtual bool AreWorldSettingsKept() const { return false; }
	/** Le vol suivant reprend le préréglage de son monde. Sans effet sur Terre. */
	virtual void ResetWorldSettings() {}
};
