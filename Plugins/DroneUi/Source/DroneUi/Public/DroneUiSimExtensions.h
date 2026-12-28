// Copyright 2026 etherFPV contributors. Apache-2.0.
#pragma once

#include "DroneSimExtensions.h"
#include "DroneUiExtensions.h"

/** Relie l'écran « Extensions » au simulateur. */
class DRONEUI_API FDroneUiSimExtensions : public IDroneUiExtensions
{
public:
	/** Folder : données du joueur. InCanChange : faux pendant un vol ou une pause. InOnChange : rouvrir le catalogue du jeu. */
	FDroneUiSimExtensions(const FString& Folder, TFunction<bool()> InCanChange, TFunction<void()> InOnChange) : Sim(Folder), MayChange(MoveTemp(InCanChange)), OnChange(MoveTemp(InOnChange)) {}

	virtual FString Folder() const override { return Sim.DropFolder(); }
	virtual const TArray<FDroneUiExtension>& Offers() const override { return Found; }
	virtual const TArray<FDroneUiExtension>& Installed() const override { return Present; }
	virtual bool CanChange() const override { return MayChange(); }
	virtual void Read() override;
	virtual void Install(const FDroneUiExtension& Offer, bool bOlderConfirmed) override;
	virtual void Remove(const FString& Id) override;
	virtual void Restore(const FString& Id) override;
	virtual TOptional<FString> Poll() override;

private:
	FDroneExtensions Sim;
	TFunction<bool()> MayChange;
	TFunction<void()> OnChange;
	TArray<FDroneUiExtension> Found, Present;
	/** La demande en cours change ce qui est installé. */
	bool bChanges = false;
};
