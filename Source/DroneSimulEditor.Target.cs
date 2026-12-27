// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneSimulEditorTarget : TargetRules
{
	public DroneSimulEditorTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Editor;
		DefaultBuildSettings = BuildSettingsVersion.V8;
		IncludeOrderVersion = EngineIncludeOrderVersion.Unreal5_9;
		ExtraModuleNames.Add("DroneSimul");
	}
}
