// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class Etape0 : ModuleRules
{
	public Etape0(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine" });
	}
}
