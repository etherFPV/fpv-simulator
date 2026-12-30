// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "CoreMinimal.h"

struct FDroneSimModel;
class UTextureRenderTarget2D;

/** Couleurs du dessin, choisies par le thème. */
struct FDroneSimLook
{
	/** Par `DS_ROLE_*` ; les hélices ont la leur. */
	FLinearColor Roles[8] = {}, Chosen = FLinearColor::White;
	/** Débuts des emplacements à montrer en couleur `Chosen`, comme « motor. ». */
	TArray<FString> Slots;

	bool operator==(const FDroneSimLook&) const = default;
};

/**
 * Petite scène à part, avec ses lampes et sa caméra : elle ne voit ni la carte, ni le vol. Peint un drone dans une image
 * à fond transparent, seulement quand on le demande. Exige une carte graphique (`FApp::CanEverRender`).
 */
class DRONESIM_API FDroneSimStage
{
public:
	FDroneSimStage();
	~FDroneSimStage();

	void Show(const TSharedPtr<const FDroneSimModel>& Model);
	void Dress(const FDroneSimLook& Look);
	/** Place prise en tournant, en cm : distance à l'axe vertical et hauteur des points les plus au bord. */
	using FRoom = TArray<FVector2D>;
	/** Ce que voit la caméra : angle en degrés depuis l'avant, vue éclatée et tour des hélices de 0 à 1, place à montrer assemblé puis éclaté. */
	struct FView
	{
		double Yaw = 0, Apart = 0, Turn = 0;
		FRoom Rooms[2] = { { FVector2D(25, 0) }, { FVector2D(25, 0) } };

		bool operator==(const FView&) const = default;
	};
	/** Matières et formes prêtes : avant, Unreal peint une matière provisoire, ou rien. */
	bool IsReady() const;
	/** Peint l'image. `Size` : celle de l'écran ; l'image est deux fois plus grande, pour des bords doux. */
	void Paint(const FView& View, const FIntPoint& Size);
	UTextureRenderTarget2D* Image() const;
	/** Place de ces points, en cm du drone, dans une image de cette taille. */
	static TArray<FVector2D> Project(const FView& View, const TArray<FVector>& Points, const FVector2D& Size);
	/** Agrandit la place pour ce drone, assemblé (0) ou éclaté (1). */
	static void Fit(FRoom& Room, const FDroneSimModel& Model, double Apart);
	/** Ce que le brouillon a bougé ou changé de taille, tel que gardé : cercles d'hélices, axes de bras, boîte de batterie. */
	static TArray<TArray<FVector>> Moved(const FDroneSimModel& Kept, const FDroneSimModel& Draft);

private:
	struct FParts;
	TUniquePtr<FParts> Parts;
};
