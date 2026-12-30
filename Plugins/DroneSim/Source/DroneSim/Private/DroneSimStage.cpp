// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneSimStage.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Components/StaticMeshComponent.h"
#include "DroneSimMesh.h"
#include "DroneSimWorkshop.h"
#include "Engine/StaticMesh.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Materials/Material.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Math/ConvexHull2d.h"
#include "PreviewScene.h"
#include "UObject/StrongObjectPtr.h"

static_assert(DS_ROLE_LENS + 1 == UE_ARRAY_COUNT(FDroneSimLook::Roles));

namespace
{
constexpr double StageFov = 24, StageHeight = 27;
/** Bord laissé libre autour du drone. */
constexpr double StageMargin = 1.06;

/** Caméra vers le drone. */
FRotator StageAim(double Yaw)
{
	return FRotator(-StageHeight, Yaw + 180, 0);
}

/** Hauteur regardée, puis recul : au plus près, sans que rien ne sorte de l'image, quel que soit l'angle. */
FVector2D StageFrame(const FDroneSimStage::FRoom& Room, const FVector2D& Size)
{
	const double Across = FMath::Tan(FMath::DegreesToRadians(StageFov / 2)) / StageMargin, Up = Across * Size.Y / Size.X;
	double Sin, Cos;
	FMath::SinCos(&Sin, &Cos, FMath::DegreesToRadians(StageHeight));
	// Recul pour les bords de côté, puis pour le haut et le bas : chaque point décrit un cercle.
	auto Back = [&](double Middle)
	{
		FVector2D Out(1, 1);
		for (const FVector2D& Ring : Room)
		{
			const double Z = Ring.Y - Middle;
			Out.X = FMath::Max(Out.X, Ring.X * FMath::Sqrt(1 / FMath::Square(Across) + Cos * Cos) + Z * Sin);
			for (const double Side : { -Ring.X, Ring.X })
			{
				Out.Y = FMath::Max(Out.Y, FMath::Abs(Side * Sin + Z * Cos) / Up - Side * Cos + Z * Sin);
			}
		}
		return Out;
	};
	double Low = TNumericLimits<double>::Max(), High = -Low;
	for (const FVector2D& Ring : Room)
	{
		Low = FMath::Min(Low, Ring.Y);
		High = FMath::Max(High, Ring.Y);
	}
	// Au milieu de la hauteur, même quand la largeur décide du recul.
	double Middle = Low;
	for (int32 i = 1; i <= 16; ++i)
	{
		const double Other = FMath::Lerp(Low, High, i / 16.0);
		Middle = Back(Other).Y < Back(Middle).Y ? Other : Middle;
	}
	return FVector2D(Middle, Back(Middle).GetMax());
}

FTransform StageCamera(const FDroneSimStage::FView& View, const FVector2D& Size)
{
	const FVector2D Frame = FMath::Lerp(StageFrame(View.Rooms[0], Size), StageFrame(View.Rooms[1], Size), View.Apart);
	const FQuat Aim = StageAim(View.Yaw).Quaternion();
	return FTransform(Aim, FVector(0, 0, Frame.X) - Frame.Y * Aim.GetForwardVector());
}
}

namespace
{
TArray<const FDroneSimPiece*> Of(const FDroneSimModel& Model, const TCHAR* Start)
{
	TArray<const FDroneSimPiece*> Out;
	for (const FDroneSimPiece& One : Model.Pieces)
	{
		if (One.Slot.StartsWith(Start, ESearchCase::CaseSensitive))
		{
			Out.Add(&One);
		}
	}
	return Out;
}

FBox BoxOf(const FDroneSimPiece& Piece)
{
	FBox Out(ForceInit);
	for (int32 i = 0; i < Piece.Num(); ++i)
	{
		Out += Piece.At(i);
	}
	return Out;
}

/** Cercle d'hélice, axe de bras ou boîte de batterie. */
TArray<TArray<FVector>> OutlineOf(const FDroneSimPiece& Piece)
{
	TArray<TArray<FVector>> Out;
	if (Piece.Slot.StartsWith(TEXT("prop.")))
	{
		double Radius = 0;
		for (int32 i = 0; i < Piece.Num(); ++i)
		{
			Radius = FMath::Max(Radius, (Piece.At(i) - Piece.Center).Size());
		}
		FVector Side, Other;
		Piece.Axis.FindBestAxisVectors(Side, Other);
		TArray<FVector>& Ring = Out.AddDefaulted_GetRef();
		for (int32 i = 0; i <= 48; ++i)
		{
			const double A = 2 * UE_PI * i / 48;
			Ring.Add(Piece.Center + Radius * (FMath::Cos(A) * Side + FMath::Sin(A) * Other));
		}
		return Out;
	}
	const FBox Box = BoxOf(Piece);
	if (Piece.Slot.StartsWith(TEXT("arm.")))
	{
		// De l'angle le plus proche du corps au plus lointain.
		const FVector Middle = Box.GetCenter();
		const double X = FMath::Sign(Middle.X) * Box.GetExtent().X, Y = FMath::Sign(Middle.Y) * Box.GetExtent().Y;
		Out.Add({ Middle - FVector(X, Y, 0), Middle + FVector(X, Y, 0) });
		return Out;
	}
	const FVector A = Box.Min, B = Box.Max;
	Out.Add({ A, FVector(B.X, A.Y, A.Z), FVector(B.X, B.Y, A.Z), FVector(A.X, B.Y, A.Z), A, FVector(A.X, A.Y, B.Z), FVector(B.X, A.Y, B.Z), B, FVector(A.X, B.Y, B.Z), FVector(A.X, A.Y, B.Z) });
	Out.Add({ FVector(B.X, A.Y, A.Z), FVector(B.X, A.Y, B.Z) });
	Out.Add({ FVector(B.X, B.Y, A.Z), B });
	Out.Add({ FVector(A.X, B.Y, A.Z), FVector(A.X, B.Y, B.Z) });
	return Out;
}

/** Vrai si c'est la même forme, au plus déplacée. Tolérance d'un micromètre. */
bool SameShape(const FDroneSimPiece& A, const FDroneSimPiece& B)
{
	if (A.Vertices.Num() != B.Vertices.Num() || A.Roles != B.Roles || A.Triangles != B.Triangles)
	{
		return false;
	}
	for (int32 i = 3; i < A.Vertices.Num(); ++i)
	{
		if (FMath::Abs((A.Vertices[i] - A.Vertices[i % 3]) - (B.Vertices[i] - B.Vertices[i % 3])) > 1e-6f)
		{
			return false;
		}
	}
	return A.Num() > 0;
}
}

struct FDroneSimStage::FParts
{
	FPreviewScene Scene{ FPreviewScene::ConstructionValues().SetCreateDefaultLighting(false).SetEditor(false).SetTransactional(false).SetCreatePhysicsScene(false) };
	TStrongObjectPtr<UTextureRenderTarget2D> Image;
	USceneCaptureComponent2D* Camera = nullptr;
	struct FLamp
	{
		UDirectionalLightComponent* Light;
		FRotator Turn;
	};
	TArray<FLamp> Lamps;
	/** Une par rôle, puis celle de l'élément choisi. */
	TArray<TStrongObjectPtr<UMaterialInstanceDynamic>> Paints;
	TSharedPtr<const FDroneSimModel> Model;
	/** Un par morceau de `Model`. */
	TArray<UStaticMeshComponent*> Shapes;
	/** Déplacement de chaque forme depuis sa création : une longueur de bras fait glisser moteurs et hélices sans les refaire. */
	TArray<FVector> Slides;
	TOptional<FDroneSimLook> Look;

	template <class T> T* Make()
	{
		return NewObject<T>(GetTransientPackage(), NAME_None, RF_Transient);
	}

	void Wear()
	{
		for (int32 i = 0; Look && i < Shapes.Num(); ++i)
		{
			const bool bChosen = Look->Slots.ContainsByPredicate([&](const FString& Start) { return Model->Pieces[i].Slot.StartsWith(Start, ESearchCase::CaseSensitive); });
			for (int32 Role = 0; Role < UE_ARRAY_COUNT(Look->Roles); ++Role)
			{
				if (const int32 At = Shapes[i]->GetMaterialIndex(DroneSim::SlotOf(Role)); At != INDEX_NONE)
				{
					Shapes[i]->SetMaterial(At, Paints[bChosen ? Paints.Num() - 1 : Role].Get());
				}
			}
		}
	}
};

FDroneSimStage::FDroneSimStage() : Parts(MakeUnique<FParts>())
{
	Parts->Image.Reset(Parts->Make<UTextureRenderTarget2D>());
	USceneCaptureComponent2D* Camera = Parts->Camera = Parts->Make<USceneCaptureComponent2D>();
	Camera->TextureTarget = Parts->Image.Get();
	// Lumière seule, sans exposition automatique ; le fond reste transparent.
	Camera->CaptureSource = SCS_SceneColorHDR;
	Camera->bCaptureEveryFrame = Camera->bCaptureOnMovement = false;
	Camera->FOVAngle = StageFov;
	Camera->ShowFlags.SetLumenGlobalIllumination(false);
	Camera->ShowFlags.SetLumenReflections(false);
	Camera->ShowFlags.SetFog(false);
	Camera->ShowFlags.SetAtmosphere(false);
	Camera->ShowFlags.SetMotionBlur(false);
	Camera->ShowFlags.SetAntiAliasing(false);
	Parts->Scene.AddComponent(Camera, FTransform::Identity);
	// Lampe principale à gauche de la caméra, deux plus faibles pour les faces à l'ombre.
	for (const auto& [Turn, Force, bShadow] : { TTuple<FRotator, float, bool>(FRotator(-24, 38, 0), 0.72f, true), { FRotator(20, -55, 0), 0.30f, false }, { FRotator(-50, 170, 0), 0.30f, false } })
	{
		UDirectionalLightComponent* Light = Parts->Make<UDirectionalLightComponent>();
		Light->Mobility = EComponentMobility::Movable;
		// Une face blanche de face rend `Force`.
		Light->Intensity = UE_PI * Force;
		Light->CastShadows = bShadow;
		Light->DynamicShadowDistanceMovableLight = 400;
		Parts->Scene.AddComponent(Light, FTransform::Identity);
		Parts->Lamps.Add({ Light, Turn });
	}
	UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));
	for (int32 i = 0; i <= UE_ARRAY_COUNT(FDroneSimLook::Roles); ++i)
	{
		Parts->Paints.Emplace(UMaterialInstanceDynamic::Create(Base, GetTransientPackage()));
	}
}

FDroneSimStage::~FDroneSimStage() = default;

void FDroneSimStage::Show(const TSharedPtr<const FDroneSimModel>& Model)
{
	if (Model == Parts->Model)
	{
		return;
	}
	const TSharedPtr<const FDroneSimModel> Before = Parts->Model;
	TArray<UStaticMeshComponent*> Old = MoveTemp(Parts->Shapes);
	Parts->Model = Model;
	const TArray<FVector> Slid = MoveTemp(Parts->Slides);
	Parts->Shapes.Reset();
	Parts->Slides.Reset();
	for (int32 i = 0; Model && i < Model->Pieces.Num(); ++i)
	{
		const FDroneSimPiece& Piece = Model->Pieces[i];
		UStaticMeshComponent* Shape = nullptr;
		FVector Slide = FVector::ZeroVector;
		if (Old.IsValidIndex(i) && SameShape(Before->Pieces[i], Piece))
		{
			Shape = Old[i];
			Slide = Slid[i] + Piece.At(0) - Before->Pieces[i].At(0);
			Old[i] = nullptr;
		}
		else
		{
			Shape = Parts->Make<UStaticMeshComponent>();
			Shape->Mobility = EComponentMobility::Movable;
			Shape->SetStaticMesh(DroneSim::AssetOf(Piece));
			Parts->Scene.AddComponent(Shape, FTransform::Identity);
		}
		Parts->Shapes.Add(Shape);
		Parts->Slides.Add(Slide);
	}
	for (UStaticMeshComponent* One : Old)
	{
		if (One)
		{
			Parts->Scene.RemoveComponent(One);
		}
	}
	Parts->Wear();
}

void FDroneSimStage::Dress(const FDroneSimLook& Look)
{
	if (Parts->Look == Look)
	{
		return;
	}
	Parts->Look = Look;
	for (int32 i = 0; i < Parts->Paints.Num(); ++i)
	{
		Parts->Paints[i]->SetVectorParameterValue(TEXT("Color"), i < UE_ARRAY_COUNT(Look.Roles) ? Look.Roles[i] : Look.Chosen);
	}
	Parts->Wear();
}

bool FDroneSimStage::IsReady() const
{
	if (Parts->Paints.IsEmpty() || !Parts->Paints[0].IsValid())
	{
		return false;
	}
	const UMaterial* Base = Parts->Paints[0]->GetMaterial();
	// `IsComplete` reste faux même une fois l'image juste : seul le temps de compilation compte.
	if (!Base || Base->IsCompiling())
	{
		return false;
	}
	for (const UStaticMeshComponent* One : Parts->Shapes)
	{
		if (One->IsPSOPrecaching() || One->GetStaticMesh()->IsCompiling())
		{
			return false;
		}
	}
	return true;
}

void FDroneSimStage::Paint(const FView& View, const FIntPoint& Size)
{
	const FIntPoint Wanted(FMath::Clamp(2 * Size.X, 16, 4096), FMath::Clamp(2 * Size.Y, 16, 4096));
	UTextureRenderTarget2D& Image = *Parts->Image;
	if (Image.SizeX != Wanted.X || Image.SizeY != Wanted.Y)
	{
		Image.InitCustomFormat(Wanted.X, Wanted.Y, PF_FloatRGBA, true);
		Image.UpdateResourceImmediate(true);
	}
	for (int32 i = 0; i < Parts->Shapes.Num(); ++i)
	{
		const FDroneSimPiece& Piece = Parts->Model->Pieces[i];
		const FQuat Turn(Piece.Axis, 2 * UE_PI * View.Turn * Piece.Spin);
		Parts->Shapes[i]->SetWorldTransform(FTransform(Turn, Piece.Center + Turn.RotateVector(Parts->Slides[i] - Piece.Center) + View.Apart * Piece.Apart));
	}
	const FTransform Camera = StageCamera(View, FVector2D(Size));
	Parts->Camera->SetWorldTransform(Camera);
	for (const FParts::FLamp& Lamp : Parts->Lamps)
	{
		// Les lampes suivent la caméra : le drone tourne devant elles.
		Lamp.Light->SetWorldRotation(Camera.GetRotation() * Lamp.Turn.Quaternion());
	}
	Parts->Camera->CaptureScene();
}

UTextureRenderTarget2D* FDroneSimStage::Image() const
{
	return Parts->Image.Get();
}

TArray<FVector2D> FDroneSimStage::Project(const FView& View, const TArray<FVector>& Points, const FVector2D& Size)
{
	// Repère de la caméra : x devant, y à droite, z en haut.
	const FTransform Camera = StageCamera(View, Size);
	const double Scale = Size.X / 2 / FMath::Tan(FMath::DegreesToRadians(StageFov / 2));
	TArray<FVector2D> Out;
	for (const FVector& Point : Points)
	{
		const FVector P = Camera.InverseTransformPosition(Point);
		Out.Add(Size / 2 + Scale / P.X * FVector2D(P.Y, -P.Z));
	}
	return Out;
}

void FDroneSimStage::Fit(FRoom& Room, const FDroneSimModel& Model, double Apart)
{
	FRoom All = MoveTemp(Room);
	for (const FDroneSimPiece& Piece : Model.Pieces)
	{
		// Une hélice tourne : tout son disque compte.
		const double Turning = Piece.Spin != 0 ? (Piece.Center + Apart * Piece.Apart).Size2D() : 0;
		for (int32 i = 0; i < Piece.Num(); ++i)
		{
			const FVector Point = Piece.At(i) + Apart * Piece.Apart;
			All.Emplace(Piece.Spin != 0 ? Turning + (Piece.At(i) - Piece.Center).Size2D() : Point.Size2D(), Point.Z);
		}
	}
	// Seul le contour compte.
	TArray<int32> Edge;
	ConvexHull2D::ComputeConvexHull(All, Edge);
	Room.Reset();
	for (const int32 i : Edge)
	{
		Room.Add(All[i]);
	}
}

TArray<TArray<FVector>> FDroneSimStage::Moved(const FDroneSimModel& Kept, const FDroneSimModel& Draft)
{
	TArray<TArray<FVector>> Out;
	for (const TCHAR* Start : { TEXT("prop."), TEXT("arm."), TEXT("battery") })
	{
		const TArray<const FDroneSimPiece*> Was = Of(Kept, Start), Is = Of(Draft, Start);
		for (int32 i = 0; i < Was.Num(); ++i)
		{
			const TArray<TArray<FVector>> Lines = OutlineOf(*Was[i]);
			const TArray<TArray<FVector>> Now = Is.IsValidIndex(i) ? OutlineOf(*Is[i]) : TArray<TArray<FVector>>();
			// Un demi-millimètre ne se voit pas.
			if (Now.IsEmpty() || !Lines[0][0].Equals(Now[0][0], 0.05) || !Lines[0].Last().Equals(Now[0].Last(), 0.05))
			{
				Out.Append(Lines);
			}
		}
	}
	return Out;
}
