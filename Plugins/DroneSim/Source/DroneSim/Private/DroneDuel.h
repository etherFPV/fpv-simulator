// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimLibrary.h"

/** Ce que montre le viseur. Un seul état à la fois, chacun avec sa forme. */
enum class EDroneAim : uint8 {
	/** Aucun duel en cours, ou drone protégé : viseur en pointillés. */
	Off,
	/** Prêt, rien dans le viseur : cercle seul. */
	Ready,
	/** La cible est tenue : l'arc se remplit. Il redescend si elle sort, sans autre signe. */
	Filling,
	/** Après une touche : barre qui se vide, cercle en pointillés. */
	Reloading
};

namespace DroneSim
{
/** Durée du faisceau et des quatre traits, seulement après une touche annoncée par le simulateur [supposé]. */
constexpr double BeamSeconds = 0.4;
EDroneAim AimOf(const DsDuel& Duel);
/** « Toi 2 - 1 Ordinateur, moyen ». */
FString DuelScore(const DsDuel& Duel, bool bEnglish);
/** Temps de jeu restant, arrondi vers le haut : « 0:00 » seulement à la fin. */
FString DuelClock(uint64 Nanoseconds);
/** Nouvelle courte ; le journal garde le texte entier du simulateur. */
FString DuelNews(const DsEvent& Event, bool bEnglish);
/** Titre de fin, ou vide pendant le duel. */
FString DuelResult(uint32 Result, bool bEnglish);
/** Ce que le joueur doit faire ou attendre pour revenir en jeu, ou vide. */
FString DuelReturn(const DsDuel& Duel, bool bEnglish);
/** Hauteur, en part d'écran, où une étiquette centrée en `At` ne touche aucune place prise. `Bands`, de haut en bas : haut, bas, demi-largeur autour du milieu. */
double ClearLabel(const FVector2D& At, TConstArrayView<FVector> Bands);
/** Bout d'une flèche au bord d'un cercle, vers l'angle donné par le simulateur : 0 en haut, positif à droite. */
FVector2D OnCircle(const FVector2D& Center, double Radius, double Bearing);
}
