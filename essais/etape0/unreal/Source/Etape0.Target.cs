// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class Etape0Target : TargetRules
{
	public Etape0Target(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.V8;
		IncludeOrderVersion = EngineIncludeOrderVersion.Unreal5_9;
		ExtraModuleNames.Add("Etape0");
	}
}
