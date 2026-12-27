// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class Etape0Pont : ModuleRules
{
	public Etape0Pont(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine", "RenderCore" });
	}
}
