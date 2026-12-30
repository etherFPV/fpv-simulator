// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"
#include "DroneUiControls.h"
#include "DroneUiLesson.h"
#include "DroneUiOptions.h"
#include "DroneUiTuner.h"
#include "DroneUiWorkshop.h"

struct FDroneSimModel;

/** Lignes d'« Avant le vol », dans l'ordre de l'écran. */
enum class EDroneUiRow : uint8 { World, Map, Drone, Weather, Mode, Damage, Look, Go };
constexpr int32 DroneUiChoiceRows = (int32)EDroneUiRow::Go;

/** AtFlight : rien ne dit encore quel appareil est branché, le vol le cherchera ; à défaut, le clavier. */
enum class EDroneUiDevice : uint8 { None, Radio, Gamepad, AtFlight };
/** État vérifié au dernier contrôle. Installed : présent, ses réglages ne sont vus qu'au départ d'un vol. */
enum class EDroneUiBetaflight : uint8 { Ready, Stopped, BadSetting, Installed, Missing };
enum class EDroneUiEntry : uint8 { Fly, Lessons, Workshop, Training, Settings, Quit, Problems, Extensions };
/** Versus : course contre l'ordinateur ; Duel : duel laser contre lui. */
enum class EDroneUiMode : uint8 { TimeTrial, Free, Versus, Duel };
/** Mêmes valeurs que `DS_DAMAGE_*`. */
enum class EDroneUiDamage : uint8 { Off, Simplified, Realistic };
enum class EDroneUiContent : uint8 { Available, Missing, Refused };

/** Choix du pilote. Carte, drone et météo s'y gardent par identifiant : un contenu disparu n'est jamais remplacé par un autre. */
struct FDroneUiChoice
{
	/** Vides tant que rien n'est choisi. */
	FString Map, Drone, Weather;
	EDroneUiMode Mode = EDroneUiMode::TimeTrial;
	/** Course : 1 à 3 adversaires, tous de même niveau (les valeurs `DS_LEVEL_*`). */
	int32 Rivals = 1, Level = 0;
	/** Duel : largeur du tir, la même pour les deux (les valeurs `DS_CONE_*`). */
	int32 Cone = 0;
	EDroneUiDamage Damage = EDroneUiDamage::Off;
	/** Vide : la Terre. */
	FString World;

	bool operator==(const FDroneUiChoice&) const = default;
};

/** Ce que le catalogue dit d'une carte, d'un drone ou d'une météo. */
struct FDroneUiContent
{
	FString Id;
	/** Nom français ; NameEn est vide s'il n'y a pas d'autre nom. */
	FString Name, NameEn;
	FString Version;
	EDroneUiContent State = EDroneUiContent::Available;
	/** Pourquoi il ne sert pas. */
	FString Problem;
	/** Personne n'a vérifié son extension : à dire partout où il se choisit. */
	bool bCommunity = false;

	bool operator==(const FDroneUiContent&) const = default;
};

/** Unités SI, repère de la carte : x vers l'est, y vers le nord, z vers le haut. */
struct FDroneUiMap : FDroneUiContent
{
	/** Nom dans une phrase ; vide : Name. */
	FString Description;
	/** Faux : ni taille, ni portiques, ni tour avant d'avoir lu la carte. Rien n'en est montré. */
	bool bKnown = false;
	/** Parcours contrôlé. Faux aussi quand rien ne le dit. */
	bool bValidated = false;
	FVector2D Size = FVector2D::ZeroVector;
	FVector2D Start = FVector2D::ZeroVector;
	TArray<FVector> Gates;
	/** 0 si le tour n'est pas mesuré. */
	double LapLength = 0;
	/** Tours d'un contre-la-montre. */
	int32 Laps = 3;
	/** Ambiances proposées, « clear », « overcast » ou « evening » ; la première par défaut. Vide : clair seulement. */
	TArray<FString> Looks;
	/** Drone pour lequel elle est faite, proposé quand on la choisit. Vide : aucun. */
	FString Drone;
	/** Bâtiment : base et hauteur, vide s'il n'y en a pas. */
	FBox Building{ ForceInit };

	bool operator==(const FDroneUiMap&) const = default;
};

/** Réglages Betaflight d'un drone : jamais faits, prêts, faits pour d'autres pièces, abîmés, ou faits avec des pièces que rien ne dit. Unknown : drone illisible, ou pas encore lu. */
enum class EDroneUiPrepared : uint8 { Unknown, Never, Ready, Changed, Damaged, ToCheck };

struct FDroneUiDrone : FDroneUiContent
{
	/** 0 : inconnue, donc pas montrée. */
	double Mass = 0;
	int32 Cells = 0;
	/** Hélices comprises, en m. 0 : inconnue. */
	double Width = 0;
	/** Comparé à un vrai vol. */
	bool bCalibrated = false;
	/** Drone de l'atelier dont la dernière vérification a raté : il vole quand même. */
	bool bCheckFailed = false;
	/** Pourquoi il ne part pas de la Terre, ou vide. */
	FString EarthProblem;
};

/** Un autre monde que la Terre. */
struct FDroneUiWorld : FDroneUiContent
{
	/** Seul drone permis. */
	FString Drone;
	/** Ce qui est réaliste, supposé et limité. */
	FString AboutFr, AboutEn;
	/** En m/s². */
	double Gravity = 0;
	/** Une météo plus forte est refusée, rafales comprises, en m/s. */
	double WindMax = 0;
	/** Faux : vol libre seulement. */
	bool bAir = true;
};

struct FDroneUiWeather : FDroneUiContent
{
	/** À 10 m de haut, hors rafale puis avec, en m/s. */
	double Wind = 0, Gust = 0;
	/** En mètres. */
	double Visibility = 20000;
	/** Densité de l'air, en kg/m³. */
	double Density = 1.225;
	/** Une image, sans effet sur le vol. Force en mm/h. */
	enum class EFall : uint8 { None, Rain, Snow } Fall = EFall::None;
	double FallRate = 0;
	/** Elle écrit son soleil ou ses nuages : le ciel n'est plus au choix. */
	bool bOwnSky = false;

	bool IsCalm() const { return Gust <= 0; }
};

/** Phrase à traduire : une clé des fichiers de textes, et ses valeurs. */
struct FDroneUiMessage
{
	FString Key;
	TMap<FString, FString> Values;
};

/** Meilleur tour d'un pilotage. */
struct FDroneUiRecord
{
	/** Coupé au millième, comme pendant le vol. */
	double Seconds = 0;
	bool bAssisted = false;
	bool bGamepad = false;
};

struct FDroneUiVerdict
{
	enum class EKind : uint8 { Ranked, Unranked, Free, Versus, Duel, Refused };
	EKind Kind = EKind::Ranked;
	/** Raison d'un refus, avec le geste qui le règle ; ou d'un vol non classé ; ou précision sur un vol classé. */
	FDroneUiMessage Reason;
	/** Reading : la réponse viendra d'elle-même, à un appel suivant. */
	enum class ERecords : uint8 { Hidden, Reading, Read, Failed };
	ERecords Records = ERecords::Hidden;
	/** Failed : la cause, déjà en français. */
	FString Problem;
	/** Un par pilotage qui a un record sur ces choix. */
	TArray<FDroneUiRecord> Best;
	/** Avec du vent : suivra-t-il les murs et les arbres de la carte ? Reading : comme pour les records. */
	enum class EWalls : uint8 { Hidden, Reading, Open, Felt };
	EWalls Walls = EWalls::Hidden;
	/** Aucun record ici, mais un ancien sur une autre version de la carte. */
	bool bOtherMap = false;
};

/** Suite d'un vol demandé. */
struct FDroneUiFlightEvent
{
	/** PauseAsked : geste du pilote pendant le vol. Avec un message : le vol ne peut plus reprendre, seulement réapparaître ou quitter. */
	enum class EKind : uint8 { Loading, Flying, PauseAsked, Ended };
	EKind Kind = EKind::Loading;
	/** De 0 à 1 ; négatif s'il n'est pas mesuré. */
	double Progress = -1;
	/** Étape du chargement, ou raison d'un arrêt ou d'une pause forcée. */
	FDroneUiMessage Message;
};

struct FDroneUiPrefs;

class IDroneUiExtensions;

/** Tout ce que l'interface demande au jeu. Aucun appel n'attend : une demande longue répond par `Poll`. */
class IDroneUiBackend
{
public:
	virtual ~IDroneUiBackend() = default;

	/** Menus livrés : un menu absent d'ici est absent de l'accueil. */
	virtual TArray<EDroneUiEntry> Entries() const = 0;
	/** Vrai si les données affichées sont inventées : les écrans le disent en permanence. */
	virtual bool IsDemo() const = 0;
	virtual EDroneUiDevice Device() const = 0;
	/** L'appareil a un étalonnage utilisable. */
	virtual bool IsCalibrated() const = 0;
	virtual EDroneUiBetaflight Betaflight() const = 0;
	/** Roulis et tangage de la radio, de -1 à 1, droite et haut positifs. Vide sans radio. */
	virtual TOptional<FVector2D> Stick() const = 0;

	/** Listes qui peuvent être vides, ou changer pendant que les menus sont ouverts. */
	virtual const TArray<FDroneUiMap>& Maps() const = 0;
	virtual const TArray<FDroneUiDrone>& Drones() const = 0;
	/** Dans l'ordre du catalogue. Vide : vol sans vent. */
	virtual const TArray<FDroneUiWeather>& Weathers() const = 0;
	/** Dans l'ordre du catalogue, sans la Terre. */
	virtual const TArray<FDroneUiWorld>& Worlds() const = 0;
	/** Le contre-la-montre existe. */
	virtual bool HasTimeTrial() const = 0;
	/** La course contre l'ordinateur existe, avec le programme des adversaires. */
	virtual bool HasVersus() const = 0;
	/** L'ordinateur a un tracé de cette carte pour ce drone. Demandé à chaque image : ne lit rien sur le disque. */
	virtual bool RivalsFly(const FString& Map, const FString& Drone) const = 0;
	/** Le duel existe, avec le programme de l'adversaire. */
	virtual bool HasDuel() const = 0;
	/** Identifiant de la seule carte du duel. */
	virtual FString DuelMap() const = 0;
	/** Un contenu absent, manquant ou refusé est déjà traité par les menus. */
	virtual FDroneUiVerdict Check(const FDroneUiChoice& Choice) const = 0;

	/** Dans l'ordre du catalogue. Nul pendant la lecture : redemandé à chaque image. */
	virtual const TArray<FDroneUiLesson>* Lessons() = 0;
	/** Sur sa carte, avec son drone et sans dégâts. La suite se lit dans Poll, comme pour StartFlight. */
	virtual void StartLesson(const FDroneUiLesson& Lesson, const FDroneUiPrefs& Prefs) = 0;
	/** Dernier essai fini de cette leçon ; vide pendant un essai. */
	virtual TOptional<FDroneUiTryEnd> LastTry() const = 0;

	/** Vrai : lire les appareils pour l'écran Commandes, à partir de celui du pilote. Faux : les rendre. */
	virtual void KeepControls(bool bKeep, const FString& Device) = 0;
	virtual void ChooseDevice(const FString& Device) = 0;
	/** La suite se lit dans Controls. */
	virtual void Control(EDroneUiControl Action, int32 Value = 0) = 0;
	virtual FDroneUiControls Controls() const = 0;

	/** Vrai : lire les réglages Betaflight de ce drone sur ce monde, vide pour la Terre. Faux : abandonner la demande en cours, et rendre Betaflight aux vols. */
	virtual void KeepTuner(bool bKeep, const FString& Drone, const FString& World) = 0;
	/** La suite d'une demande se lit ici. */
	virtual FDroneUiTuner Tuner() const = 0;
	/** Appliqué en entier, ou refusé en entier. */
	virtual void ApplyTuning(const FDroneUiTuning& Wanted) = 0;
	/** `Value` : numéro de la version à reprendre. */
	virtual void TunerDo(EDroneUiTunerAction Action, int32 Value = 0) = 0;
	/** Vrai : poser ce drone sur l'établi. Faux : débrancher. Jamais avec `KeepTuner` : les deux tiennent le même Betaflight. */
	virtual void KeepBench(bool bKeep, const FString& Drone, const FString& World, const FString& Device) = 0;
	/** À chaque image. */
	virtual FDroneUiBench Bench() = 0;
	/** Cherche de nouveau le logiciel officiel : il a pu être installé entre-temps. */
	virtual bool FindApp() = 0;
	/** Ouvre le logiciel officiel, à côté du jeu. */
	virtual bool OpenApp() = 0;
	/** Ouvre cette adresse dans le navigateur du joueur. */
	virtual bool OpenSite(const FString& Address) = 0;
	/** `From` avec ce type de rates et son préréglage : 0 doux, 1 normal, 2 vif. */
	virtual FDroneUiTuning TuningPreset(int32 Type, int32 Preset, const FDroneUiTuning& From) const = 0;
	/** Vitesse demandée manche à fond, °/s, limite comprise. `Axis` : roulis, tangage, lacet. */
	virtual double FullStick(const FDroneUiTuning& Tuning, int32 Axis) const = 0;
	/** Valeurs permises avec ce type de rates. */
	virtual void TuningBounds(int32 Type, FDroneUiTuning& OutLow, FDroneUiTuning& OutHigh) const = 0;
	/** Lit le disque : à demander quand le drone ou le monde change, jamais à chaque image. */
	virtual EDroneUiPrepared Prepared(const FString& Drone, const FString& World) const { return EDroneUiPrepared::Unknown; }
	/** Vrai : ouvrir l'atelier. Faux : arrêter ce qu'il fait, abandonner le brouillon, et relire la liste des drones. Le vrai jeu ne l'a pas encore. */
	virtual void KeepWorkshop(bool bKeep) {}
	/** La suite d'une demande se lit ici. */
	virtual FDroneUiWorkshop Workshop() { return {}; }
	/** Essai à blanc : devient le brouillon, rien n'est écrit. INDEX_NONE laisse une pièce comme elle est. */
	virtual void TryParts(const FDroneUiDraft& Wanted) {}
	virtual void WorkshopDo(EDroneUiWorkshopAction Action) {}
	/** Dessin du drone gardé, ou du brouillon ; nul s'il n'y en a pas. Le même objet tant que rien ne change. */
	virtual TSharedPtr<const FDroneSimModel> Drawing(bool bKept) { return {}; }
	/** Vers le presse-papiers. */
	virtual void Copy(const FString& Text) = 0;

	/** Fenêtre en ce moment. */
	virtual FDroneUiWindow Window() const = 0;
	/** De la plus petite à la plus grande. */
	virtual TArray<FIntPoint> WindowSizes(bool bFullscreen) const = 0;
	virtual void SetWindow(const FDroneUiWindow& Window) = 0;
	/** Au lancement : la fenêtre gardée par le pilote, si elle peut encore s'afficher. */
	virtual void RestoreWindow(const FDroneUiWindow& Window) = 0;
	/** Qualité, limite d'images et son hors de la fenêtre, tout de suite. La caméra et les volumes sont pris au départ d'un vol. */
	virtual void ApplyOptions(const FDroneUiOptions& Options) = 0;

	/** Choix du pilote, et ce que le vol prend de ses réglages : fantôme et sa couleur, style de l'image, appareil, caméra et volumes. `Look` : ambiance. */
	virtual void StartFlight(const FDroneUiPrefs& Prefs, const FString& Look) = 0;
	/** Annule la demande, ou quitte le vol. */
	virtual void EndFlight() = 0;
	virtual void SetPaused(bool bPaused) = 0;
	virtual void Respawn() = 0;
	/** Pendant un vol libre : le drone est tombé, trop penché pour armer. La pause propose de le retourner. */
	virtual bool CanTurnOver() const { return false; }
	/** Pendant un vol libre : hélice abîmée ou batterie éjectée. La pause propose de réparer sur place. */
	virtual bool CanMend() const { return false; }
	/** Faits à la reprise du vol. */
	virtual void TurnOver() {}
	virtual void Mend() {}
	/** Pendant un vol : ses réglages ne suivent plus le préréglage de son monde. */
	virtual bool AreWorldSettingsKept() const { return false; }
	/** Le vol suivant reprend ce préréglage ; les anciens réglages restent parmi les versions. */
	virtual void ResetWorldSettings() {}
	/** À appeler à chaque image, de la demande à la fin du vol. */
	virtual TOptional<FDroneUiFlightEvent> Poll() = 0;
	virtual void Quit() = 0;

	/** Extensions du joueur ; nul sans elles. */
	virtual TSharedPtr<IDroneUiExtensions> Extensions() { return nullptr; }
};
