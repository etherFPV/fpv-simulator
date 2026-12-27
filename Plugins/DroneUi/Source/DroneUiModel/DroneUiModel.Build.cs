// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneUiModel : ModuleRules
{
	public DroneUiModel(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "Json" });
	}
}
