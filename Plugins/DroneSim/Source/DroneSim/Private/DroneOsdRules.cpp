// Copyright 2026 etherFPV contributors. Apache-2.0.
#include "DroneOsdRules.h"

#include "DroneSimLibrary.h"

bool DroneSim::OsdShows(EDroneOsdItem Item, const FDroneOsdOptions& Options)
{
	switch (Item)
	{
	case EDroneOsdItem::Imposed:
		return true;
	case EDroneOsdItem::Current:
		return Options.bShown && Options.bCurrent;
	case EDroneOsdItem::Speed:
		return Options.bShown && Options.Speed != 0;
	case EDroneOsdItem::Laps:
		return Options.bShown && Options.bLaps;
	case EDroneOsdItem::Gate:
		return Options.bShown && Options.bGate;
	default:
		return Options.bShown;
	}
}

EDroneAlert DroneSim::WorstAlert(bool bFrozen, uint32 Battery, uint32 Place)
{
	static const EDroneAlert Batteries[] = { EDroneAlert::None, EDroneAlert::Low, EDroneAlert::Land, EDroneAlert::Empty };
	const EDroneAlert Where = Place == DS_PLACE_INSIDE ? EDroneAlert::None : Place == DS_PLACE_OUTSIDE ? EDroneAlert::Outside : EDroneAlert::Edge;
	return bFrozen ? EDroneAlert::Frozen : FMath::Max(Batteries[FMath::Min(Battery, 3u)], Where);
}

FColor DroneSim::OsdColor(const FColor& Color, bool bDistinct)
{
	if (bDistinct)
	{
		for (const auto& [From, To] : { TPair<FColor, FColor>(FColor::Green, FColor(0x56, 0xb4, 0xe9)), { FColor::Orange, FColor(0xe6, 0x9f, 0x00) }, { FColor::Red, FColor(0xd5, 0x5e, 0x00) }, { FColor::Yellow, FColor(0xf0, 0xe4, 0x42) } })
		{
			if (Color == From)
			{
				return To;
			}
		}
	}
	return Color;
}
