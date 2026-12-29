// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneUiTests : ModuleRules
{
	public DroneUiTests(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine", "InputCore", "Slate", "SlateCore", "ImageCore", "DroneUiModel", "DroneUi", "DroneSim", "Projects", "ApplicationCore", "RenderCore", "RHI", "Sockets" });
	}
}
