// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneSimulTarget : TargetRules
{
	public DroneSimulTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.V8;
		IncludeOrderVersion = EngineIncludeOrderVersion.Unreal5_9;
		ExtraModuleNames.Add("DroneSimul");
		// Actifs par défaut dans le moteur : outils de l'éditeur, réservés à lui.
		DisablePlugins.AddRange(new[] { "ModelContextProtocol", "AllToolsets", "AndroidFileServer" });
	}
}
