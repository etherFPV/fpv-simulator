// Copyright 2026 etherFPV contributors. Apache-2.0.
using System.IO;
using UnrealBuildTool;

public class DroneSim : ModuleRules
{
	public DroneSim(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine", "InputCore", "AudioMixer", "RHI", "RenderCore", "Slate", "SlateCore", "MeshDescription", "StaticMeshDescription" });
		PrivateDependencyModuleNames.AddRange(new[] { "Json", "Projects" });
		// Seul l'en-tête C est partagé ; la bibliothèque Rust est chargée au lancement.
		PrivateIncludePaths.Add(Path.GetFullPath(Path.Combine(PluginDirectory, "../../rust/crates/drone-cabi/include")));
	}
}
